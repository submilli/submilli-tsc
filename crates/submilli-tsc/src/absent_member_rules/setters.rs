//! Row `setter-only-read` (O-120, STC0118) where a property with a setter
//! alone is read by another type than the one that declares it (I-1045):
//! that type says the property reads, and the value gives `undefined`.
//!
//! - **A cast** to a type that reads the property (`new W() as { w: number
//!   }`) is the error, as the same value is at a variable of that type (the
//!   strict assignability's, `hook_member_variance`). Not a cast to a class
//!   or an interface that derives from the value's, which may declare the
//!   getter, nor of a union with a member that has the property otherwise.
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
//! which may be a copy of both (`{ ...a, ...b }`) or the target of both.
//! TypeScript's typing of these stays, as does that of a method of a generic
//! class by the class's own parameter.

use super::{
    Element, Rules, assignment_elements, binding_elements, is_assignment_pattern,
    is_binding_pattern, is_written_only,
};
use crate::ast::Ast;
use crate::copy_rules::const_value;
use crate::prelude::{
    ContextFlags, FxHashSet, MapperId, Node, ObjectFlags, SignatureId, SymbolFlags, SyntaxKind,
    TypeData, TypeFlags, TypeId, skip_parentheses,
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
        if value == view {
            return;
        }
        // (A union with a member that may have the property otherwise is cast
        // to say which member the value is.)
        let members = self.object_members(value);
        let Some((&first, others)) = members.split_first() else {
            return;
        };
        let names = self.setters_alone(first);
        let mut names: Vec<&String> = names.iter().collect();
        names.sort_unstable();
        for name in names {
            if others
                .iter()
                .all(|&other| self.setters_alone(other).contains(name))
                && let Some(reader) = self.reader_of(view, name)
                && !members
                    .iter()
                    .any(|&member| self.checker.is_type_derived_from(reader, member))
            {
                self.setter_only(node, name);
                return;
            }
        }
    }

    /// Adds the error of the call `node` where it reads a property with a
    /// setter alone; else whether its value has one that its type may read.
    /// None of a call the check did not come to (in a class of an excluded
    /// decorator): to resolve it would record its types.
    pub(super) fn call_of_setter(&mut self, node: Node) -> bool {
        if recorded_type(self.checker, node).is_none() {
            return false;
        }
        if let Some(name) = self.read_by_call(node) {
            self.setter_only(node, &name);
            return false;
        }
        !self.unread_of_call(node).is_empty()
    }

    /// Adds the errors that `node` is of a call's value with a property that
    /// has a setter alone: a read of that property, or a use of the value
    /// where its context's type reads it.
    pub(super) fn use_of_setter(&mut self, node: Node) {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::CallExpression => self.used_view(node),
            SyntaxKind::Identifier
                if self.checker.typed_facts().expression(node).is_some()
                    && !is_member_name(ast, node) =>
            {
                self.used_view(node);
            }
            SyntaxKind::PropertyAccessExpression => {
                let name = node.name(ast);
                if name.kind(ast) == SyntaxKind::Identifier {
                    self.access_of_setter(node, &[text_of(name.text(ast))]);
                }
            }
            SyntaxKind::ElementAccessExpression => {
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
        let unread = self.unread_of(receiver);
        let Some(name) = names
            .iter()
            .find(|name| unread.contains(*name) && self.hides_setter(receiver, name))
        else {
            return;
        };
        if let Some(read) = recorded_type(self.checker, node)
            && self.is_narrowed_to_present(read)
            && !is_written_only(self.ast, node)
        {
            self.setter_only(node, name);
        }
    }

    /// Adds the errors of the elements of the pattern `pattern`, whose value
    /// is that of `value`, that read a property `value` has a setter alone
    /// of.
    fn pattern_of_setter(&mut self, pattern: Node, value: Node) {
        let names = self.unread_of(value);
        if names.is_empty() {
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
            let read_names = self.literal_names(key);
            if let Some(name) = read_names
                .iter()
                .find(|name| names.contains(*name) && self.hides_setter(value, name))
                && !read.is_nil()
                && self.is_narrowed_to_present(read)
            {
                self.setter_only(at, name);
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
        let names = self.unread_of(node);
        if names.is_empty() {
            return;
        }
        self.checker.begin_query();
        let context = self.checker.get_contextual_type(node, ContextFlags::NONE);
        let own = recorded_type(self.checker, node);
        if context.is_nil() {
            return;
        }
        let views = union_members(self.checker, context);
        if own.is_some_and(|own| {
            union_members(self.checker, own)
                .iter()
                .all(|member| views.contains(member))
        }) {
            return;
        }
        let mut names: Vec<&String> = names.iter().collect();
        names.sort_unstable();
        for name in names {
            if let Some(owner) = self.setter_hidden_in(node, name)
                && let Some(reader) = self.reader_of(context, name)
                && !self.checker.is_type_derived_from(reader, owner)
            {
                self.setter_only(node, name);
                return;
            }
        }
    }

    /// Whether the value `node`, narrowed to where it stands, may still be one
    /// whose type hides that `name` has a setter alone.
    fn hides_setter(&mut self, node: Node, name: &str) -> bool {
        self.setter_hidden_in(node, name).is_some()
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
    /// that has no `undefined`.
    fn reader_of(&mut self, view: TypeId, name: &str) -> Option<TypeId> {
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
        self.object_members(view).into_iter().find(|&member| {
            if self.is_setter_only(member, &text) {
                return false;
            }
            let read = self
                .checker
                .get_type_of_property_or_index_signature_of_type(member, &property);
            !read.is_nil() && self.is_narrowed_to_present(read)
        })
    }

    /// The names of the properties of `ty` that have a setter alone, asked
    /// once.
    fn setters_alone(&mut self, ty: TypeId) -> Names {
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
