//! The values of a site that TypeScript tells by another's type (I-888,
//! D-1229): beside a literal made there, a value that another place holds.
//!
//! Two object literals of one shape are subtypes of each other, so of the
//! elements of `[{ o: { v: "a" } }, { o: kept }]` TypeScript keeps the first
//! one's type, whose `o` is a literal the site alone holds, and the row
//! `writable-member-invariance` (O-21) relates `kept` as one. The second is a
//! value of the union (what `absorbed` checks, D-924), not one that the
//! site's place may view at a wider type.
//!
//! So where a union within a site's value dropped a member
//! (`Checker::note_union_at`), the site is related again, once its pair held,
//! at the type that tells each operand apart: an array literal's elements, a
//! conditional's branches, a logical operator's operands, the values of the
//! computed names of an object literal, each of its own type, with the
//! literals around them. Each part keeps the pin's type, so each literal is
//! held as it is in the pin's (`Checker::is_held_here`), and only a hook's
//! failure is the site's. No site whose value dropped nothing builds a type.
//!
//! The same mark misleads where a site reads a part of a literal written there
//! (D-1235): `[{ v: "a" }, kept][1]` is of the first element's fresh type, and
//! `({ o: { v: "a" }, [k]: kept }).o` of the first `o`'s. That value's type is
//! built from what is written (`fresh_values`), which tells what the read
//! gives, and the site related to it.
//!
//! The same type is built for another question ([`Telling::Objects`], D-1977):
//! which values may be beside an object literal of no member, or in its place
//! (`object_places`, which says what each part of a value that is written
//! nowhere is of).
//!
//! What it does not own: the types of what a call makes (`fresh_values`), and
//! the report of a dropped member that is not of the union (`absorbed`),
//! which stands for the site's.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin, and nothing in the pin's code calls it; Go: none.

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

use super::object_places::Telling;
use super::relations::Undecided;
use super::written_values::{is_value, member_name, past_transparent};
use crate::prelude::*;

/// Most levels of a value whose operands are told apart: those of the syntax
/// a program may have (row `front-end-limits`).
pub(super) const LEVELS: usize = 256;

/// Source positions a bucket of [`PlacedNodes`] holds.
const BUCKET: i32 = 64;

/// Nodes of the program by their place in it: those within a node are found
/// by its span.
#[derive(Default)]
pub(super) struct PlacedNodes {
    nodes: FxHashSet<Node>,
    /// By file and by the position of a node's start, in buckets.
    by_place: FxHashMap<(Node, i32), Vec<(i32, Node)>>,
}

impl PlacedNodes {
    pub(super) fn insert(&mut self, ast: &Ast, node: Node) {
        if self.nodes.insert(node) {
            let (file, pos) = (get_source_file_of_node(ast, node), node.pos(ast));
            let bucket = self.by_place.entry((file, pos / BUCKET)).or_default();
            bucket.push((pos, node));
        }
    }

    fn contains(&self, node: Node) -> bool {
        self.nodes.contains(&node)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The nodes that start within `node`.
    pub(super) fn within(&self, ast: &Ast, node: Node) -> Vec<Node> {
        if self.nodes.is_empty() {
            return Vec::new();
        }
        let file = get_source_file_of_node(ast, node);
        let span = node.pos(ast)..node.end(ast);
        (span.start / BUCKET..=span.end / BUCKET)
            .filter_map(|bucket| self.by_place.get(&(file, bucket)))
            .flatten()
            .filter(|(pos, _)| span.contains(pos))
            .map(|&(_, found)| found)
            .collect()
    }
}

/// What the sites of a program ask of its unions.
#[derive(Default)]
pub(super) struct ValuesApart {
    /// The nodes whose union dropped a member ([`Checker::note_union_at`]).
    dropped: PlacedNodes,
    /// The operands a dropped member was reported at.
    reported: PlacedNodes,
    /// By value: its type told apart, none where that is the pin's. (Asked
    /// where the files are checked: a value within several sites' is built
    /// once.)
    types: FxHashMap<(Node, Telling), Option<TypeId>>,
    /// By value that a pattern takes apart or a loop goes over, where a union within it
    /// dropped a member: its type told apart, as in `types`; `Undecided` until the files are
    /// checked. (Each target asks.)
    taken: FxHashMap<Node, Result<Option<TypeId>, Undecided>>,
}

impl Checker<'_> {
    /// Notes that the union `union` made at `node` dropped a member, where one
    /// that it keeps is a literal's or holds one, which a site may hold alone:
    /// another tells no more of a dropped value than its own type.
    pub(super) fn note_union_at(&mut self, node: Node, union: TypeId) {
        self.note_object_union(node, union);
        let literal = self.union_members(union).into_iter().any(|member| {
            self.ty(member)
                .object_flags
                .intersects(ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL)
        });
        if literal {
            self.strict_check.apart.dropped.insert(self.ast, node);
        }
    }

    /// Notes that a dropped member was reported at `operand`: the site whose
    /// value the operand is part of has its error.
    pub(super) fn note_dropped_report(&mut self, operand: Node) {
        self.strict_check.apart.reported.insert(self.ast, operand);
    }

    /// Whether a dropped member was reported at an operand that `value` is of.
    pub(super) fn is_reported_within(&mut self, value: Node) -> bool {
        let reported = self.strict_check.apart.reported.within(self.ast, value);
        self.is_any_on_its_spine(&reported, value)
    }

    /// The type of the running site's value, of the pin's type `source`, that
    /// tells apart the operands of its unions, where one of them dropped a
    /// member and none was reported. Told where the files are checked.
    pub(super) fn site_type_apart(&mut self, source: TypeId) -> Result<Option<TypeId>, Undecided> {
        let ast = self.ast;
        let check = &self.strict_check;
        let &[value] = check.site_values.as_slice() else {
            return Ok(None);
        };
        if check.unhooked || !is_value(ast, value) {
            return Ok(None);
        }
        let top = self.spine_top(value);
        if !self.strict_check.aliased && self.spine_facts(value, top).reads_a_literal {
            return self.site_as_made(value, source);
        }
        let dropped = self.strict_check.apart.dropped.within(ast, value);
        if !self.is_any_on_its_spine(&dropped, value) {
            return Ok(None);
        }
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        if self.is_reported_within(value) {
            return Ok(None);
        }
        let own = self.type_of_value(value);
        if !self.is_the_sites_type(own, source) {
            return Ok(None);
        }
        Ok(self.type_apart(value, LEVELS, Telling::Shapes))
    }

    /// The type of `value`, which a pattern takes apart or a loop goes over, that tells
    /// the operands of its unions apart ([`Checker::site_type_apart`]); none where that is the
    /// pin's. Told where the files are checked.
    pub(super) fn type_of_operands_apart(
        &mut self,
        value: Node,
    ) -> Result<Option<TypeId>, Undecided> {
        let ast = self.ast;
        let is_deciding = self.strict_check.deciding;
        let known = self.strict_check.apart.taken.get(&value).copied();
        if let Some(known) = known.filter(|known| known.is_ok() || !is_deciding) {
            return known;
        }
        let dropped = self.strict_check.apart.dropped.within(ast, value);
        if !self.is_any_on_its_spine(&dropped, value) {
            return Ok(None);
        }
        if !is_deciding {
            self.strict_check.apart.taken.insert(value, Err(Undecided));
            return Err(Undecided);
        }
        if self.is_reported_within(value) {
            return Ok(None);
        }
        self.type_of_value(value);
        let apart = Ok(self.type_apart(value, LEVELS, Telling::Shapes));
        self.strict_check.apart.taken.insert(value, apart);
        apart
    }

    /// The type of the site's `value`, of the pin's type `source`, that reads
    /// a part of a literal written there (`[{ v: "a" }, kept][1]`,
    /// `({ o: { v: "a" }, [k]: kept }).o`): the pin's is the one the literal
    /// keeps for the part, a literal's though the value may be another.
    fn site_as_made(&mut self, value: Node, source: TypeId) -> Result<Option<TypeId>, Undecided> {
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        let own = self.type_of_value(value);
        Ok(self
            .is_the_sites_type(own, source)
            .then(|| self.value_as_made(value, own)))
    }

    /// Whether one of `nodes`, each within `value`, is part of the value it
    /// is: not of a function written there.
    fn is_any_on_its_spine(&mut self, nodes: &[Node], value: Node) -> bool {
        if nodes.is_empty() {
            return false;
        }
        let top = self.spine_top(value);
        nodes.iter().any(|&node| self.spine_top(node) == top)
    }

    /// The type of the value `value` that tells its operands apart; none where
    /// that is the pin's.
    pub(super) fn type_apart(
        &mut self,
        value: Node,
        depth: usize,
        telling: Telling,
    ) -> Option<TypeId> {
        let value = past_transparent(self.ast, value);
        let Some(depth) = depth.checked_sub(1) else {
            return self.untold_type(value, telling);
        };
        let asked = (value, telling);
        if let Some(&known) = self.strict_check.apart.types.get(&asked) {
            return known;
        }
        let around = self.start_telling();
        let apart = self.find_type_apart(value, depth, telling);
        if self.is_told_whole(around) {
            self.strict_check.apart.types.insert(asked, apart);
        }
        apart
    }

    /// See [`Checker::type_apart`].
    fn find_type_apart(&mut self, value: Node, depth: usize, telling: Telling) -> Option<TypeId> {
        let ast = self.ast;
        if let Telling::Objects(places) = telling
            && let Some(told) = self.object_told(value, depth, places)
        {
            return told;
        }
        match value.kind(ast) {
            SyntaxKind::NonNullExpression => {
                let apart = self.type_apart(value.expression(ast), depth, telling)?;
                Some(self.get_non_nullable_type(apart))
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if is_const_assertion(ast, value) =>
            {
                self.type_apart(value.expression(ast), depth, telling)
            }
            SyntaxKind::ConditionalExpression => {
                let ways = [value.when_true(ast), value.when_false(ast)];
                self.union_apart(value, &ways.map(|way| (way, telling)), depth)
            }
            SyntaxKind::BinaryExpression => {
                let (left, right) = (value.left(ast), value.right(ast));
                // (A logical assignment gives what its operator does.)
                let (operator, held) = match (telling, value.operator_token(ast).kind(ast)) {
                    (Telling::Objects(places), operator) if self.is_aliasing_assignment(value) => {
                        let operator = match operator {
                            SyntaxKind::QuestionQuestionEqualsToken => {
                                SyntaxKind::QuestionQuestionToken
                            }
                            SyntaxKind::BarBarEqualsToken => SyntaxKind::BarBarToken,
                            SyntaxKind::AmpersandAmpersandEqualsToken => {
                                SyntaxKind::AmpersandAmpersandToken
                            }
                            _ => SyntaxKind::CommaToken,
                        };
                        (operator, self.told_as_assigned(value, places))
                    }
                    (_, operator) => (operator, telling),
                };
                match operator {
                    SyntaxKind::CommaToken => self.type_apart(right, depth, held),
                    SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::AmpersandAmpersandToken => {
                        let ways = [(left, telling), (right, held)];
                        let dropped = self.strict_check.apart.dropped.contains(value);
                        let parts = self.parts_apart(dropped, &ways, depth)?;
                        let [left, right] = parts.try_into().ok()?;
                        let left = match operator {
                            SyntaxKind::QuestionQuestionToken => self.get_non_nullable_type(left),
                            SyntaxKind::BarBarToken => self.remove_definitely_falsy_types(left),
                            _ => self.extract_definitely_falsy_types(left),
                        };
                        Some(self.told_apart(&[left, right], telling))
                    }
                    _ => None,
                }
            }
            SyntaxKind::ArrayLiteralExpression => self.array_apart(value, depth, telling),
            SyntaxKind::ObjectLiteralExpression => self.object_apart(value, depth, telling),
            _ => None,
        }
    }

    /// The type of each of `parts`, the operands of a value, each with how it is
    /// told: none where each is the pin's and the union of them `dropped` none, but
    /// for what is told of objects.
    fn parts_apart(
        &mut self,
        dropped: bool,
        parts: &[(Node, Telling)],
        depth: usize,
    ) -> Option<Vec<TypeId>> {
        let mut changed = dropped;
        let mut types = Vec::with_capacity(parts.len());
        for &(part, telling) in parts {
            changed |= telling != Telling::Shapes;
            // (Before its own parts: a check of it again keeps theirs too.)
            let own = self.type_of_value(part);
            let apart = self.type_apart(part, depth, telling);
            changed |= apart.is_some();
            types.push(apart.unwrap_or(own));
        }
        changed.then_some(types)
    }

    fn union_apart(
        &mut self,
        value: Node,
        parts: &[(Node, Telling)],
        depth: usize,
    ) -> Option<TypeId> {
        let telling = parts.first().map(|&(_, telling)| telling)?;
        let dropped = self.strict_check.apart.dropped.contains(value);
        let types = self.parts_apart(dropped, parts, depth)?;
        Some(self.told_apart(&types, telling))
    }

    /// The union of `types`, each kept: a literal's as its regular type, which
    /// is related with no check of its extra members (the pin's was). An object
    /// literal's of no member tells nothing beside an `object`, or a value that may be none
    /// (a later union of two types of no member would keep either).
    pub(super) fn told_apart(&mut self, types: &[TypeId], telling: Telling) -> TypeId {
        let mut types: Vec<TypeId> = types
            .iter()
            .flat_map(|&ty| self.union_members(ty))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|ty| self.get_regular_type_of_object_literal(ty))
            .collect();
        let says_more = |ty: &TypeId| {
            self.ty(*ty).flags.intersects(TypeFlags::NON_PRIMITIVE) || self.may_be_no_object(*ty)
        };
        if telling != Telling::Shapes && types.iter().any(says_more) {
            types.retain(|&ty| !self.is_of_an_empty_literal(ty));
        }
        self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL)
    }

    /// [`Checker::type_apart`] of the array literal `literal`.
    fn array_apart(&mut self, literal: Node, depth: usize, telling: Telling) -> Option<TypeId> {
        let elements: Vec<Node> = literal.elements(self.ast).iter().collect();
        let ty = self.type_of_value(literal);
        let dropped = self.strict_check.apart.dropped.contains(literal);
        self.elements_apart((ty, dropped), &elements, depth, telling)
    }

    /// [`Checker::type_apart`] of an array of `elements`, of the pin's type `ty`:
    /// a literal's, whose union `dropped` a member or not, or one that a call packs
    /// its arguments into.
    pub(super) fn elements_apart(
        &mut self,
        (ty, dropped): (TypeId, bool),
        elements: &[Node],
        depth: usize,
        telling: Telling,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let mut values = Vec::with_capacity(elements.len());
        let mut spread = false;
        for (position, &element) in elements.iter().enumerate() {
            if is_spread_element(ast, element) {
                spread = true;
                values.push((element.expression(ast), telling.of_a_copy()));
            } else if element.kind(ast) != SyntaxKind::OmittedExpression {
                let position = (!spread).then_some(position);
                values.push((element, self.told_as_element(telling, position)));
            }
        }
        let parts = self.parts_apart(dropped, &values, depth)?;
        // (A literal's type is the error type once the program is out of work.)
        let is_tuple = self.is_tuple_type(ty);
        if !is_tuple && !self.is_array_type(ty) {
            return None;
        }
        let stated = self.get_type_arguments(ty).to_vec();
        let types = if is_tuple {
            // (Each element at its position, but beside a spread.)
            if values.len() != elements.len() {
                return None;
            }
            let types = if spread && telling != Telling::Shapes {
                self.elements_of_a_tuple(elements, &parts)
            } else {
                parts
            };
            if types.len() != stated.len() || spread && telling == Telling::Shapes {
                return None;
            }
            types
        } else {
            let mut types = Vec::with_capacity(parts.len());
            for (&(value, _), part) in values.iter().zip(parts) {
                if !is_spread_element(ast, value.parent(ast)) {
                    types.push(part);
                } else if telling != Telling::Shapes {
                    let given = self.elements_spread(part);
                    types.extend(given.or_else(|| stated.first().copied()));
                } else if self.is_array_type(part) || self.is_tuple_type(part) {
                    let number = self.number_type;
                    types.push(self.get_index_type_of_type(part, number));
                } else {
                    types.extend(stated.first());
                }
            }
            if values.len() != elements.len() {
                types.push(self.undefined_type);
            }
            let element = self.told_apart(&types, telling);
            match stated.first() {
                Some(&stated) if self.is_as_stated(element, stated, telling) => vec![stated],
                _ => vec![element],
            }
        };
        if types.iter().any(|ty| ty.is_nil()) {
            return None;
        }
        let target = self
            .ty(ty)
            .data
            .as_type_reference()
            .map(|reference| reference.object.target)
            .filter(|target| target.is_some())?;
        let apart = self.create_normalized_type_reference(target, &types);
        Some(self.create_array_literal_type(apart))
    }

    /// [`Checker::type_apart`] of the object literal `literal`: of the pin's
    /// type but for the members whose value's is told apart, those a spread
    /// gives, and what its computed names hold.
    fn object_apart(&mut self, literal: Node, depth: usize, telling: Telling) -> Option<TypeId> {
        let ast = self.ast;
        let ty = self.type_of_value(literal);
        let written = match telling {
            Telling::Shapes => vec![ty],
            Telling::Objects(_) => self.written_parts(ty),
        };
        if !written.iter().any(|&ty| self.is_of_literal(ty, literal)) {
            return None;
        }
        let properties: Vec<Node> = literal.properties(ast).iter().collect();
        let mut values = Vec::with_capacity(properties.len());
        for &property in &properties {
            match property.kind(ast) {
                SyntaxKind::PropertyAssignment => {
                    let held = self.told_as_property(telling, property);
                    values.push((property.initializer(ast), held));
                }
                SyntaxKind::ShorthandPropertyAssignment if telling != Telling::Shapes => {
                    let held = self.told_as_property(telling, property);
                    values.push((property.name(ast), held));
                }
                SyntaxKind::SpreadAssignment => {
                    values.push((property.expression(ast), telling.of_a_copy()));
                }
                _ => {}
            }
        }
        let dropped = self.strict_check.apart.dropped.contains(literal);
        let parts = self.parts_apart(dropped, &values, depth)?;
        let apart: FxHashMap<Node, TypeId> = values
            .into_iter()
            .map(|(value, _)| value)
            .zip(parts)
            .collect();
        let mut made = FxHashMap::default();
        for ty in written {
            if self.is_of_literal(ty, literal) {
                let given = (properties.as_slice(), &apart);
                made.insert(ty, self.members_apart(literal, ty, given, telling));
            }
        }
        Some(self.with_parts(ty, &made))
    }

    /// Whether the type `part`, told of a part of a value, is what the pin's `stated`
    /// says: that, or, where objects alone are asked of, a literal's type that it is
    /// widened to (`1` of a `number`), which an error need not name.
    fn is_as_stated(&mut self, part: TypeId, stated: TypeId, telling: Telling) -> bool {
        part == stated
            || telling != Telling::Shapes
                && self.ty(stated).flags.intersects(TypeFlags::PRIMITIVE)
                && self.get_widened_literal_type(part) == stated
    }

    /// Whether `ty` is an object type of the object literal `literal`.
    fn is_of_literal(&self, ty: TypeId, literal: Node) -> bool {
        self.object_literal_of(ty) == Some(literal)
            && self.ty(ty).flags.intersects(TypeFlags::OBJECT)
    }

    /// The type `ty` of the object literal `literal`, of `properties`, each of
    /// whose members is of the type that `apart` tells its value.
    fn members_apart(
        &mut self,
        literal: Node,
        ty: TypeId,
        (properties, apart): (&[Node], &FxHashMap<Node, TypeId>),
        telling: Telling,
    ) -> TypeId {
        let ast = self.ast;
        self.resolve_structured_type_members(ty);
        let members = self.symbols.new_table();
        let written = self.given_members_before_spreads(properties);
        for property in self.get_properties_of_object_type(ty) {
            let stated = self.get_type_of_symbol(property);
            let declaration = self.sym(property).value_declaration;
            let part = if declaration.is_some()
                && declaration.parent(ast) == literal
                && !written.contains_key(&self.sym(property).name)
            {
                // (A method is no operand told apart, and of a shorthand's value only
                // the objects are told.)
                match declaration.kind(ast) {
                    SyntaxKind::PropertyAssignment => {
                        apart.get(&declaration.initializer(ast)).copied()
                    }
                    SyntaxKind::ShorthandPropertyAssignment => {
                        apart.get(&declaration.name(ast)).copied()
                    }
                    _ => None,
                }
            } else {
                self.spread_member_apart((properties, &written), property, apart, telling)
            };
            let member = match part {
                Some(part) if !self.is_as_stated(part, stated, telling) => {
                    self.create_symbol_with_type(property, part)
                }
                _ => property,
            };
            let name = self.sym(property).name.clone();
            self.symbols.set(members, &name, member);
        }
        let infos = self.ty(ty).as_structured_type().index_infos_list().to_vec();
        let mut index_infos = Vec::with_capacity(infos.len());
        for info in infos {
            let info = self.index_info(info);
            let (key, stated, readonly) = (info.key_type, info.value_type, info.is_readonly);
            let mut types = vec![stated];
            for &property in properties {
                if property.kind(ast) == SyntaxKind::PropertyAssignment
                    && self.is_of_key(property.symbol(ast), key)
                {
                    types.extend(apart.get(&property.initializer(ast)));
                }
            }
            let held = self.told_apart(&types, telling);
            index_infos.push(self.new_index_info(key, held, readonly, Node::NIL, &[]));
        }
        let (symbol, flags) = (self.ty(ty).symbol, self.ty(ty).object_flags);
        let made = self.new_anonymous_type(symbol, members, &[], &[], &index_infos);
        self.ty_mut(made).object_flags |= flags.without(ObjectFlags::FRESH_LITERAL);
        made
    }

    /// The type that the spreads of an object literal's `properties` give its
    /// member `member`, each of its type in `apart`: the last one that surely
    /// has it, or the value `written` there before them, and those after that
    /// may.
    fn spread_member_apart(
        &mut self,
        (properties, written): (&[Node], &FxHashMap<Name, Node>),
        member: SymbolId,
        apart: &FxHashMap<Node, TypeId>,
        telling: Telling,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let name = self.sym(member).name.clone();
        let own = written.get(&name).copied();
        let mut types = Vec::new();
        for &property in properties.iter().rev() {
            if property.kind(ast) != SyntaxKind::SpreadAssignment {
                if own == Some(property) {
                    if property.kind(ast) == SyntaxKind::ShorthandPropertyAssignment {
                        let name = property.name(ast);
                        types.push(match apart.get(&name) {
                            Some(&told) => told,
                            None => self.type_of_value(name),
                        });
                    } else {
                        types.extend(apart.get(&property.initializer(ast)));
                    }
                    return Some(self.told_apart(&types, telling));
                }
                continue;
            }
            let &spread = apart.get(&property.expression(ast))?;
            let mut always = true;
            for part in self.union_members(spread) {
                let given = self.get_property_of_type(part, &name);
                let optional =
                    given.is_some() && self.sym(given).flags.intersects(SymbolFlags::OPTIONAL);
                always &= given.is_some() && !optional;
                if given.is_some() {
                    let ty = self.get_type_of_symbol(given);
                    // (Where it is missing, the value before the spread stays.)
                    types.push(if optional {
                        self.remove_missing_or_undefined_type(ty)
                    } else {
                        ty
                    });
                }
            }
            if always {
                return Some(self.told_apart(&types, telling));
            }
        }
        None
    }

    /// Whether the index signature of the keys `key` that an object literal's
    /// computed names make holds its member `member`
    /// ([`Checker::get_object_literal_index_info`]).
    fn is_of_key(&mut self, member: SymbolId, key: TypeId) -> bool {
        key == self.string_type && !self.is_symbol_with_symbol_name(member)
            || key == self.number_type && self.is_symbol_with_numeric_name(member)
            || key == self.es_symbol_type && self.is_symbol_with_symbol_name(member)
    }

    /// The members of an object literal, of its `properties`, that it writes a
    /// value for by a name, with a spread after each that may have the member
    /// too.
    fn given_members_before_spreads(&mut self, properties: &[Node]) -> FxHashMap<Name, Node> {
        let ast = self.ast;
        let mut given = FxHashMap::default();
        let last = properties
            .iter()
            .rposition(|property| property.kind(ast) == SyntaxKind::SpreadAssignment);
        for &property in properties.iter().take(last.unwrap_or(0)) {
            if matches!(
                property.kind(ast),
                SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment
            ) && let Some(name) = self.name_it_writes(property)
            {
                given.insert(name, property);
            }
        }
        given
    }

    /// The type of the key of `property`'s computed name; none where its name is
    /// no such one (a `bigint` literal, TypeScript's error).
    pub(super) fn computed_key(&mut self, property: Node) -> Option<TypeId> {
        let name = property.name(self.ast);
        (name.is_some() && name.kind(self.ast) == SyntaxKind::ComputedPropertyName)
            .then(|| self.check_computed_property_name(name))
    }

    /// The name of the member that `property` of an object literal writes, by a
    /// computed name whose key is one too (`[KEY]`, an enum's member); none of a
    /// spread and of a key that is any of several.
    pub(super) fn name_it_writes(&mut self, property: Node) -> Option<Name> {
        let ast = self.ast;
        if property.kind(ast) == SyntaxKind::SpreadAssignment {
            return None;
        }
        if let Some(name) = member_name(ast, property) {
            return Some(name);
        }
        let key = self.computed_key(property)?;
        self.is_type_usable_as_property_name(key)
            .then(|| self.get_property_name_from_type_as_name(key))
    }
}
