//! What a program does with a value of an empty array where TypeScript inferred its type without
//! what the array holds (PRF-416, I-3720; D-2012): `const c = (o = []); const h = w ? c[0]! :
//! "none"; h.toUpperCase();` of an `o: (string | number)[]`.
//!
//! TypeScript's type of the element is `never`, which a union with any other type does not show:
//! `h` is a `string`. No site relates it to a type that the program writes, and the use itself is
//! what asks for one: a member of what was read of the array is one of each type that the holder
//! gives it ([`Checker::strict_check_member_of_an_element`]); and what is written in the array,
//! under a wider type that TypeScript inferred of it and another, is of its holder's
//! ([`Checker::strict_check_written_elements`]).
//!
//! Each is asked where the file's check ends, past the sites of its values, so that every reader
//! of an array that a variable alone holds is known.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::empty_reads::{Apart, Use};
use super::held_empties::{HeldPart, Holder};
use super::joint_types::Part;
use super::member_variance::ARRAY_INVARIANCE;
use super::relations::{Outcome, RunOf};
use super::written_values::{cast_value, past_transparent};
use crate::diagnostics::Message;
use crate::prelude::*;

/// The methods of an array that write their arguments in it, and the position of the first
/// argument that is an element.
const WRITES: [(&str, usize); 4] = [("push", 0), ("unshift", 0), ("splice", 2), ("fill", 0)];

impl Checker<'_> {
    /// The checks of the uses in `source_file` of the empty arrays, and of what is read of one,
    /// whose holder TypeScript's type of them does not tell.
    pub(crate) fn strict_check_uses_of_empties(&mut self, source_file: Node) {
        let ast = self.ast;
        if self.compiler_options.submilli_scope().is_none()
            || with_source_file_info(ast, source_file, |info| info.is_declaration_file)
            || !self.is_any_given()
        {
            return;
        }
        self.deciding(|checker| {
            let mut pending = vec![source_file];
            while let Some(node) = pending.pop() {
                match node.kind(ast) {
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                        if checker.may_hold_an_empty_array(node.expression(ast)) =>
                    {
                        checker.instantiation_count = 0;
                        checker.strict_check_use(node);
                    }
                    // (Asked where each reader is known: `settle_casts_of_empties`.)
                    SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                        // (An `as const` names no type.)
                        if !is_const_assertion(ast, node)
                            && checker.may_hold_an_empty_array(node.expression(ast)) =>
                    {
                        checker.strict_check.held_empties.casts.push(node);
                    }
                    _ => {}
                }
                checker.instantiation_count = 0;
                checker.strict_check_operation(node);
                checker.strict_check_pattern(node);
                let from = pending.len();
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
                if let Some(children) = pending.get_mut(from..) {
                    children.reverse();
                }
            }
        });
    }

    /// The checks of `access`, of a member or an element of a value.
    fn strict_check_use(&mut self, access: Node) {
        let ast = self.ast;
        let whole = access.expression(ast);
        self.strict_check_put_by_a_cast(access);
        let own = self.type_of_value(whole);
        if own.is_nil()
            || self.ty(own).flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
            || self.is_told_where_given(whole)
        {
            return;
        }
        for held in self.empties_at(whole) {
            if !held.way.is_empty()
                || held.is_unsure
                || held.is_cast
                || held.holder == Holder::NoOne
            {
                continue;
            }
            let is_told = if !self.is_never(held.own) {
                self.strict_check_written_elements(access, own, &held)
            } else if self.is_never(own) {
                // (TypeScript's own error is that a `never` has no member.)
                Outcome::Held
            } else {
                self.strict_check_member_of_an_element(access, own, &held)
            };
            if is_told != Outcome::Held {
                return;
            }
        }
    }

    /// The check of what `access`, of a cast of an empty array that a variable alone holds, writes
    /// in it: what the cast names is the program's word for it, and the value is put in it.
    fn strict_check_put_by_a_cast(&mut self, access: Node) {
        let ast = self.ast;
        let whole = access.expression(ast);
        let mut operand = past_exclamations(ast, whole);
        while let Some(inner) = cast_value(ast, operand) {
            operand = past_exclamations(ast, inner);
        }
        if operand == past_exclamations(ast, whole)
            || !self.may_hold_an_empty_array(operand)
            || self.is_told_where_given(operand)
            || self.is_told_of_a_cast(whole)
        {
            return;
        }
        let (values, head) = self.values_written(access);
        let puts = if values.is_empty() && access.kind(ast) == SyntaxKind::ElementAccessExpression {
            self.puts_otherwise(access)
        } else {
            Vec::new()
        };
        if values.is_empty() && puts.is_empty() {
            return;
        }
        for held in self.empties_at(operand) {
            let Holder::Readers(reader) = held.holder else {
                continue;
            };
            let array = self.array_of_never(held.own);
            if !held.way.is_empty() || held.is_unsure || held.is_copied || !self.is_of_never(array)
            {
                continue;
            }
            for &value in &values {
                let node = if head.is_some() { value } else { access };
                let given = (value, self.type_written(value));
                if self.strict_check_put(given, (reader, Use::Puts), (node, head)) != Outcome::Held
                {
                    return;
                }
            }
            for put in &puts {
                let element = self.get_base_type_of_literal_type(put.ty);
                let added = (reader, element, Use::Puts);
                if self.strict_check_added(added, put.value, (access, None)) != Outcome::Held {
                    return;
                }
            }
        }
    }

    /// The values that `access`, by a method of the array or as the target of an assignment,
    /// writes in it, and the head of an error of an argument.
    fn values_written(&mut self, access: Node) -> (Vec<Node>, Option<&'static Message>) {
        let ast = self.ast;
        let call = access.parent(ast);
        let is_called =
            call.kind(ast) == SyntaxKind::CallExpression && call.expression(ast) == access;
        if is_called {
            let Some(from) = self.first_written((call, access)) else {
                return (Vec::new(), None);
            };
            let head = diag::Argument_of_type_0_is_not_assignable_to_parameter_of_type_1;
            let arguments = call.arguments(ast).iter().skip(from);
            return (arguments.collect(), Some(head));
        }
        let is_an_element = access.kind(ast) == SyntaxKind::ElementAccessExpression;
        let value = self.value_put(access).filter(|_| is_an_element);
        (value.into_iter().collect(), None)
    }

    /// Whether `name` is one of a variable, or of a part of one, whose declaration, or an
    /// assignment to it, has the error of what it holds: a use of it would say the same again.
    pub(super) fn is_told_where_given(&mut self, name: Node) -> bool {
        let ast = self.ast;
        let mut name = past_exclamations(ast, name);
        while matches!(
            name.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            name = past_exclamations(ast, name.expression(ast));
        }
        if self.strict_check.held_empties.apart.is_empty()
            || name.kind(ast) != SyntaxKind::Identifier
        {
            return false;
        }
        let symbol = self.get_resolved_symbol(name);
        let declaration = self.sym(symbol).value_declaration;
        let apart = &self.strict_check.held_empties.apart;
        // (Or a pattern around its name.)
        let mut at = declaration;
        while at.is_some() {
            if apart.contains(&at) || apart.contains(&at.name(ast)) {
                return true;
            }
            at = if at.kind(ast) == SyntaxKind::BindingElement {
                at.parent(ast).parent(ast)
            } else {
                Node::NIL
            };
        }
        if declaration.is_nil() || !declares_a_variable(ast, declaration) {
            return false;
        }
        let value = declaration.initializer(ast);
        if value.is_some() && self.is_reported_within(value) {
            return true;
        }
        let given = self.places_given(declaration);
        let apart = &self.strict_check.held_empties.apart;
        given.is_some_and(|given| given.places.iter().any(|place| apart.contains(place)))
    }

    /// The types that the holder of `held`, an element of its array, gives it, where TypeScript's
    /// type of the value is `own`.
    pub(super) fn types_of_an_element(&mut self, held: &HeldPart, own: TypeId) -> Vec<TypeId> {
        match held.holder {
            Holder::Place => vec![held.place],
            Holder::Readers(reader) if self.union_members(held.place).contains(&reader) => {
                self.elements_put(reader, own)
            }
            Holder::Readers(_) | Holder::NoOne => Vec::new(),
        }
    }

    /// The check that `access` reads a member that each type has which the holder of `held`, an
    /// element in the value of TypeScript's type `own`, gives it; and of what it writes there.
    fn strict_check_member_of_an_element(
        &mut self,
        access: Node,
        own: TypeId,
        held: &HeldPart,
    ) -> Outcome {
        let ast = self.ast;
        let is_named = access.kind(ast) == SyntaxKind::PropertyAccessExpression;
        if is_named && access.name(ast).kind(ast) != SyntaxKind::Identifier {
            return Outcome::Held;
        }
        let Some(Part::Member(name)) = self.member_accessed(access) else {
            return Outcome::Held;
        };
        let is_optional = access.question_dot_token(ast).is_some();
        // (TypeScript has the error of a member that its own type has not.)
        if !self.has_the_member(own, &name, is_optional) {
            return Outcome::Held;
        }
        for place in self.types_of_an_element(held, own) {
            if !self.has_the_member(place, &name, is_optional) {
                // (A test of the array around it may say more: `all.every((x) => ..)`.)
                let whole = past_exclamations(ast, access.expression(ast));
                if whole.kind(ast) == SyntaxKind::ElementAccessExpression {
                    let array = past_transparent(ast, whole.expression(ast));
                    let left = self.left_by_a_test_of_each(whole, array, place);
                    if self.has_the_member(left, &name, is_optional) {
                        continue;
                    }
                }
                let node = if is_named {
                    access.name(ast)
                } else {
                    access.argument_expression(ast)
                };
                let place = self.type_to_string_exported(place);
                let error = new_diagnostic_for_node(
                    ast,
                    node,
                    diag::Property_0_does_not_exist_on_type_1,
                    args![ast.names.text(&name).to_string(), place],
                );
                self.report_of_an_empty_array(vec![error], Some(ARRAY_INVARIANCE), None);
                return Outcome::Reported;
            }
            if let Some(value) = self.value_put(access)
                && let Some(slot) = self.type_of_the_part(place, &[Part::Member(name.clone())])
            {
                let outcome = self.strict_check_value_written(value, slot, (access, None));
                if outcome != Outcome::Held {
                    return outcome;
                }
            }
        }
        Outcome::Held
    }

    /// Whether each value of the type `ty` has the member `name`: past a `?.`, where it
    /// `is_optional`, each that is some.
    pub(super) fn has_the_member(&mut self, ty: TypeId, name: &Name, is_optional: bool) -> bool {
        self.union_members(ty).into_iter().all(|member| {
            let flags = self.ty(member).flags;
            if flags.intersects(TypeFlags::NULLABLE) {
                return is_optional;
            }
            if flags.intersects(TypeFlags::UNKNOWN) {
                return false;
            }
            if flags.intersects(TypeFlags::ANY | TypeFlags::NEVER) {
                return true;
            }
            let object = self.get_apparent_type(member);
            self.part_type(object, &Part::Member(name.clone()))
                .is_some()
        })
    }

    /// The value that an assignment gives `access`, where that is its target.
    fn value_put(&self, access: Node) -> Option<Node> {
        let ast = self.ast;
        let assignment = access.parent(ast);
        (assignment.kind(ast) == SyntaxKind::BinaryExpression
            && assignment.left(ast) == access
            && self.is_aliasing_assignment(assignment))
        .then(|| assignment.right(ast))
    }

    /// The check that what `access`, by a method of the array or as the target of an assignment,
    /// writes in the array `held` of `whole`, of TypeScript's type `own`, is of the type that its
    /// holder has.
    fn strict_check_written_elements(
        &mut self,
        access: Node,
        own: TypeId,
        held: &HeldPart,
    ) -> Outcome {
        let ast = self.ast;
        let array = self.array_of_never(held.own);
        if held.is_copied || !self.is_of_never(array) {
            return Outcome::Held;
        }
        let (values, head) = self.values_written(access);
        if values.is_empty() && access.kind(ast) == SyntaxKind::ElementAccessExpression {
            return self.strict_check_put_otherwise(access, held);
        }
        // (Of an array that TypeScript says has no element, it has the error of a value.)
        let own = self.array_of_never(own);
        let is_told = self.is_of_never(own);
        for value in values {
            let node = if head.is_some() { value } else { access };
            let outcome = match held.holder {
                Holder::Readers(reader) => {
                    let given = (value, self.type_written(value).filter(|_| !is_told));
                    self.strict_check_put(given, (reader, Use::Adds), (node, head))
                }
                _ => {
                    let place = self.members_of_a_value(held.place, held.own);
                    let Some(slot) = self.type_of_the_part(place, &[Part::Element]) else {
                        return Outcome::Held;
                    };
                    if is_told {
                        self.strict_check_empties_written(value, slot, (node, head))
                    } else {
                        self.strict_check_value_written(value, slot, (node, head))
                    }
                }
            };
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
    }

    /// The position of the first argument of `call` that it writes in its receiver, where its
    /// callee, `access`, is a method of the library's array that writes one.
    fn first_written(&mut self, (call, access): (Node, Node)) -> Option<usize> {
        let signature = self.resolved_call(call)?;
        let method = self.declared_as(signature);
        let is_a_librarys = method.is_some()
            && self.is_prelude_declaration(method)
            && self.is_a_librarys(access.expression(self.ast), method.parent(self.ast));
        if !is_a_librarys {
            return None;
        }
        let (owner, name) = self.names_of_a_librarys(method)?;
        WRITES
            .iter()
            .find(|(written, _)| owner == "Array" && *written == name)
            .map(|&(_, from)| from)
    }

    /// The relation of `value`, an argument or what an assignment writes, to the type `slot` that
    /// it is held at.
    fn strict_check_value_written(
        &mut self,
        value: Node,
        slot: TypeId,
        place: (Node, Option<&'static Message>),
    ) -> Outcome {
        if let Some(given) = self.type_written(value) {
            let is_spread = is_spread_element(self.ast, value);
            let apart = if !self.is_type_assignable_to(given, slot) {
                Some(Apart::Unassignable(given, slot))
            } else if is_spread && !self.is_held_as(given, slot)
                || !is_spread && !self.is_taken_by((given, slot), value)
            {
                Some(Apart::Held(given, slot))
            } else {
                None
            };
            if let Some(apart) = apart {
                return self.report_apart(apart, value, place, None);
            }
        }
        self.strict_check_empties_written(value, slot, place)
    }

    /// TypeScript's type of `value`, or of each element of a spread, as an array has it.
    fn type_written(&mut self, value: Node) -> Option<TypeId> {
        let mut given = self.type_of_value(value_of(self.ast, value));
        if given.is_some() && is_spread_element(self.ast, value) {
            given = self.type_of_a_step(given);
        }
        given.is_some().then_some(given)
    }

    /// The relation of the holders of the empty arrays of `value`, and of what is read of one, to
    /// the type `slot` at which the array has it that it is written in.
    fn strict_check_empties_written(
        &mut self,
        value: Node,
        slot: TypeId,
        place: (Node, Option<&'static Message>),
    ) -> Outcome {
        let found = self.empties_written(value);
        let (value, target) = (value_of(self.ast, value), (slot, RunOf::Plain));
        self.strict_check_held_empties(target, (value, found), place, None)
    }

    /// The check of `value`, an element that is put in the empty array of `reader`, with those
    /// that read it: of TypeScript's type of it, where that says what it is, and of those that
    /// its own holders give it.
    fn strict_check_put(
        &mut self,
        (value, own): (Node, Option<TypeId>),
        (reader, of): (TypeId, Use),
        place: (Node, Option<&'static Message>),
    ) -> Outcome {
        if let Some(own) = own {
            let element = self.get_base_type_of_literal_type(own);
            let outcome = self.strict_check_added((reader, element, of), value, place);
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        for held in self.empties_written(value) {
            if !held.way.is_empty() || !self.is_never(held.own) {
                continue;
            }
            for element in self.types_of_an_element(&held, held.own) {
                let outcome = self.strict_check_added((reader, element, of), value, place);
                if outcome != Outcome::Held {
                    return outcome;
                }
            }
        }
        Outcome::Held
    }

    /// The places that hold an empty array of `value`, or of each element of a spread.
    fn empties_written(&mut self, value: Node) -> Vec<HeldPart> {
        let whole = value_of(self.ast, value);
        if !self.may_hold_an_empty_array(whole) {
            return Vec::new();
        }
        let mut found = self.empties_at(whole);
        found.retain(|held| !held.is_unsure);
        if whole == value {
            return found;
        }
        found
            .iter()
            .filter_map(|held| self.element_held(held))
            .collect()
    }
}

/// `value`, past each `!` and what else gives its operand as it is.
fn past_exclamations(ast: &Ast, value: Node) -> Node {
    let mut value = past_transparent(ast, value);
    while value.kind(ast) == SyntaxKind::NonNullExpression {
        value = past_transparent(ast, value.expression(ast));
    }
    value
}

/// Whether `declaration` declares the name of a variable or a parameter.
fn declares_a_variable(ast: &Ast, declaration: Node) -> bool {
    matches!(
        declaration.kind(ast),
        SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement | SyntaxKind::Parameter
    )
}

/// The value `value`, or what of it a spread takes apart.
fn value_of(ast: &Ast, value: Node) -> Node {
    if is_spread_element(ast, value) {
        value.expression(ast)
    } else {
        value
    }
}
