//! What a member of an object literal written at a site may be besides the
//! value written there, and what besides the site may hold the literal.
//!
//! TypeScript types the member `o` of `{ o: { v: "a" }, [k]: inner }` by the
//! value written at `o`, whatever a key `k` of the type `string` writes after
//! it, and so of a spread whose index signature may name it (`{ o: …, ...r }`
//! of an `r: Record<string, T>`). JavaScript's member may be the later value,
//! which row `writable-member-invariance` (O-21) then relates to the target's
//! member as the first one (I-893, [`Checker::hook_later_values`]).
//!
//! A literal written at a site is held there alone (D-933), but by a member
//! that JavaScript passes the literal to as its `this`: an interface's method
//! read off another object (`{ v: "a", keep: other.keep }`) may keep it at the
//! type of its own `this`, and writes through the site's place are then seen
//! there (I-896, [`Checker::may_keep_its_object`]). A function declared
//! otherwise has no `this` (row `this-outside-class`, O-60).
//!
//! What it does not own: a method held at a function's type before
//! (`const f: () => void = other.keep`), which no type tells from another
//! function.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin; the pin's code calls it through
//! [`Checker::hook_member_variance`]; Go: none.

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

use super::fresh_values::STEPS;
use super::relations::Undecided;
use super::written_values::{member_name, ways_out};
use crate::prelude::*;

/// What a value may be that is read off another object ([`Checker::method_of_a_member`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Read {
    /// No member of an object.
    None,
    /// A member of an object, of this type.
    Of(TypeId),
    /// One that the walk's bound left untold.
    Untold,
}

impl Checker<'_> {
    /// Row `writable-member-invariance` (O-21), where the pin related the
    /// member `source_prop` of `source`, an object literal's type, to
    /// `target_prop` (I-893): each value that a computed name or a spread
    /// written after the member may give it is related to the target's member
    /// too. Only a failure that a hook makes counts: a value that is not of
    /// the member's type at all is one TypeScript accepts there.
    pub(super) fn hook_later_values(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        (source_prop, target_prop): (SymbolId, SymbolId),
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let ast = self.ast;
        let declaration = self.sym(source_prop).value_declaration;
        if declaration.is_nil()
            || declaration.parent(ast).kind(ast) != SyntaxKind::ObjectLiteralExpression
        {
            return Ternary::TRUE;
        }
        let literal = declaration.parent(ast);
        let written = self.unnamed_members(literal);
        let after = |property: Node| property.pos(ast) > declaration.pos(ast);
        if !written.last().is_some_and(|&last| after(last)) {
            return Ternary::TRUE;
        }
        // (A spread's member is of a literal written elsewhere. A literal that
        // spreads a type parameter's value is an intersection with it.)
        let parts = if self.ty(source).flags.intersects(TypeFlags::INTERSECTION) {
            self.ty(source).types().to_vec()
        } else {
            vec![source]
        };
        if !parts
            .into_iter()
            .any(|part| self.object_literal_of(part) == Some(literal))
        {
            return Ternary::TRUE;
        }
        if !self.strict_check.deciding {
            // (No answer: a relation that holds is kept.)
            self.abandon_undecided();
            return Ternary::FALSE;
        }
        let name = self.sym(source_prop).name.clone();
        let view = self.get_non_missing_type_of_symbol(target_prop);
        let mut relate = |c: &mut Self, value: TypeId, report_errors: bool| {
            let value = c.get_regular_type_of_object_literal(value);
            c.is_related_to_ex(
                r,
                value,
                view,
                RecursionFlags::BOTH,
                report_errors,
                None,
                intersection_state,
            )
        };
        // Of members of one type, the first asks what each value gives, so a
        // literal of many members and many computed names is not walked for
        // each member.
        let failing = match self.strict_check.later_values.get(&(literal, view)) {
            Some(known) => Rc::clone(known),
            None => {
                let mut failing = Vec::new();
                let mut settled = true;
                for &property in written.iter() {
                    for value in self.values_it_may_give(property, None) {
                        let (related, by_hook) = self.relate_apart(|c| relate(c, value, false));
                        settled &= related != Ternary::MAYBE;
                        if related == Ternary::FALSE && by_hook {
                            failing.push(property);
                            break;
                        }
                    }
                }
                let failing: Rc<[Node]> = failing.into();
                // (An answer that a relation around it assumes is its own.)
                if settled {
                    let known = Rc::clone(&failing);
                    self.strict_check
                        .later_values
                        .insert((literal, view), known);
                }
                failing
            }
        };
        for &property in failing.iter().filter(|&&property| after(property)) {
            for value in self.values_it_may_give(property, Some(&name)) {
                if self.relate_apart(|c| relate(c, value, false)) != (Ternary::FALSE, true) {
                    continue;
                }
                let related = relate(self, value, report_errors);
                if report_errors {
                    let name = self.symbol_to_string(target_prop);
                    self.report_error(r, diag::Types_of_property_0_are_incompatible, args![name]);
                }
                return related;
            }
        }
        Ternary::TRUE
    }

    /// The members of no name known there, and the spreads, that the object
    /// literal `literal` writes, in its order; found once.
    fn unnamed_members(&mut self, literal: Node) -> Rc<[Node]> {
        let ast = self.ast;
        let known = self.strict_check.unnamed_members.entry(literal);
        let found = known.or_insert_with(|| {
            literal
                .properties(ast)
                .iter()
                .filter(|&property| {
                    property.kind(ast) == SyntaxKind::SpreadAssignment
                        || member_name(ast, property).is_none()
                })
                .collect()
        });
        Rc::clone(found)
    }

    /// The types of the values that `property`, of a computed name or a
    /// spread, may give the member `name` of its object literal, beyond those
    /// TypeScript's type of the member tells; of no name, those it may give
    /// any member.
    fn values_it_may_give(&mut self, property: Node, name: Option<&Name>) -> Vec<TypeId> {
        let ast = self.ast;
        if property.kind(ast) != SyntaxKind::SpreadAssignment {
            let Some(key) = self.computed_key(property) else {
                return Vec::new();
            };
            if name.is_some_and(|name| !self.may_be_named(key, name)) {
                return Vec::new();
            }
            return vec![if property.kind(ast) == SyntaxKind::PropertyAssignment {
                self.type_as_made(property.initializer(ast))
            } else {
                self.get_type_of_symbol(property.symbol(ast))
            }];
        }
        let spread = self.type_as_made(property.expression(ast));
        let mut values = Vec::new();
        let mut parts = Vec::new();
        for part in self.union_members(spread) {
            // (The literal's type is an intersection with a spread type
            // parameter: its part tells none of what the constraint does.)
            let constraint = self.get_base_constraint_or_type(part);
            let generic = constraint != part;
            let members = self.union_members(constraint);
            parts.extend(members.into_iter().map(|member| (member, generic)));
        }
        for (part, generic) in parts {
            if !self.ty(part).flags.intersects(TypeFlags::OBJECT) {
                continue;
            }
            let Some(name) = name else {
                for info in self.get_index_infos_of_type(part).to_vec() {
                    values.push(self.index_info(info).value_type);
                }
                if generic {
                    for known in self.get_properties_of_type(part).to_vec() {
                        values.push(self.type_a_spread_gives(known));
                    }
                }
                continue;
            };
            // (A member it is known to have is part of TypeScript's type.)
            let known = self.get_property_of_type(part, name);
            if known.is_some() {
                if generic {
                    values.push(self.type_a_spread_gives(known));
                }
                continue;
            }
            let text = self.ast.names.text(name).to_owned();
            let info = self.get_applicable_index_info_for_name(part, &text);
            if info.is_some() {
                values.push(self.index_info(info).value_type);
            }
        }
        values
    }

    /// The type of the value that a spread gives by its member `known`: where it
    /// is left out, or `undefined`, TypeScript keeps the member before it.
    fn type_a_spread_gives(&mut self, known: SymbolId) -> TypeId {
        let ty = self.get_non_missing_type_of_symbol(known);
        if self.sym(known).flags.intersects(SymbolFlags::OPTIONAL) {
            return self.get_type_with_facts(ty, TypeFacts::NE_UNDEFINED);
        }
        ty
    }

    /// Whether a key of the type `key` may be the name `name`.
    pub(super) fn may_be_named(&mut self, key: TypeId, name: &Name) -> bool {
        self.union_members(key).into_iter().any(|member| {
            let flags = self.ty(member).flags;
            if flags.intersects(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE) {
                return self.get_property_name_from_type_as_name(member) == *name;
            }
            if flags.intersects(TypeFlags::NUMBER_LIKE) {
                return is_numeric_literal_name(self.ast.names.text(name));
            }
            !flags.intersects(TypeFlags::ES_SYMBOL_LIKE)
        })
    }

    /// Whether a member of the object literal `source` is the type of is a
    /// method that an interface of the program's declares, whose function is
    /// not written there: its call passes it the literal as `this`, which it
    /// may keep. (A class's method read as a value is no value the lowering
    /// has, and the library's own keep no `this`.)
    pub(super) fn may_keep_its_object(&mut self, source: TypeId) -> bool {
        let Some(literal) = self.object_literal_of(source) else {
            return false;
        };
        if let Some(&known) = self.strict_check.kept_by_a_member.get(&source) {
            return known;
        }
        let ast = self.ast;
        // (The types the literal's check gave: a member's symbol of the
        // tree would check its value again.)
        let mut types = Vec::new();
        let mut values = Vec::new();
        for property in self.get_properties_of_type(source).to_vec() {
            let declaration = self.sym(property).value_declaration;
            if declaration.is_some()
                && declaration.parent(ast) == literal
                && matches!(
                    declaration.kind(ast),
                    SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment
                )
            {
                let ty = self.get_type_of_symbol(property);
                types.push(ty);
                values.push((ty, declaration));
            }
        }
        for info in self.get_index_infos_of_type(source).to_vec() {
            types.push(self.index_info(info).value_type);
        }
        let mut found = types
            .into_iter()
            .any(|ty| self.is_an_interface_s_method(ty));
        for (ty, property) in values {
            if found {
                break;
            }
            found = match self.method_of_a_member(ty, property) {
                Ok(Read::None) => false,
                Ok(Read::Of(ty)) => self.is_an_interface_s_method(ty),
                Ok(Read::Untold) => true,
                // (No answer: a relation that holds is kept.)
                Err(Undecided) => {
                    self.abandon_undecided();
                    return false;
                }
            };
        }
        self.strict_check.kept_by_a_member.insert(source, found);
        found
    }

    /// Whether a function of the type `ty`, or of a member of the union it is,
    /// is a method that an interface of the program's declares.
    fn is_an_interface_s_method(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().any(|member| {
            self.get_signatures_of_type(member, SignatureKind::CALL)
                .to_vec()
                .into_iter()
                .any(|signature| {
                    let declaration = self.sig(signature).declaration;
                    declaration.is_some()
                        && declaration.kind(self.ast) == SyntaxKind::MethodSignature
                        && !self.is_prelude_declaration(declaration)
                })
        })
    }

    /// Whether a value of the type `ty` may be a function.
    fn is_called(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().any(|member| {
            !self
                .get_signatures_of_type(member, SignatureKind::CALL)
                .is_empty()
        })
    }

    /// The member of another object that the member `property` of an object
    /// literal, of the type `ty`, is, where a cast or the written type of a
    /// variable that nothing assigns again hides it (`const f: () => void =
    /// h.keep; { v: "a", keep: f }`, I-1526); none where `ty` tells its function,
    /// or the value is no such read. Told where the files are checked.
    pub(super) fn method_of_a_member(
        &mut self,
        ty: TypeId,
        property: Node,
    ) -> Result<Read, Undecided> {
        let ast = self.ast;
        let value = match property.kind(ast) {
            SyntaxKind::PropertyAssignment => property.initializer(ast),
            SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
            _ => return Ok(Read::None),
        };
        let mut ways = Vec::new();
        ways_out(ast, value, &mut ways);
        let mut found = Read::None;
        for way in ways {
            let Some(value) = self.value_hidden_by(way) else {
                continue;
            };
            let read = match self.member_that_it_is(value) {
                Ok(Read::None) => continue,
                read => read,
            };
            if !self.is_called(ty) {
                return Ok(Read::None);
            }
            found = self.either_read(found, read?);
        }
        Ok(found)
    }

    /// The value that `way` hides the type of: a cast's or a `!`'s operand, and
    /// what a variable that nothing assigns again was given.
    fn value_hidden_by(&mut self, way: Node) -> Option<Node> {
        let ast = self.ast;
        match way.kind(ast) {
            SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::NonNullExpression => Some(way.expression(ast)),
            SyntaxKind::Identifier => self.value_of_variable(way),
            _ => None,
        }
    }

    /// The member of an object that the value `value` is, on any way out of it,
    /// through what each hides ([`Checker::value_hidden_by`]). Each value is
    /// walked once: one that a walk found none from holds none, and one that a
    /// walk found a member from before the files are checked waits for that.
    fn member_that_it_is(&mut self, asked: Node) -> Result<Read, Undecided> {
        let ast = self.ast;
        let mut found = Read::None;
        let mut walked: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![asked];
        while let Some(value) = pending.pop() {
            if let Some(&known) = self.strict_check.members_that_are.get(&value) {
                found = self.either_read(found, known);
                continue;
            }
            if !self.strict_check.deciding && self.strict_check.members_to_ask.contains(&value) {
                self.strict_check.members_to_ask.insert(asked);
                return Err(Undecided);
            }
            if !walked.insert(value) {
                continue;
            }
            if walked.len() > STEPS {
                found = Read::Untold;
                break;
            }
            let mut ways = Vec::new();
            ways_out(ast, value, &mut ways);
            for way in ways {
                if matches!(
                    way.kind(ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                ) {
                    if !self.strict_check.deciding {
                        self.strict_check.members_to_ask.insert(asked);
                        return Err(Undecided);
                    }
                    let read = Read::Of(self.type_of_value(way));
                    found = self.either_read(found, read);
                } else {
                    pending.extend(self.value_hidden_by(way));
                }
            }
        }
        if found == Read::None {
            let none = walked.into_iter().map(|value| (value, Read::None));
            self.strict_check.members_that_are.extend(none);
        } else {
            self.strict_check.members_that_are.insert(asked, found);
        }
        Ok(found)
    }

    /// The read that is `one` or `other`.
    fn either_read(&mut self, one: Read, other: Read) -> Read {
        match (one, other) {
            (Read::None, read) | (read, Read::None) => read,
            (Read::Of(one), Read::Of(other)) if one == other => Read::Of(one),
            (Read::Of(one), Read::Of(other)) => Read::Of(self.get_union_type_ex(
                &[one, other],
                UnionReduction::LITERAL,
                None,
                TypeId::NIL,
            )),
            _ => Read::Untold,
        }
    }
}
