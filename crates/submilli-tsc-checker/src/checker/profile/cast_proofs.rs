//! What a cast's proof asks of the members a cast adds (row `checked-as`, the
//! operator's O-40; D-1892).
//!
//! A cast that the types prove has no test at run time (D-399), and what
//! proves one is TypeScript's assignability (`Checker::is_cast_proven`,
//! D-919). It relates a type that says nothing of its members to any type
//! whose members are all optional: `object`, `{}` and a type parameter bounded
//! by one have no member to break one of `{ s?: string }`. Nothing is proven of
//! such a value, so in a cast's proof, wherever the relation meets the pair (at
//! the cast itself, at a member, an element, a type argument, a function's
//! parameter or result):
//!
//! - an **empty object type** (`object`, `{}`, `Object`, an empty interface or
//!   class) is not of a type that has an optional member, or an index
//!   signature, that it does not declare;
//! - an **index signature** is what its type declares of a member it does not
//!   name: a `Record<string, unknown>` is not a `{ s?: string }`, and a
//!   `Record<string, string>` is one. So is a literal's of a computed name
//!   (`{ [k]: 7 }`), and one of numbers alone (`{ [index: number]: unknown }`)
//!   says nothing of a name.
//!
//! The relation asks a function's parameters the other way: a function of a `{
//! s?: string }` is not one of an `object`.
//!
//! An object literal written in the cast holds the members its type lists and
//! no other (`{} as Options`), so TypeScript's answer stands, unless it spreads,
//! or stands beside, a value that says nothing of its own (`{ ...v } as Options`,
//! `(v || {}) as Options` of a `v: object`), at the same path where it is held
//! deeper (`[{ m: {} }, { m: v }]`).
//!
//! What it leaves as TypeScript has it: a type that declares some member and
//! leaves out another one (`{ a: number }` as `{ a: number; s?: string }`, row
//! `cast-adds-optional-member`), and a mapped type over a type parameter
//! (`Partial<T>`), whose members are not known (O-610).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin; Go: none.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use std::cell::RefCell;
use std::rc::Rc;

use crate::prelude::*;

/// The most types that `types_in` follows at one step of a path. A generic type
/// that holds two new ones of itself doubles them at each step, and past this
/// many nothing is proven of the cast.
const TYPES_AT_A_STEP: usize = 4_096;

impl Checker<'_> {
    /// Whether the relater `r` relates for a cast's proof
    /// (`Checker::is_cast_proven`).
    pub(super) fn proves_a_cast(&self, r: &Rc<RefCell<Relater>>) -> bool {
        self.strict_check.proving_cast
            && r.try_borrow().is_ok_and(|relater| {
                relater.strictness == Strictness::Strict && relater.kind == RelationKind::Assignable
            })
    }

    /// Row `checked-as` (O-40, D-1892): in a cast's proof, how what `source`
    /// declares of the members of `target` that it does not name relates to
    /// them, where the pin asks nothing of an optional one: `FALSE` where
    /// `source` says nothing of its members and `target` has such a member or
    /// an index signature, or where `source`'s index signature is of another
    /// type than the member's, or of no such name.
    pub(crate) fn hook_members_a_cast_adds(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> Ternary {
        if !self.proves_a_cast(r) {
            return Ternary::TRUE;
        }
        if source == self.global_object_type || self.is_empty_object_type(source) {
            let adds_a_member = self
                .get_unmatched_property(source, target, true, false)
                .is_some()
                || !self.get_index_infos_of_type(target).is_empty();
            return if adds_a_member && !self.is_written_empty(source) {
                Ternary::FALSE
            } else {
                Ternary::TRUE
            };
        }
        if self.get_index_infos_of_type(source).is_empty() {
            return Ternary::TRUE;
        }
        let mut result = Ternary::TRUE;
        for member in self.get_unmatched_properties(source, target, true, false) {
            let name = self.sym(member).name;
            let name = self.ast.names.text(&name).to_string();
            let info = self.get_applicable_index_info_for_name(source, &name);
            if info.is_nil() {
                // (`{ [index: number]: unknown }` says nothing of a name.)
                if self.get_properties_of_type(source).is_empty() {
                    return Ternary::FALSE;
                }
                continue;
            }
            let held = self.index_info(info).value_type;
            let asked = self.get_type_of_symbol(member);
            result &= self.is_related_to(r, held, asked, RecursionFlags::BOTH, false);
            if result == Ternary::FALSE {
                return result;
            }
        }
        result
    }

    /// Whether the empty object type `source` is that of object literals written
    /// in a cast (the type they are widened to as well, as what a function
    /// returns is), each with no member, so that a value of it has none. A type of
    /// a union keeps a literal's where TypeScript takes another empty object
    /// type for the same (`v || {}` of a `v: {}`), so each value written beside
    /// it is asked too; and so is what a literal spreads, of which its type
    /// lists every member that is known (`{ ...(c ? { a: 1 } : {}) }`). Each
    /// type and each node is looked at once.
    fn is_written_empty(&mut self, source: TypeId) -> bool {
        let ast = self.ast;
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut passed: FxHashSet<(Node, usize)> = FxHashSet::default();
        let mut pending = vec![source];
        while let Some(ty) = pending.pop() {
            if !seen.insert(ty) {
                continue;
            }
            let Some(literal) = self.object_literal_of(ty) else {
                return false;
            };
            let Some(mut beside) = self.types_beside(literal, &mut passed) else {
                return false;
            };
            for property in literal.properties(ast).iter() {
                if property.kind(ast) == SyntaxKind::SpreadAssignment {
                    let Some(given) = self.types_at(property.expression(ast), &[]) else {
                        return false;
                    };
                    beside.extend(given);
                }
            }
            for given in beside {
                if self.is_empty_object_type(given) {
                    pending.push(given);
                }
            }
        }
        true
    }

    /// The types of the values that TypeScript may make one type with the
    /// object literal `literal`, at each place up from it to the cast that holds
    /// it: a conditional's other branch, a logical operator's other operand, an
    /// array literal's other elements, what a function returns elsewhere, a
    /// spread of the same member. Where the place holds the literal deeper (`{ m:
    /// {} }` beside `{ m: v }`), the union drops one of the two whole, so it is
    /// the other's value at the same path (`m`) that counts. `None` where a
    /// type at the path is not known, or where no cast holds the literal alone,
    /// but a variable or a call, whose other values it may stand for. No node
    /// of `passed` is passed again at the same depth, nor what is above it.
    fn types_beside(
        &mut self,
        literal: Node,
        passed: &mut FxHashSet<(Node, usize)>,
    ) -> Option<Vec<TypeId>> {
        let ast = self.ast;
        let mut beside = Vec::new();
        // The way from `value` down to the literal, its last step first.
        let mut path: Vec<Step> = Vec::new();
        let mut value = literal;
        loop {
            let mut parent = value.parent(ast);
            if parent.is_some() && parent.kind(ast) == SyntaxKind::ReturnStatement {
                parent = get_containing_function(ast, parent);
            }
            if parent.is_nil() {
                return None;
            }
            if !passed.insert((parent, path.len())) {
                return Some(beside);
            }
            match parent.kind(ast) {
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                    if !is_const_assertion(ast, parent) {
                        return Some(beside);
                    }
                }
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::PropertyAssignment => {}
                SyntaxKind::ConditionalExpression => {
                    for branch in [parent.when_true(ast), parent.when_false(ast)] {
                        if branch != value {
                            beside.extend(self.types_at(branch, &path)?);
                        }
                    }
                }
                SyntaxKind::BinaryExpression => {
                    let (left, right) = (parent.left(ast), parent.right(ast));
                    let operator = parent.operator_token(ast).kind(ast);
                    if is_logical_or_coalescing_binary_operator(operator) {
                        let other = if value == left { right } else { left };
                        beside.extend(self.types_at(other, &path)?);
                    } else if operator != SyntaxKind::CommaToken || value != right {
                        // (An assignment's variable holds the literal too.)
                        return None;
                    }
                }
                SyntaxKind::ArrayLiteralExpression => {
                    // (A tuple's elements have a type each.)
                    let array = self.typed_facts().expression(parent)?.ty;
                    if !self.is_tuple_type(array) {
                        for element in parent.elements(ast).iter() {
                            if element == value {
                                continue;
                            }
                            if element.kind(ast) == SyntaxKind::SpreadElement {
                                path.push(Step::Iterated);
                                let given = self.types_at(element.expression(ast), &path);
                                path.pop();
                                beside.extend(given?);
                            } else {
                                beside.extend(self.types_at(element, &path)?);
                            }
                        }
                    }
                    path.push(Step::Element);
                }
                SyntaxKind::SpreadElement => {
                    if path.pop() != Some(Step::Element) {
                        return None;
                    }
                }
                SyntaxKind::SpreadAssignment => {
                    // (Of a literal spread itself, the members count alone,
                    // and it has none.)
                    if path.is_empty() {
                        return Some(beside);
                    }
                }
                SyntaxKind::ObjectLiteralExpression => {
                    self.members_beside(parent, value, &mut path, &mut beside)?;
                }
                // What a function written in the cast returns is a value of the
                // call's alone.
                SyntaxKind::ArrowFunction
                | SyntaxKind::FunctionExpression
                | SyntaxKind::MethodDeclaration => {
                    // (A generator's result, and the promise of an `async`
                    // function's, are held by another type.)
                    let flags = get_function_flags(ast, parent);
                    if flags.intersects(FunctionFlags::GENERATOR | FunctionFlags::ASYNC) {
                        return None;
                    }
                    let mut returned = Vec::new();
                    let body = parent.body(ast);
                    if body.is_some() && body.kind(ast) == SyntaxKind::Block {
                        for_each_return_statement(ast, body, |statement| {
                            returned.push(statement.expression(ast));
                            false
                        });
                    }
                    for other in returned {
                        if other.is_some() && other != value {
                            beside.extend(self.types_at(other, &path)?);
                        }
                    }
                    path.push(Step::Result);
                }
                _ => return None,
            }
            value = parent;
        }
    }

    /// `types_beside` at the object literal `object`, whose property
    /// `property` holds the literal: a spread after it may give the same member
    /// another value, a member that a spread gives is made one with that of
    /// what is before it, and members of computed names are made one index
    /// signature.
    fn members_beside(
        &mut self,
        object: Node,
        property: Node,
        path: &mut Vec<Step>,
        beside: &mut Vec<TypeId>,
    ) -> Option<()> {
        let ast = self.ast;
        let is_spread = property.kind(ast) == SyntaxKind::SpreadAssignment;
        if !is_spread {
            let step = self.member_step(property);
            path.push(step);
        }
        let step = *path.last()?;
        if !matches!(step, Step::Member(_) | Step::AnyMember) {
            return None;
        }
        let mut is_after = is_spread;
        for other in object.properties(ast).iter() {
            if other == property {
                is_after = true;
                continue;
            }
            if other.kind(ast) == SyntaxKind::SpreadAssignment {
                if is_after || step == Step::AnyMember {
                    beside.extend(self.types_at(other.expression(ast), path)?);
                }
                continue;
            }
            if !is_spread && step != Step::AnyMember {
                continue;
            }
            let named = self.member_step(other);
            if named != step && named != Step::AnyMember && step != Step::AnyMember {
                continue;
            }
            let given = if other.kind(ast) == SyntaxKind::PropertyAssignment {
                self.typed_facts().expression(other.initializer(ast))?.ty
            } else {
                let symbol = self.get_symbol_of_declaration(other);
                self.get_type_of_symbol(symbol)
            };
            let inner = path.split_last().map_or(&[][..], |(_, inner)| inner);
            beside.extend(self.types_in(given, inner)?);
        }
        Some(())
    }

    /// The step to the member that the object literal's `property` declares.
    fn member_step(&mut self, property: Node) -> Step {
        if has_dynamic_name(self.ast, property) {
            return Step::AnyMember;
        }
        let symbol = self.get_symbol_of_declaration(property);
        Step::Member(self.sym(symbol).name)
    }

    /// `types_in` of the type recorded for the expression `value`.
    fn types_at(&mut self, value: Node, path: &[Step]) -> Option<Vec<TypeId>> {
        let given = skip_parentheses(self.ast, value);
        let given = self.typed_facts().expression(given)?.ty;
        self.types_in(given, path)
    }

    /// The types of the values that one of type `given` holds at `path` (its
    /// last step first), a union's each, of a type parameter its bound's;
    /// `None` where one of them says nothing, or they are too many
    /// ([`TYPES_AT_A_STEP`]). What has no such place adds none:
    /// no union drops it for a type that has.
    fn types_in(&mut self, given: TypeId, path: &[Step]) -> Option<Vec<TypeId>> {
        let mut held = self.known_types(vec![given])?;
        for &step in path.iter().rev() {
            let mut next = Vec::new();
            for ty in held {
                let flags = self.ty(ty).flags;
                if step == Step::Iterated
                    || flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                {
                    self.step_into(ty, step, &mut next)?;
                }
            }
            if next.len() > TYPES_AT_A_STEP {
                return None;
            }
            held = self.known_types(next)?;
        }
        Some(held)
    }

    /// Adds to `next` the types that `ty` has at `step`: `None` where a spread
    /// one's elements are not known.
    fn step_into(&mut self, ty: TypeId, step: Step, next: &mut Vec<TypeId>) -> Option<()> {
        match step {
            Step::Element => {
                let number = self.number_type;
                let element = self.get_index_type_of_type(ty, number);
                if element.is_some() {
                    next.push(element);
                }
            }
            Step::Iterated => {
                let sent = self.undefined_type;
                let element = self.get_iterated_type_or_element_type(
                    IterationUse::SPREAD,
                    ty,
                    sent,
                    Node::NIL,
                    false,
                );
                if element.is_nil() {
                    return None;
                }
                next.push(element);
            }
            Step::Member(name) => {
                let member = self.get_type_of_property_or_index_signature_of_type(ty, &name);
                if member.is_some() {
                    next.push(member);
                }
            }
            Step::AnyMember => {
                for &member in self.get_properties_of_type(ty).iter() {
                    next.push(self.get_type_of_symbol(member));
                }
                for &info in self.get_index_infos_of_type(ty).iter() {
                    next.push(self.index_info(info).value_type);
                }
            }
            Step::Result => {
                for &signature in self.get_signatures_of_type(ty, SignatureKind::CALL).iter() {
                    next.push(self.get_return_type_of_signature(signature));
                }
            }
        }
        Some(())
    }

    /// The members of `types`, each once, those of a type parameter's bound for
    /// it (`T & {}` too); `None` where one of them says nothing.
    fn known_types(&mut self, types: Vec<TypeId>) -> Option<Vec<TypeId>> {
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut known = Vec::new();
        for ty in types {
            for member in self.union_members(ty) {
                if !seen.insert(member) {
                    continue;
                }
                let flags = self.ty(member).flags;
                let bound = if flags.intersects(TypeFlags::INSTANTIABLE | TypeFlags::INTERSECTION) {
                    self.get_base_constraint_of_type(member)
                } else {
                    member
                };
                if bound.is_nil() {
                    return None;
                }
                for part in self.union_members(bound) {
                    if self
                        .ty(part)
                        .flags
                        .intersects(TypeFlags::ANY | TypeFlags::UNKNOWN)
                    {
                        return None;
                    }
                    known.push(part);
                }
            }
        }
        Some(known)
    }
}

/// A step from a value to one that it holds, as `types_beside` climbs from a
/// literal and reads the types beside it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The member of a name.
    Member(Name),
    /// A member of a computed name, which may be any.
    AnyMember,
    /// An element of an array or a tuple.
    Element,
    /// An element of what an array literal spreads, which may be of another
    /// iterable.
    Iterated,
    /// What a function returns.
    Result,
}
