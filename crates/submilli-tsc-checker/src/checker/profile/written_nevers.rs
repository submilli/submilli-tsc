//! Whether the program writes the `never` that an element of an empty array, or the array, is
//! given to (PRF-455, I-3988; D-2102): `const u: { v: never } = { v: c[0]! };`,
//! `const u: never[] = c;` of a `const c = (o = []);`.
//!
//! TypeScript types both values by the empty array, as a `never` and a `never[]`, so that the
//! place takes them. Most such places have the type from it too, inferred or asked for
//! (`typeof c`), and say no more of the value than it does. One that the program writes says that
//! there is none: it takes no element, nor an array that has any. So the type is asked for by its
//! nodes: the one that is written for the whole of the value, and that of each member on the way
//! to the part.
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

use super::empty_reads::{Apart, DEPTH};
use super::held_empties::{HeldPart, Holder};
use super::joint_types::Part;
use super::relations::Outcome;
use super::shared_parts::Way;
use super::written_values::{cast_value, object_ways, past_non_null, past_transparent};
use crate::diagnostics::Message;
use crate::prelude::*;

/// Most nodes of a written type, and of those that it names, that are read.
const NODES: usize = 4096;

/// Most members on the way to the target of an assignment.
const LEVELS: usize = 64;

/// A part of a value that a place has at `never`, or as an array of it.
struct OfNone {
    /// The way to it from the whole of the value.
    way: Way,
    slot: TypeId,
    held: HeldPart,
}

impl Checker<'_> {
    /// The error of a place of the type `target` that is given the value `value` with `held`, or
    /// `argument` of a call, where the program writes that it has no such element, and the holder
    /// gives it one; none where it says nothing of that.
    pub(super) fn strict_check_written_nevers(
        &mut self,
        (target, held): (TypeId, &HeldPart),
        (value, argument): (Node, Option<(Node, i32)>),
        place: (Node, Option<&'static Message>),
        mut output: Option<&mut Vec<Diagnostic>>,
    ) -> Option<Outcome> {
        if held.holder == Holder::NoOne || held.is_unsure || held.is_cast {
            return None;
        }
        let mut parts = Vec::new();
        self.parts_of_none(target, held, &mut parts);
        if parts.is_empty() {
            return None;
        }
        let (written, way) = self.type_written_for(value, argument)?;
        let call = argument.map(|(call, _)| call);
        let mut is_any_written = false;
        for part in parts {
            if self.is_cast_within(value, &part.way) {
                continue;
            }
            let whole: Way = way.iter().chain(&part.way).cloned().collect();
            if !self.is_written_out((written, &whole), call) {
                continue;
            }
            is_any_written = true;
            if let Holder::Readers(reader) = part.held.holder {
                self.note_a_reader_of_none(reader, place.0);
            }
            for given in self.types_given_to_none(&part) {
                let apart = Apart::Unassignable(given, part.slot);
                let outcome = self.report_apart(apart, value, place, output.as_deref_mut());
                if outcome != Outcome::Held {
                    return Some(outcome);
                }
            }
        }
        is_any_written.then_some(Outcome::Held)
    }

    /// Whether the part `way` of `value`, by the literals that it is written in, may be what the
    /// program casts to a type: a cast to `never` is its own word.
    fn is_cast_within(&mut self, value: Node, way: &[Option<Part>]) -> bool {
        let ast = self.ast;
        let mut left = NODES;
        let mut pending = vec![(value, way)];
        while let Some((value, way)) = pending.pop() {
            let Some(rest) = left.checked_sub(1) else {
                return false;
            };
            left = rest;
            let value = past_non_null(ast, value);
            let mut ways = Vec::new();
            if object_ways(ast, value, &mut ways) {
                pending.extend(ways.into_iter().map(|value| (value, way)));
                continue;
            }
            if cast_value(ast, value).is_some() {
                return true;
            }
            let Some((part, beyond)) = way.split_first() else {
                continue;
            };
            match value.kind(ast) {
                SyntaxKind::ObjectLiteralExpression => {
                    for property in value.properties(ast).iter() {
                        if property.kind(ast) == SyntaxKind::PropertyAssignment
                            && self.name_it_writes(property).map(Part::Member) == *part
                        {
                            pending.push((property.initializer(ast), beyond));
                        }
                    }
                }
                SyntaxKind::ArrayLiteralExpression => {
                    for (position, element) in value.elements(ast).iter().enumerate() {
                        let at = Some(self.element_at(position));
                        if *part == at || *part == Some(Part::Element) {
                            pending.push((element, beyond));
                        }
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// The types at which the holder of `part` has it, where that may be any value.
    fn types_given_to_none(&mut self, part: &OfNone) -> Vec<TypeId> {
        let never = self.never_type;
        let is_an_array = !self.is_never(part.held.own);
        let mut found = match part.held.holder {
            Holder::Place => vec![part.held.place],
            Holder::Readers(reader) => self.elements_put(reader, never),
            Holder::NoOne => Vec::new(),
        };
        if is_an_array {
            for ty in &mut found {
                if part.held.holder == Holder::Place {
                    *ty = self.as_written_to(*ty);
                } else {
                    *ty = self.create_array_type(*ty);
                }
            }
        }
        found.retain(|&ty| !self.is_never(ty) && !self.is_of_never(ty));
        found
    }

    /// Adds to `found` the parts of `held` that a place of the type `target` has at `never`, or as
    /// an array of that.
    fn parts_of_none(&mut self, target: TypeId, held: &HeldPart, found: &mut Vec<OfNone>) {
        let way = held.way.iter().cloned().collect::<Option<Vec<Part>>>();
        let Some(slot) = way.and_then(|way| self.type_of_the_part(target, &way)) else {
            return;
        };
        let whole = HeldPart {
            way: Vec::new(),
            ..held.clone()
        };
        let mut pending = vec![(held.way.clone(), slot, whole, 0_usize)];
        while let Some((way, slot, held, level)) = pending.pop() {
            if level > DEPTH || way.len() > DEPTH || found.len() >= NODES {
                continue;
            }
            let level = level.saturating_add(1);
            if let Some((slot, held)) = self.given_by_functions(slot, &held) {
                // (Its type is a part of the node that the function's is.)
                pending.push((way, slot, held, level));
                continue;
            }
            let own = self.array_of_never(held.own);
            if self.is_never(own) || self.is_of_never(own) {
                let taken = if self.is_never(own) {
                    slot
                } else {
                    self.array_of_never(slot)
                };
                let is_of_none = if self.is_never(own) {
                    self.is_never(taken)
                } else {
                    let element = self.element_type(taken, None);
                    element.is_some() && self.is_never(element)
                };
                if is_of_none {
                    let held = HeldPart { own, ..held };
                    found.push(OfNone {
                        way,
                        slot: taken,
                        held,
                    });
                }
                continue;
            }
            if !held.is_given {
                continue;
            }
            for (part, held) in self.parts_of_never(&held) {
                if let Some(slot) = self.type_of_the_part(slot, std::slice::from_ref(&part)) {
                    let way = way.iter().cloned().chain([Some(part)]).collect();
                    pending.push((way, slot, held, level));
                }
            }
        }
    }

    /// The type that the program writes for what takes `value`, a declaration, the function that
    /// returns it, the target of its assignment, or the parameter of `argument`, and the way there
    /// from what that type is of.
    fn type_written_for(
        &mut self,
        value: Node,
        argument: Option<(Node, i32)>,
    ) -> Option<(Node, Way)> {
        let ast = self.ast;
        // (A cast to `never` is the program's own word.)
        if cast_value(ast, past_transparent(ast, value)).is_some() {
            return None;
        }
        let written = if let Some((call, position)) = argument {
            let signature = self.resolved_call(call)?;
            let declaration = self.declared_as(signature);
            let position = usize::try_from(position).ok()?;
            if declaration.is_nil() || !is_function_like(ast, declaration) {
                return None;
            }
            let parameters = declaration.parameters(ast);
            let parameter = match parameters.iter().nth(position) {
                Some(parameter) => parameter,
                None => parameters.iter().last()?,
            };
            parameter.type_(ast)
        } else {
            let mut at = value;
            let around = loop {
                let around = at.parent(ast);
                if !matches!(
                    around.kind(ast),
                    SyntaxKind::ParenthesizedExpression | SyntaxKind::ConditionalExpression
                ) {
                    break around;
                }
                at = around;
            };
            match around.kind(ast) {
                SyntaxKind::VariableDeclaration
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::ArrowFunction => around.type_(ast),
                SyntaxKind::ReturnStatement => {
                    let function = find_ancestor(ast, around, |each| is_function_like(ast, each));
                    if function.is_nil() {
                        return None;
                    }
                    function.type_(ast)
                }
                SyntaxKind::BinaryExpression if around.right(ast) == at => {
                    return self.type_written_for_a_target(around.left(ast));
                }
                _ => Node::NIL,
            }
        };
        written.is_some().then(|| (written, Way::new()))
    }

    /// See [`Checker::type_written_for`], of the target `target` of an assignment.
    fn type_written_for_a_target(&mut self, target: Node) -> Option<(Node, Way)> {
        let ast = self.ast;
        let mut way = Way::new();
        let mut at = past_non_null(ast, target);
        while matches!(
            at.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            if way.len() >= LEVELS {
                return None;
            }
            let part = self.part_accessed(at)?;
            let whole = past_non_null(ast, at.expression(ast));
            let of = self.type_of_value(whole);
            if let Some(written) = self.type_written_for_a_member(of, &part).flatten() {
                way.reverse();
                return Some((written, way));
            }
            way.push(Some(part));
            at = whole;
        }
        if at.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        way.reverse();
        let written = self.variable_named(at)?.type_(ast);
        written.is_some().then_some((written, way))
    }

    /// The type that is written for the member `part` of a value of the type `ty`; none of it
    /// where none is, and none where no node declares it.
    fn type_written_for_a_member(&mut self, ty: TypeId, part: &Part) -> Option<Option<Node>> {
        let Part::Member(name) = part else {
            return None;
        };
        if ty.is_nil() {
            return None;
        }
        let object = self.get_non_nullable_type(ty);
        let object = self.get_apparent_type(object);
        let property = self.get_property_of_type(object, name);
        if property.is_nil() {
            return None;
        }
        let declaration = self.sym(property).value_declaration;
        if declaration.is_nil() {
            return None;
        }
        let written = declaration.type_(self.ast);
        Some(written.is_some().then_some(written))
    }

    /// Whether the program writes out the type of the part `way` of a value of the type that the
    /// node `written` is, and asks for that of no value: for the type parameters of the function
    /// that `call` calls, and of what it is a method of, where it gives these itself.
    fn is_written_out(&mut self, (written, way): (Node, &Way), call: Option<Node>) -> bool {
        let mut left = NODES;
        if !self.states_its_types(written, call, &mut left) {
            return false;
        }
        let mut ty = self.get_type_from_type_node(written);
        for part in way {
            let Some(part) = part else {
                return false;
            };
            // (A function's result is a part of its type's node.)
            while let Some(result) = self.result_of(ty) {
                let Some(rest) = left.checked_sub(1) else {
                    return false;
                };
                left = rest;
                ty = result;
            }
            match self.type_written_for_a_member(ty, part) {
                Some(None) => return false,
                Some(Some(member)) if !self.states_its_types(member, None, &mut left) => {
                    return false;
                }
                _ => {}
            }
            let Some(next) = self.type_of_the_part(ty, std::slice::from_ref(part)) else {
                return false;
            };
            ty = next;
        }
        true
    }

    /// Whether the type node `written`, and each alias that it names, is of no value's type
    /// (`typeof c`), nor of one that a call infers.
    fn states_its_types(&mut self, written: Node, call: Option<Node>, left: &mut usize) -> bool {
        let ast = self.ast;
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![written];
        while let Some(node) = pending.pop() {
            let Some(rest) = left.checked_sub(1) else {
                return false;
            };
            *left = rest;
            match node.kind(ast) {
                SyntaxKind::TypeQuery | SyntaxKind::ImportType | SyntaxKind::InferType => {
                    return false;
                }
                SyntaxKind::TypeReference => {
                    let symbol = self.get_symbol_from_type_reference(node);
                    for declaration in self.sym(symbol).declarations.to_vec() {
                        if !met.insert(declaration) {
                            continue;
                        }
                        match declaration.kind(ast) {
                            SyntaxKind::TypeAliasDeclaration
                                if !self.is_prelude_declaration(declaration) =>
                            {
                                pending.push(declaration.type_(ast));
                            }
                            SyntaxKind::TypeParameter
                                if !self.is_given_its_type((declaration, call), left) =>
                            {
                                return false;
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        true
    }

    /// Whether the program writes what the type parameter `parameter` is: the one of an alias, a
    /// class or an interface, where it names that; of a function, where `call` does.
    fn is_given_its_type(
        &mut self,
        (parameter, call): (Node, Option<Node>),
        left: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let owner = parameter.parent(ast);
        let Some(call) = call else {
            return !is_function_like(ast, owner);
        };
        if is_function_like(ast, owner) {
            let given: Vec<Node> = call.type_arguments(ast).iter().collect();
            return !given.is_empty()
                && given
                    .into_iter()
                    .all(|given| self.states_its_types(given, None, left));
        }
        if owner.kind(ast) == SyntaxKind::TypeAliasDeclaration {
            return true;
        }
        // (Of what the method is of: a variable of a written type.)
        let Some(receiver) = self.receiver_of(call) else {
            return false;
        };
        let name = past_non_null(ast, receiver);
        if name.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let written = self
            .variable_named(name)
            .map_or(Node::NIL, |declaration| declaration.type_(ast));
        written.is_some() && self.states_its_types(written, None, left)
    }
}
