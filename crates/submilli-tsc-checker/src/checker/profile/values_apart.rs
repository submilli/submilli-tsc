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

use super::relations::Undecided;
use super::written_values::{is_value, member_name, past_transparent};
use crate::prelude::*;

/// Most levels of a value whose operands are told apart: those of the syntax
/// a program may have (row `front-end-limits`).
const LEVELS: usize = 256;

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
    fn insert(&mut self, ast: &Ast, node: Node) {
        if self.nodes.insert(node) {
            let (file, pos) = (get_source_file_of_node(ast, node), node.pos(ast));
            let bucket = self.by_place.entry((file, pos / BUCKET)).or_default();
            bucket.push((pos, node));
        }
    }

    fn contains(&self, node: Node) -> bool {
        self.nodes.contains(&node)
    }

    /// The nodes that start within `node`.
    fn within(&self, ast: &Ast, node: Node) -> Vec<Node> {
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
    types: FxHashMap<Node, Option<TypeId>>,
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
        Ok(self.type_apart(value, LEVELS))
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
        let apart = Ok(self.type_apart(value, LEVELS));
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
    fn type_apart(&mut self, value: Node, depth: usize) -> Option<TypeId> {
        let depth = depth.checked_sub(1)?;
        let value = past_transparent(self.ast, value);
        if let Some(&known) = self.strict_check.apart.types.get(&value) {
            return known;
        }
        let apart = self.find_type_apart(value, depth);
        self.strict_check.apart.types.insert(value, apart);
        apart
    }

    /// See [`Checker::type_apart`].
    fn find_type_apart(&mut self, value: Node, depth: usize) -> Option<TypeId> {
        let ast = self.ast;
        match value.kind(ast) {
            SyntaxKind::NonNullExpression => {
                let apart = self.type_apart(value.expression(ast), depth)?;
                Some(self.get_non_nullable_type(apart))
            }
            SyntaxKind::ConditionalExpression => {
                let ways = [value.when_true(ast), value.when_false(ast)];
                self.union_apart(value, &ways, depth)
            }
            SyntaxKind::BinaryExpression => {
                let (left, right) = (value.left(ast), value.right(ast));
                let operator = value.operator_token(ast).kind(ast);
                match operator {
                    SyntaxKind::CommaToken => self.type_apart(right, depth),
                    SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::AmpersandAmpersandToken => {
                        let ways = [left, right];
                        let [left, right] =
                            self.parts_apart(value, &ways, depth)?.try_into().ok()?;
                        let left = match operator {
                            SyntaxKind::QuestionQuestionToken => self.get_non_nullable_type(left),
                            SyntaxKind::BarBarToken => self.remove_definitely_falsy_types(left),
                            _ => self.extract_definitely_falsy_types(left),
                        };
                        Some(self.told_apart(&[left, right]))
                    }
                    _ => None,
                }
            }
            SyntaxKind::ArrayLiteralExpression => self.array_apart(value, depth),
            SyntaxKind::ObjectLiteralExpression => self.object_apart(value, depth),
            _ => None,
        }
    }

    /// The type of each of `parts`, the operands of `value`: none where each
    /// is the pin's and the union of them dropped none.
    fn parts_apart(&mut self, value: Node, parts: &[Node], depth: usize) -> Option<Vec<TypeId>> {
        let mut changed = self.strict_check.apart.dropped.contains(value);
        let mut types = Vec::with_capacity(parts.len());
        for &part in parts {
            // (Before its own parts: a check of it again keeps theirs too.)
            let own = self.type_of_value(part);
            let apart = self.type_apart(part, depth);
            changed |= apart.is_some();
            types.push(apart.unwrap_or(own));
        }
        changed.then_some(types)
    }

    fn union_apart(&mut self, value: Node, parts: &[Node], depth: usize) -> Option<TypeId> {
        let types = self.parts_apart(value, parts, depth)?;
        Some(self.told_apart(&types))
    }

    /// The union of `types`, each kept: a literal's as its regular type, which
    /// is related with no check of its extra members (the pin's was).
    fn told_apart(&mut self, types: &[TypeId]) -> TypeId {
        let types: Vec<TypeId> = types
            .iter()
            .flat_map(|&ty| self.union_members(ty))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|ty| self.get_regular_type_of_object_literal(ty))
            .collect();
        self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL)
    }

    /// [`Checker::type_apart`] of the array literal `literal`.
    fn array_apart(&mut self, literal: Node, depth: usize) -> Option<TypeId> {
        let ast = self.ast;
        let elements: Vec<Node> = literal.elements(ast).iter().collect();
        let values: Vec<Node> = elements
            .iter()
            .map(|&element| {
                if is_spread_element(ast, element) {
                    element.expression(ast)
                } else {
                    element
                }
            })
            .filter(|value| value.kind(ast) != SyntaxKind::OmittedExpression)
            .collect();
        let parts = self.parts_apart(literal, &values, depth)?;
        let ty = self.type_of_value(literal);
        let stated = self.get_type_arguments(ty).to_vec();
        let types = if self.is_tuple_type(ty) {
            // (Each element at its position, but beside a spread.)
            if parts.len() != stated.len() || values != elements {
                return None;
            }
            parts
        } else if self.is_array_type(ty) {
            let mut types = Vec::with_capacity(parts.len());
            for (value, part) in values.iter().zip(parts) {
                if !is_spread_element(ast, value.parent(ast)) {
                    types.push(part);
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
            vec![self.told_apart(&types)]
        } else {
            return None;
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
    fn object_apart(&mut self, literal: Node, depth: usize) -> Option<TypeId> {
        let ast = self.ast;
        let ty = self.type_of_value(literal);
        if self.object_literal_of(ty) != Some(literal)
            || !self.ty(ty).flags.intersects(TypeFlags::OBJECT)
        {
            return None;
        }
        let properties: Vec<Node> = literal.properties(ast).iter().collect();
        let values: Vec<Node> = properties
            .iter()
            .filter_map(|&property| match property.kind(ast) {
                SyntaxKind::PropertyAssignment => Some(property.initializer(ast)),
                SyntaxKind::SpreadAssignment => Some(property.expression(ast)),
                _ => None,
            })
            .collect();
        let parts = self.parts_apart(literal, &values, depth)?;
        let apart: FxHashMap<Node, TypeId> = values.into_iter().zip(parts).collect();
        self.resolve_structured_type_members(ty);
        let members = self.symbols.new_table();
        let written = self.given_members_before_spreads(&properties);
        for property in self.get_properties_of_object_type(ty) {
            let stated = self.get_type_of_symbol(property);
            let declaration = self.sym(property).value_declaration;
            let part = if declaration.is_some()
                && declaration.parent(ast) == literal
                && !written.contains_key(&self.sym(property).name)
            {
                // (A shorthand's value and a method are no operands told apart.)
                (declaration.kind(ast) == SyntaxKind::PropertyAssignment)
                    .then(|| apart.get(&declaration.initializer(ast)).copied())
                    .flatten()
            } else {
                self.spread_member_apart((&properties, &written), property, &apart)
            };
            let member = match part {
                Some(part) if part != stated => self.create_symbol_with_type(property, part),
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
            for &property in &properties {
                if property.kind(ast) == SyntaxKind::PropertyAssignment
                    && self.is_of_key(property.symbol(ast), key)
                {
                    types.extend(apart.get(&property.initializer(ast)));
                }
            }
            let held = self.told_apart(&types);
            index_infos.push(self.new_index_info(key, held, readonly, Node::NIL, &[]));
        }
        let (symbol, flags) = (self.ty(ty).symbol, self.ty(ty).object_flags);
        let made = self.new_anonymous_type(symbol, members, &[], &[], &index_infos);
        self.ty_mut(made).object_flags |= flags.without(ObjectFlags::FRESH_LITERAL);
        Some(made)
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
    ) -> Option<TypeId> {
        let ast = self.ast;
        let name = self.sym(member).name.clone();
        let own = written.get(&name).copied();
        let mut types = Vec::new();
        for &property in properties.iter().rev() {
            if property.kind(ast) != SyntaxKind::SpreadAssignment {
                if own == Some(property) {
                    if property.kind(ast) == SyntaxKind::ShorthandPropertyAssignment {
                        types.push(self.type_of_value(property.name(ast)));
                    } else {
                        types.extend(apart.get(&property.initializer(ast)));
                    }
                    return Some(self.told_apart(&types));
                }
                continue;
            }
            let &spread = apart.get(&property.expression(ast))?;
            let mut always = true;
            for part in self.union_members(spread) {
                let given = self.get_property_of_type(part, &name);
                always &=
                    given.is_some() && !self.sym(given).flags.intersects(SymbolFlags::OPTIONAL);
                if given.is_some() {
                    types.push(self.get_type_of_symbol(given));
                }
            }
            if always {
                return Some(self.told_apart(&types));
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
