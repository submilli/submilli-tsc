//! Row `setter-only-read` (O-120, STC0118) where a property with a setter
//! alone is read by another type than the one that declares it (I-1045):
//! that type says the property reads, and the value gives `undefined`.
//!
//! - **A cast** to a type that reads the property (`new W() as { w: number
//!   }`) is the error, as the same value is at a variable of that type (the
//!   strict assignability's, `hook_member_variance`). Not a cast to a class
//!   or an interface that derives from the value's, which may declare the
//!   getter, nor of a union with a member that has the property otherwise,
//!   nor to one with a member that takes the value and reads none (`W | P`).
//! - **A call of a generic** whose declared result is `T[K]`, where `T` is
//!   given a type with a setter alone of a name `K` is given: the function
//!   reads the property, and the call is the error. Not one whose result
//!   only holds it (`T[K] | null`, `T[K][]`, `Sink<T[K]>`), which may be a
//!   value that never read it.
//! - **A read off a call's value** that has the property by a mapped type
//!   over `T` (`Readonly<T>`, `Pick<T, K>`, any whose member is `T[P]`), or
//!   by a source of the prelude's `Object.assign`, whose write ran the
//!   target's setter: the call's own value, or that of a `const` it
//!   initializes. So is a use of that value where its context is a type
//!   that reads the property. The rest of the value reads as it says, so the
//!   call alone is no error; nor is a read where the value may be of a
//!   member of a union that has the property otherwise, or a test told it to
//!   be of a class that derives from its type.
//!
//! A generic makes no `T[K]` of its own: it reads one of a `T` it is given,
//! or is given one. So a function a parameter of which may give one (`v:
//! T[K]`, `part: Partial<T>`, a callback) is not told by its signature, nor
//! is one given no `T`; nor is a `T & U` a function of the program returns,
//! which may be a copy of both (`{ ...a, ...b }`) or the target of both. What
//! these give is told by the function's body, where each value it returns is
//! ([`super::origins`]); else TypeScript's typing stays.

use super::{
    Element, Rules, assignment_elements, binding_elements, is_assignment_pattern,
    is_binding_pattern, is_written_only,
};
use crate::ast::{Ast, get_containing_function};
use crate::copy_rules::const_value;
use crate::prelude::{
    ContextFlags, FxHashSet, MapperId, Node, ObjectFlags, SignatureId, SignatureKind, SymbolFlags,
    SyntaxKind, TypeData, TypeFlags, TypeId, skip_parentheses, try_get_property_name_text,
};
use crate::sources::{port_text, text_of};
use crate::type_parts::{recorded_type, union_members};
use std::rc::Rc;

/// How many `const`s, one initialized by another, a value is followed
/// through.
const CONSTS: usize = 8;

/// How many types a parameter's is read through for a type parameter: an
/// alias may grow without end (`type J<T> = [T, J<T[]>] | []`).
const HELD_TYPES: usize = 64;

/// What says the type at which a value is taken.
enum TakenBy {
    /// What is written there, whatever the value.
    Stated,
    /// A call, which infers a part of it, perhaps from the value: what the
    /// function called states there, nothing where a type parameter says it.
    Inferred(Vec<TypeId>),
    /// The same, at a place that is not told.
    Untold,
}

/// The names of properties with a setter alone.
pub(super) type Names = Rc<FxHashSet<String>>;

/// A type parameter of a called function that a type with a setter alone is
/// given for.
struct Given {
    parameter: TypeId,
    names: Names,
}

/// What a parameter of a function may hold of a type parameter `T`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Holds {
    Nothing,
    /// A `T`, or values of it.
    Whole,
    /// Perhaps what a property of a `T` is typed as.
    Member,
}

impl Rules<'_, '_, '_> {
    /// Adds the error of the cast `node`, if its type reads a property its
    /// value has a setter alone of.
    pub(super) fn cast_of_setter(&mut self, node: Node) {
        let (Some(value), Some(view)) = (
            recorded_type(self.checker, node.expression(self.ast)),
            recorded_type(self.checker, node),
        ) else {
            return;
        };
        self.checker.begin_query();
        if value != view
            && let Some(name) = self.setter_read_by_cast(value, view)
        {
            self.setter_only(node, &name);
        }
    }

    /// The name of a property that a value of the type `value` has a setter
    /// alone of and that the type `view` of its cast reads.
    fn setter_read_by_cast(&mut self, value: TypeId, view: TypeId) -> Option<String> {
        // (A union with a member that may have the property otherwise is cast
        // to say which member the value is.)
        let members = self.object_members(value);
        let (&first, others) = members.split_first()?;
        let names = self.setters_alone(first);
        let mut names: Vec<&String> = names.iter().collect();
        names.sort_unstable();
        names
            .into_iter()
            .find(|name| {
                others
                    .iter()
                    .all(|&other| self.setters_alone(other).contains(*name))
                    && self.reader_of(view, name, value).is_some_and(|reader| {
                        !members
                            .iter()
                            .any(|&member| self.checker.is_type_derived_from(reader, member))
                    })
            })
            .cloned()
    }

    /// Adds the error of the call `node` where its signature says that it
    /// reads a property with a setter alone. None of a call the check did not
    /// come to (in a class of an excluded decorator): to resolve it would
    /// record its types.
    pub(super) fn call_of_setter(&mut self, node: Node) {
        if recorded_type(self.checker, node).is_some()
            && let Some(name) = self.read_by_call(node)
        {
            self.setter_only(node, &name);
        }
    }

    /// Adds the error of `node`, a call or an access, where its
    /// value is what a function it calls read of a property with a setter
    /// alone (`origins`).
    fn read_of_setter(&mut self, node: Node) {
        let Some(read) = recorded_type(self.checker, node) else {
            return;
        };
        let Some(origins) = self.origins_of(node) else {
            return;
        };
        if let Some(name) = origins.is_read_of()
            && self.is_narrowed_to_present(read)
            && !is_written_only(self.ast, node)
        {
            self.setter_only_through(node, name, &origins.through);
        }
    }

    /// The type that hides that `name` has a setter alone of the value
    /// `node`, by where the value comes from; `None` where `node`'s own type
    /// says it, whose reads and uses are errors of their own.
    fn hidden_by_origins(&mut self, node: Node, name: &str) -> Option<TypeId> {
        let own = recorded_type(self.checker, node)?;
        if self.told_by_type(own).is_some() {
            return None;
        }
        self.origins_of(node)?.hides(name)
    }

    /// The names the value `node` may have a setter alone of though its type
    /// reads them: by the calls it is made of ([`Self::unread_of`]) and by
    /// where it comes from, in order.
    fn hidden_names(&mut self, node: Node) -> Vec<String> {
        let mut names: Vec<String> = self.unread_of(node).iter().cloned().collect();
        if let Some(origins) = self.origins_of(node)
            && let Some((_, first)) = origins.owners.first()
        {
            names.extend(first.iter().cloned());
        }
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Adds the error of `at`, a read or a use of the value `value` that reads
    /// `name`, if that value hides a setter alone from the type `reader`, or
    /// from any where none is given.
    fn hidden_setter(&mut self, at: Node, value: Node, name: &str, reader: Option<TypeId>) -> bool {
        let by_signature = if self.unread_of(value).contains(name) {
            self.setter_hidden_in(value, name)
        } else {
            None
        };
        let Some(owner) = by_signature.or_else(|| self.hidden_by_origins(value, name)) else {
            return false;
        };
        if reader.is_some_and(|reader| self.checker.is_type_derived_from(reader, owner)) {
            return false;
        }
        if by_signature.is_some() {
            self.setter_only(at, name);
        } else if let Some(origins) = self.origins_of(value) {
            self.setter_only_through(at, name, &origins.through);
        }
        true
    }

    /// Adds the errors that `node` is of a call's value with a property that
    /// has a setter alone: a read of that property, or a use of the value
    /// where its context's type reads it.
    pub(super) fn use_of_setter(&mut self, node: Node) {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::CallExpression => {
                self.read_of_setter(node);
                self.used_view(node);
            }
            SyntaxKind::Identifier
                if self.checker.typed_facts().expression(node).is_some()
                    && !is_member_name(ast, node) =>
            {
                self.used_view(node);
            }
            SyntaxKind::PropertyAccessExpression => {
                self.read_of_setter(node);
                self.used_view(node);
                let name = node.name(ast);
                if name.kind(ast) == SyntaxKind::Identifier {
                    self.access_of_setter(node, &[text_of(name.text(ast))]);
                }
            }
            SyntaxKind::ElementAccessExpression => {
                self.read_of_setter(node);
                self.used_view(node);
                if let Some(key) = recorded_type(self.checker, node.argument_expression(ast)) {
                    let names = self.literal_names(key);
                    self.access_of_setter(node, &names);
                }
            }
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter => {
                let (pattern, value) = (node.name(ast), node.initializer(ast));
                if value.is_some() && is_binding_pattern(ast, pattern) {
                    self.pattern_of_setter(pattern, value);
                }
            }
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
            {
                let pattern = skip_parentheses(ast, node.left(ast));
                if is_assignment_pattern(ast, pattern) {
                    self.pattern_of_setter(pattern, node.right(ast));
                }
            }
            _ => {}
        }
    }

    /// Adds the error of the access `node` by one of `names`, if it reads a
    /// property its receiver's value has a setter alone of.
    fn access_of_setter(&mut self, node: Node, names: &[String]) {
        let receiver = node.expression(self.ast);
        if !names.iter().any(|name| self.setter_names.may_name(name)) {
            return;
        }
        let Some(read) = recorded_type(self.checker, node) else {
            return;
        };
        if !self.is_narrowed_to_present(read) || is_written_only(self.ast, node) {
            return;
        }
        for name in names {
            if self.hidden_setter(node, receiver, name, None) {
                return;
            }
        }
    }

    /// Adds the errors of the elements of the pattern `pattern`, whose value
    /// is that of `value`, that read a property `value` has a setter alone
    /// of.
    fn pattern_of_setter(&mut self, pattern: Node, value: Node) {
        if self.hidden_names(value).is_empty() {
            return;
        }
        let Some(receiver) = recorded_type(self.checker, value) else {
            return;
        };
        let elements = if is_binding_pattern(self.ast, pattern) {
            binding_elements(self.ast, pattern)
        } else {
            assignment_elements(self.ast, pattern)
        };
        for Element { name, .. } in elements.into_iter().flatten() {
            let Some(at) = name else { continue };
            self.checker.begin_query();
            let read = self.checker.get_type_of_destructured_property(receiver, at);
            let key = self.checker.get_literal_type_from_property_name(at);
            let names = self.literal_names(key);
            if read.is_nil() || !self.is_narrowed_to_present(read) {
                continue;
            }
            for name in names {
                if self.hidden_setter(at, value, &name, None) {
                    break;
                }
            }
        }
    }

    /// Adds the error of the value `node` where the type its context gives
    /// it reads a property the value has a setter alone of
    /// (one that is not the value's own).
    fn used_view(&mut self, node: Node) {
        if is_assigned_to_a_pattern(self.ast, node) {
            // (Its elements have the errors.)
            return;
        }
        let names = self.hidden_names(node);
        if names.is_empty() {
            return;
        }
        self.checker.begin_query();
        let Some(own) = recorded_type(self.checker, node) else {
            return;
        };
        let Some(context) = self.type_that_takes(node, own) else {
            return;
        };
        for name in names {
            if let Some(reader) = self.reader_of(context, &name, own)
                && self.hidden_setter(node, node, &name, Some(reader))
            {
                return;
            }
        }
    }

    /// The type that the value `node`, of the type `own`, is taken at: that of
    /// its context, or at a type parameter's, of the value's own type, the
    /// parameter's bound, which says what the function reads. None of what
    /// TypeScript gives it as a hint alone, the type of the value it is given
    /// beside (`view ?? node`), itself or as inferred from both: there what
    /// the function called states is all that says what it reads. Where
    /// neither that nor a read tells, in a literal that nothing gives a type
    /// or at an argument whose place is not told, its context is asked of a
    /// value alone that its call's signature tells.
    fn type_that_takes(&mut self, node: Node, own: TypeId) -> Option<TypeId> {
        let context = self.checker.get_contextual_type(node, ContextFlags::NONE);
        if context.is_nil() {
            return None;
        }
        let (whole, is_beside) = given_as(self.ast, node);
        if is_beside {
            let around = self.checker.get_contextual_type(whole, ContextFlags::NONE);
            let taken = if around.is_some() {
                self.taken_by(whole)
            } else if matches!(
                whole.parent(self.ast).kind(self.ast),
                SyntaxKind::ArrayLiteralExpression | SyntaxKind::PropertyAssignment
            ) {
                TakenBy::Untold
            } else {
                return None;
            };
            match taken {
                TakenBy::Inferred(stated) => return self.reads_of_stated(&stated),
                TakenBy::Untold if self.unread_of(node).is_empty() => return None,
                TakenBy::Untold | TakenBy::Stated => {}
            }
        }
        let views = union_members(self.checker, context);
        let is_own = union_members(self.checker, own).iter().all(|&member| {
            views.contains(&member)
                || self
                    .checker
                    .ty(member)
                    .flags
                    .intersects(TypeFlags::NULLABLE)
        });
        if is_own {
            self.bound_of_argument(whole)
        } else {
            Some(context)
        }
    }

    /// What says the type at `node`, the argument of a call, a part of one or
    /// neither.
    fn taken_by(&mut self, node: Node) -> TakenBy {
        let ast = self.ast;
        // What holds the value, inside out, each with what it holds.
        let mut holders = Vec::new();
        let mut at = node;
        let call = loop {
            let parent = at.parent(ast);
            at = match parent.kind(ast) {
                SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::PropertyAssignment => {
                    holders.push((parent, at));
                    parent
                }
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::ConditionalExpression
                | SyntaxKind::ObjectLiteralExpression => parent,
                SyntaxKind::ArrowFunction if parent.type_(ast).is_nil() => {
                    holders.push((parent, at));
                    parent
                }
                SyntaxKind::ReturnStatement => {
                    let function = get_containing_function(ast, parent);
                    if function.is_nil() || function.type_(ast).is_some() {
                        return TakenBy::Stated;
                    }
                    holders.push((function, at));
                    function
                }
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => break parent,
                _ => return TakenBy::Stated,
            };
        };
        if !call.type_arguments(ast).is_empty() || recorded_type(self.checker, call).is_none() {
            return TakenBy::Stated;
        }
        let signature = self.checker.get_resolved_signature_exported(call);
        if signature.is_nil() {
            return TakenBy::Stated;
        }
        let (target, mapper) = {
            let signature = self.checker.sig(signature);
            (signature.target, signature.mapper)
        };
        if target.is_nil() || self.checker.sig(target).type_parameters.is_empty() {
            return TakenBy::Stated;
        }
        let Some(declared) = self
            .position_of_argument(call, at)
            .and_then(|position| self.type_at(target, position))
        else {
            return TakenBy::Untold;
        };
        if self.checker.instantiate_type(declared, mapper) == declared {
            return TakenBy::Stated;
        }
        let mut stated = vec![declared];
        for holder in holders.into_iter().rev() {
            match self.stated_within(&stated, holder) {
                Some(within) => stated = within,
                None => return TakenBy::Untold,
            }
        }
        let mut is_inferred = stated.is_empty();
        for &ty in &stated {
            // (The names of one are the call's to say, not what each holds.)
            if self.template_of_open_mapped(ty).is_some() {
                return TakenBy::Untold;
            }
            is_inferred |= self.checker.instantiate_type(ty, mapper) != ty;
        }
        if is_inferred {
            TakenBy::Inferred(stated)
        } else {
            TakenBy::Stated
        }
    }

    /// The type that `signature` declares at `position`, if it has one there.
    fn type_at(&mut self, signature: SignatureId, position: i32) -> Option<TypeId> {
        let is_one = position < self.checker.get_parameter_count(signature)
            || self
                .checker
                .has_effective_rest_parameter_exported(signature);
        is_one.then(|| {
            self.checker
                .get_type_at_position_exported(signature, position)
        })
    }

    /// What each member of `ty` is, a mapped type whose names a type
    /// parameter says (`Record<K, R>`), where no type parameter says that too.
    fn template_of_open_mapped(&mut self, ty: TypeId) -> Option<TypeId> {
        self.checker.begin_query();
        if !matches!(self.checker.ty(ty).data, TypeData::Mapped(_))
            || !self.checker.is_generic_mapped_type(ty)
        {
            return None;
        }
        let template = self.checker.get_template_type_from_mapped_type(ty);
        (template.is_some() && !self.is_open(template)).then_some(template)
    }

    /// Whether a part of `ty` is a type parameter's to say.
    fn is_open(&self, ty: TypeId) -> bool {
        union_members(self.checker, ty).into_iter().any(|member| {
            self.checker
                .ty(member)
                .flags
                .intersects(TypeFlags::INSTANTIABLE)
        })
    }

    /// The types that the object members of `types` state for `held`, which
    /// `holder` holds: an array literal, a member of an object literal or a
    /// function (its result). None of what is a type parameter's to say;
    /// `None` where nothing tells.
    fn stated_within(
        &mut self,
        types: &[TypeId],
        (holder, held): (Node, Node),
    ) -> Option<Vec<TypeId>> {
        let ast = self.ast;
        let name = match holder.kind(ast) {
            SyntaxKind::PropertyAssignment => {
                try_get_property_name_text(ast, holder.name(ast)).map(|name| text_of(&name))
            }
            SyntaxKind::ArrayLiteralExpression => {
                let elements = holder.elements(ast);
                let before = elements.iter().take_while(|&element| element != held);
                // (Past a spread, any element.)
                let is_told = !before
                    .clone()
                    .any(|element| element.kind(ast) == SyntaxKind::SpreadElement);
                is_told.then(|| before.count().to_string())
            }
            _ => None,
        };
        let mut found = Vec::new();
        let mut seen = FxHashSet::default();
        let mut is_open = types.is_empty();
        for &ty in types {
            is_open |= self.is_open(ty);
            for member in union_members(self.checker, ty) {
                if !self
                    .checker
                    .ty(member)
                    .flags
                    .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                {
                    continue;
                }
                self.checker.begin_query();
                let within = match (holder.kind(ast), &name) {
                    // (What a spread is of is an array of the elements.)
                    (SyntaxKind::SpreadElement, _) => continue,
                    (_, Some(name)) => {
                        let name = self.ast.names.intern(&port_text(name));
                        let stated = self
                            .checker
                            .get_type_of_property_or_index_signature_of_type(member, &name);
                        if stated.is_some() {
                            stated
                        } else if let Some(each) = self.template_of_open_mapped(member) {
                            each
                        } else {
                            is_open |= matches!(self.checker.ty(member).data, TypeData::Mapped(_));
                            continue;
                        }
                    }
                    (SyntaxKind::ArrayLiteralExpression, None) => {
                        let number = self.checker.number_type;
                        self.checker.get_index_type_of_type_exported(member, number)
                    }
                    (SyntaxKind::PropertyAssignment, None) => continue,
                    _ => {
                        let called = self
                            .checker
                            .get_signatures_of_type_exported(member, SignatureKind::CALL);
                        let &[signature] = called.as_slice() else {
                            continue;
                        };
                        self.checker
                            .get_return_type_of_signature_exported(signature)
                    }
                };
                // (Each once: a type may hold a union of itself.)
                if within.is_some() && seen.insert(within) {
                    found.push(within);
                }
            }
        }
        (is_open || !found.is_empty()).then_some(found)
    }

    /// The type that says what is read of a value taken at `stated`, types
    /// that a function declares: a type parameter's is its bound, and one
    /// beside other types says nothing of them.
    fn reads_of_stated(&mut self, stated: &[TypeId]) -> Option<TypeId> {
        if let &[only] = stated {
            if self
                .checker
                .ty(only)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
            {
                return self.bound_of(only);
            }
        }
        if stated.is_empty() || stated.iter().any(|&ty| self.is_open(ty)) {
            return None;
        }
        Some(self.checker.get_union_type(stated))
    }

    /// The constraint of the type parameter that the function called is
    /// declared to take the argument `at` at.
    fn bound_of_argument(&mut self, at: Node) -> Option<TypeId> {
        let declared = self.declared_for_argument(at)?;
        if self
            .checker
            .ty(declared)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            self.bound_of(declared)
        } else {
            None
        }
    }

    /// The constraint of the type parameter `parameter`.
    fn bound_of(&mut self, parameter: TypeId) -> Option<TypeId> {
        let bound = self
            .checker
            .get_constraint_of_type_parameter_exported(parameter);
        bound.is_some().then_some(bound)
    }

    /// The type that the function called declares for the argument `at`.
    fn declared_for_argument(&mut self, at: Node) -> Option<TypeId> {
        let ast = self.ast;
        let call = at.parent(ast);
        if !matches!(
            call.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) {
            return None;
        }
        let position = self.position_of_argument(call, at)?;
        let mut signature = self.checker.get_resolved_signature_exported(call);
        while signature.is_some() && self.checker.sig(signature).target.is_some() {
            signature = self.checker.sig(signature).target;
        }
        if signature.is_nil() {
            return None;
        }
        self.type_at(signature, position)
    }

    /// The position of the argument `at` of the call `call`, which the check
    /// came to; none past a spread argument.
    fn position_of_argument(&mut self, call: Node, at: Node) -> Option<i32> {
        let ast = self.ast;
        recorded_type(self.checker, call)?;
        let mut position = 0;
        for argument in call.arguments(ast).iter() {
            if argument.kind(ast) == SyntaxKind::SpreadElement {
                return None;
            }
            if argument == at {
                return Some(position);
            }
            position = i32::checked_add(position, 1)?;
        }
        None
    }

    /// The type with a setter alone of `name` that each member of `node`'s
    /// type, narrowed to where it stands, is a view of, or is one part of
    /// (`Object.assign`'s), the first one's; none where a member is no such
    /// view, which a test may have told the value to be (`r instanceof W` of
    /// a view, which TypeScript narrows nothing by where it is false), or is
    /// narrowed to a class that derives from that type (`r instanceof X`),
    /// whose own property reads.
    fn setter_hidden_in(&mut self, node: Node, name: &str) -> Option<TypeId> {
        let own = recorded_type(self.checker, node)?;
        self.checker.begin_query();
        let mut found = None;
        for member in self.object_members(own) {
            let owner = self.setter_hidden_in_member(member, name)?;
            found = found.or(Some(owner));
        }
        found
    }

    /// [`Self::setter_hidden_in`] of `member`, a type that is no union.
    fn setter_hidden_in_member(&mut self, member: TypeId, name: &str) -> Option<TypeId> {
        let ty = self.checker.ty(member);
        let parts = if ty.flags.intersects(TypeFlags::INTERSECTION) {
            ty.types().to_vec()
        } else {
            vec![member]
        };
        let owner = parts.iter().find_map(|&part| {
            let of = if matches!(self.checker.ty(part).data, TypeData::Mapped(_)) {
                self.checker.get_modifiers_type_from_mapped_type(part)
            } else {
                part
            };
            self.is_setter_of_each(of, name).then_some(of)
        })?;
        let is_narrowed = parts.iter().any(|&part| {
            part != owner
                && self
                    .checker
                    .ty(part)
                    .object_flags
                    .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE)
                && self.checker.is_type_derived_from(part, owner)
        });
        (!is_narrowed).then_some(owner)
    }

    /// Whether each object member of `ty` has a setter alone of `name`.
    fn is_setter_of_each(&mut self, ty: TypeId, name: &str) -> bool {
        let members = self.object_members(ty);
        !members.is_empty()
            && members
                .into_iter()
                .all(|member| self.setters_alone(member).contains(name))
    }

    /// The member of the type `view` whose property `name` reads, at a type
    /// that has no `undefined`; none where another takes a value of the type
    /// `value` and reads no such property, as the strict relation has it.
    fn reader_of(&mut self, view: TypeId, name: &str, value: TypeId) -> Option<TypeId> {
        self.checker.begin_query();
        if self
            .checker
            .ty(view)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            return None;
        }
        let text = port_text(name);
        let property = self.ast.names.intern(&text);
        let mut reader = None;
        let mut others = Vec::new();
        for member in self.object_members(view) {
            let is_read = !self.is_setter_only(member, &text) && {
                let read = self
                    .checker
                    .get_type_of_property_or_index_signature_of_type(member, &property);
                !read.is_nil() && self.is_narrowed_to_present(read)
            };
            if is_read {
                reader = reader.or(Some(member));
            } else {
                others.push(member);
            }
        }
        reader.filter(|_| {
            !others
                .into_iter()
                .any(|other| self.checker.is_type_assignable_to(value, other))
        })
    }

    /// The names of the properties of `ty` that have a setter alone, asked
    /// once.
    pub(super) fn setters_alone(&mut self, ty: TypeId) -> Names {
        if let Some(known) = self.setters.get(&ty) {
            return Rc::clone(known);
        }
        self.checker.begin_query();
        let mut names = FxHashSet::default();
        for member in self.object_members(ty) {
            if !self
                .checker
                .ty(member)
                .flags
                .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
            {
                continue;
            }
            for &property in self.checker.get_properties_of_type(member).iter() {
                let symbol = self.checker.sym(property);
                if !symbol.flags.intersects(SymbolFlags::SET_ACCESSOR)
                    || symbol.flags.intersects(SymbolFlags::GET_ACCESSOR)
                {
                    continue;
                }
                let name = text_of(self.ast.names.text(&symbol.name));
                if self.is_setter_only(member, &port_text(&name)) {
                    names.insert(name);
                }
            }
        }
        let names = Rc::new(names);
        self.setters.insert(ty, Rc::clone(&names));
        names
    }

    /// The names the value of `expression` has a setter alone of, though its
    /// type may read them: of a call ([`Self::unread_of_call`]), through
    /// what gives another expression's value and through `const`s.
    fn unread_of(&mut self, expression: Node) -> Names {
        let ast = self.ast;
        let mut found = Names::default();
        let mut consts = Vec::new();
        let mut pending = vec![(expression, 0_usize)];
        while let Some((at, depth)) = pending.pop() {
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression => {
                    pending.push((at.expression(ast), depth));
                }
                SyntaxKind::ConditionalExpression => {
                    pending.push((at.when_true(ast), depth));
                    pending.push((at.when_false(ast), depth));
                }
                SyntaxKind::BinaryExpression => match at.operator_token(ast).kind(ast) {
                    SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {
                        pending.push((at.left(ast), depth));
                        pending.push((at.right(ast), depth));
                    }
                    SyntaxKind::AmpersandAmpersandToken | SyntaxKind::CommaToken => {
                        pending.push((at.right(ast), depth));
                    }
                    _ => {}
                },
                SyntaxKind::Identifier if depth < CONSTS => {
                    let Some((symbol, value)) = const_value(self.checker, ast, at) else {
                        continue;
                    };
                    if let Some(known) = self.viewed.get(&symbol) {
                        found = joined(&found, known);
                    } else if !consts.contains(&symbol) {
                        consts.push(symbol);
                        pending.push((value, depth.saturating_add(1)));
                    }
                }
                SyntaxKind::CallExpression => {
                    let names = self.unread_of_call(at);
                    found = joined(&found, &names);
                }
                _ => {}
            }
        }
        // (The first is `expression`'s own, whose value is all this.)
        if skip_parentheses(ast, expression).kind(ast) == SyntaxKind::Identifier
            && let Some(&symbol) = consts.first()
        {
            self.viewed.insert(symbol, Rc::clone(&found));
        }
        found
    }

    /// The declared signature of the call `node` and what instantiates it,
    /// with each of its own type parameters that is given a type with a
    /// setter alone and a parameter of the function holds, none holding a
    /// member's type of it ([`Holds`]).
    fn given_setters(&mut self, node: Node) -> Option<(SignatureId, MapperId, Vec<Given>)> {
        self.checker.begin_query();
        let signature = self.checker.get_resolved_signature_exported(node);
        if signature.is_nil() {
            return None;
        }
        let (target, mapper) = {
            let signature = self.checker.sig(signature);
            (signature.target, signature.mapper)
        };
        if target.is_nil() {
            return None;
        }
        let mut given = Vec::new();
        for parameter in self.checker.sig(target).type_parameters.to_vec() {
            let instance = self.checker.instantiate_type(parameter, mapper);
            let names = self.setters_alone(instance);
            if !names.is_empty() && self.held_by_parameters(target, parameter) == Holds::Whole {
                given.push(Given { parameter, names });
            }
        }
        (!given.is_empty()).then_some((target, mapper, given))
    }

    /// The most that a parameter of the function of `signature` holds of
    /// the type parameter `parameter`, asked once; perhaps a member's past
    /// [`HELD_TYPES`].
    fn held_by_parameters(&mut self, signature: SignatureId, parameter: TypeId) -> Holds {
        if let Some(&known) = self.held.get(&(signature, parameter)) {
            return known;
        }
        let holds = self.held_by_types(signature, parameter);
        self.held.insert((signature, parameter), holds);
        holds
    }

    /// [`Self::held_by_parameters`], read off their types.
    fn held_by_types(&mut self, signature: SignatureId, parameter: TypeId) -> Holds {
        let mut held = Holds::Nothing;
        let mut seen = FxHashSet::default();
        let mut pending: Vec<TypeId> = Vec::new();
        for symbol in self.checker.sig(signature).parameters.to_vec() {
            pending.push(self.checker.get_type_of_symbol(symbol));
        }
        while let Some(at) = pending.pop() {
            if !seen.insert(at) || !self.checker.could_contain_type_variables(at) {
                continue;
            }
            if seen.len() > HELD_TYPES {
                return Holds::Member;
            }
            if at == parameter {
                held = Holds::Whole;
                continue;
            }
            let flags = self.checker.ty(at).flags;
            if flags.intersects(TypeFlags::TYPE_PARAMETER) {
                let bound = self.checker.get_constraint_of_type_parameter_exported(at);
                if bound.is_some() {
                    pending.push(bound);
                }
            } else if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
                pending.extend(self.checker.ty(at).types().iter());
            } else if self.checker.is_array_type(at) || self.checker.is_tuple_type(at) {
                pending.extend(self.checker.get_type_arguments(at).iter());
            } else if !flags.intersects(TypeFlags::INDEX) {
                return Holds::Member;
            }
        }
        held
    }

    /// The name of a property with a setter alone that the function the call
    /// `node` calls reads: its declared result is `T[K]` (see the module).
    fn read_by_call(&mut self, node: Node) -> Option<String> {
        let (target, mapper, given) = self.given_setters(node)?;
        let result = self.checker.get_return_type_of_signature_exported(target);
        let TypeData::IndexedAccess(access) = &self.checker.ty(result).data else {
            return None;
        };
        let (object, index) = (access.object_type, access.index_type);
        let given = given.iter().find(|given| given.parameter == object)?;
        // (`T[keyof T]` says no property the function reads.)
        if self.checker.ty(index).flags.intersects(TypeFlags::INDEX) {
            return None;
        }
        let key = self.checker.instantiate_type(index, mapper);
        let name = self
            .literal_names(key)
            .into_iter()
            .find(|name| given.names.contains(name))?;
        let read = self.checker.instantiate_type(result, mapper);
        self.is_narrowed_to_present(read).then_some(name)
    }

    /// The names the value of the call `node` has a setter alone of, which
    /// its type has by a mapped type or by a source of `Object.assign` (see
    /// the module), asked once.
    fn unread_of_call(&mut self, node: Node) -> Names {
        if let Some(known) = self.calls.get(&node) {
            return Rc::clone(known);
        }
        if recorded_type(self.checker, node).is_none() {
            return Names::default();
        }
        self.checker.begin_query();
        let signature = self.checker.get_resolved_signature_exported(node);
        let names = if signature.is_some() && self.checker.is_object_assign(signature) {
            let onto = self.checker.get_type_at_position_exported(signature, 0);
            self.setters_alone(onto)
        } else {
            self.unread_of_result(node)
        };
        self.calls.insert(node, Rc::clone(&names));
        names
    }

    /// [`Self::unread_of_call`] of a mapped type in the declared result.
    fn unread_of_result(&mut self, node: Node) -> Names {
        let mut found = Names::default();
        let Some((target, _, given)) = self.given_setters(node) else {
            return found;
        };
        let mut pending = vec![self.checker.get_return_type_of_signature_exported(target)];
        while let Some(at) = pending.pop() {
            let ty = self.checker.ty(at);
            if ty
                .flags
                .intersects(TypeFlags::UNION | TypeFlags::INTERSECTION)
            {
                pending.extend(ty.types().iter());
                continue;
            }
            if !matches!(ty.data, TypeData::Mapped(_))
                || self.checker.get_name_type_from_mapped_type(at).is_some()
            {
                continue;
            }
            let template = self.checker.get_template_type_from_mapped_type(at);
            if let TypeData::IndexedAccess(access) = &self.checker.ty(template).data
                && let Some(given) = given
                    .iter()
                    .find(|given| given.parameter == access.object_type)
            {
                found = joined(&found, &given.names);
            }
        }
        found
    }
}

/// Whether `node` is the name of a member another expression reads.
fn is_member_name(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    parent.kind(ast) == SyntaxKind::PropertyAccessExpression && parent.name(ast) == node
}

/// The expression whose value `node`'s may be, through parentheses, the
/// branches of a condition and the operands of `||` and `??`; and whether
/// `node` is one given beside another there.
fn given_as(ast: &Ast, node: Node) -> (Node, bool) {
    let mut at = node;
    let mut is_beside = false;
    loop {
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression => {}
            SyntaxKind::ConditionalExpression if parent.condition(ast) != at => {}
            SyntaxKind::BinaryExpression
                if matches!(
                    parent.operator_token(ast).kind(ast),
                    SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken
                ) =>
            {
                is_beside |= parent.right(ast) == at;
            }
            _ => return (at, is_beside),
        }
        at = parent;
    }
}

/// Whether `value` is what a pattern is assigned (`({ a } = value)`).
fn is_assigned_to_a_pattern(ast: &Ast, value: Node) -> bool {
    let mut at = value;
    let mut parent = at.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
        at = parent;
        parent = at.parent(ast);
    }
    parent.kind(ast) == SyntaxKind::BinaryExpression
        && parent.right(ast) == at
        && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && is_assignment_pattern(ast, skip_parentheses(ast, parent.left(ast)))
}

/// The names of both `left` and `right`.
fn joined(left: &Names, right: &Names) -> Names {
    if left.is_empty() {
        return Rc::clone(right);
    }
    if right.is_empty() {
        return Rc::clone(left);
    }
    Rc::new(left.union(right).cloned().collect())
}
