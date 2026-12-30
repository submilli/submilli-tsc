//! What a key writes onto the value of an `Object.assign` with a source of an
//! index signature (rows `object-assign-instance-source`, O-217, and
//! `object-assign-record-source`, O-596; D-1526, D-1586): what TypeScript has it
//! write, though the value holds, and a key reads, the other arguments' members
//! too ([`super::read_by_keys`]).
//!
//! The type of a target is TypeScript's (`written_by_key`), through a mapped
//! type of the value too, and so is a parameter whose type reads the value by
//! keys, `T[K]` and what holds it (`hook_written_parameter`). A variable that is
//! initialized with a read has TypeScript's type where it is assigned
//! (`variable_of_a_read`).
//!
//! What a key read gives may be written back, though its type here is more than
//! what is written (`is_read_back`): TypeScript has less for it. That is only
//! where the source may come of such a read, which the text tells
//! ([`super::held_reads`]); of any other source the error is TypeScript's. The
//! typed facts have a target at what the value holds there (`type_held_at`).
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

use super::held_reads::{NODES_OF_A_SOURCE, skip_outer_expressions};
use crate::prelude::*;

/// Most nodes read of a value that a key writes, for a read that a test
/// narrowed ([`Checker::holds_what_a_test_left`]).
const PARTS_OF_A_SOURCE: usize = 4096;

/// Most mapped types, each of the next one's members, whose written types are
/// told ([`Checker::written_by_key`]).
const MAPPED_IN_ANOTHER: usize = 8;

impl Checker<'_> {
    /// The type of what a key of the type `key` writes onto a value of the type
    /// `object`, whose index signature gives `value`: TypeScript's, where the
    /// signature is wider ([`Self::written_beside`]). Of several signatures
    /// it is what each takes, as TypeScript has it, and of a mapped type's what
    /// the types that it reads take.
    pub(super) fn written_by_key(&mut self, object: TypeId, key: TypeId, value: TypeId) -> TypeId {
        self.written_by_key_within(object, (key, value), MAPPED_IN_ANOTHER)
    }

    /// [`Self::written_by_key`], through at most `depth` mapped types.
    fn written_by_key_within(
        &mut self,
        object: TypeId,
        (key, value): (TypeId, TypeId),
        depth: usize,
    ) -> TypeId {
        let mut is_wider = false;
        let mut values = Vec::new();
        for member in self.members_of(object) {
            let mut wider = Vec::new();
            let mut parts = self.parts_of(member);
            parts.retain(|&part| {
                let written = self.written_beside(part);
                wider.extend(written);
                written.is_none()
            });
            is_wider |= !wider.is_empty();
            let mut written = Vec::with_capacity(parts.len());
            for part in parts {
                let mut info = self.get_applicable_index_info(part, key);
                if info.is_nil() {
                    info = self.get_index_info_of_type(part, self.string_type);
                }
                if info.is_some() {
                    let (key, read) = {
                        let info = self.index_info(info);
                        (info.key_type, info.value_type)
                    };
                    // (Two signatures may each be wider, and read the same.)
                    let known = written.len();
                    written.extend(
                        wider
                            .iter()
                            .filter(|value| value.key == key && value.read == read)
                            .map(|value| value.written),
                    );
                    if written.len() == known {
                        let through = self.written_through(part, (key, read), depth);
                        is_wider |= through.is_some();
                        written.push(through.unwrap_or(read));
                    }
                }
            }
            values.push(self.get_intersection_type(&written));
        }
        if is_wider {
            self.get_union_type(&values)
        } else {
            value
        }
    }

    /// What a key of the type `key` writes through the mapped type `part`, whose
    /// signature reads `read`, where a `T[K]` of its template reads a wider
    /// signature (`{ [K in keyof T]: T[K] }`).
    fn written_through(
        &mut self,
        part: TypeId,
        (key, read): (TypeId, TypeId),
        depth: usize,
    ) -> Option<TypeId> {
        let depth = depth.checked_sub(1)?;
        if !self.ty(part).object_flags.intersects(ObjectFlags::MAPPED) {
            return None;
        }
        let parameter = self.get_type_parameter_from_mapped_type(part);
        let template = self.get_template_type_from_mapped_type(part);
        let mapper = self.new_simple_type_mapper(parameter, key);
        let mut is_wider = false;
        let mut types = Vec::new();
        for member in self.members_of(template) {
            let value = self.instantiate_type(member, mapper);
            let mut written = value;
            if self.ty(member).flags.intersects(TypeFlags::INDEXED_ACCESS) {
                let (object, index) = {
                    let access = self.ty(member).as_indexed_access_type();
                    (access.object_type, access.index_type)
                };
                if index == parameter {
                    written = self.written_by_key_within(object, (key, value), depth);
                }
            }
            is_wider |= written != value;
            types.push(written);
        }
        if self.maybe_type_of_kind(read, TypeFlags::UNDEFINED) {
            types.push(self.undefined_type);
        }
        is_wider.then(|| self.get_union_type(&types))
    }

    /// The type `t` of a value, of the same members, where each of its index
    /// signatures is what a key writes there ([`Self::written_by_key`]): `t`
    /// itself where that is what it reads.
    fn type_as_written(&mut self, t: TypeId) -> TypeId {
        if let Some(&known) = self.typed_facts.object_assign.as_written.get(&t) {
            return known;
        }
        let written = self.map_type(t, &mut |c: &mut Checker, member: TypeId| {
            c.member_as_written(member)
        });
        let known = &mut self.typed_facts.object_assign.as_written;
        known.insert(t, written);
        written
    }

    /// [`Self::type_as_written`], of a type that is no union.
    fn member_as_written(&mut self, member: TypeId) -> TypeId {
        let flags = TypeFlags::OBJECT | TypeFlags::INTERSECTION;
        if !self.ty(member).flags.intersects(flags) || self.is_generic_object_type(member) {
            return member;
        }
        let mut is_wider = false;
        let mut infos = Vec::new();
        for info in self.get_index_infos_of_type(member).to_vec() {
            let (key, value, is_readonly) = {
                let info = self.index_info(info);
                (info.key_type, info.value_type, info.is_readonly)
            };
            let written = self.written_by_key(member, key, value);
            is_wider |= written != value;
            infos.push(self.new_index_info(key, written, is_readonly, Node::NIL, &[]));
        }
        if !is_wider {
            return member;
        }
        let table = self.symbols.new_table();
        for property in self.get_properties_of_type(member) {
            let name = self.sym(property).name;
            self.symbols.set(table, &name, property);
        }
        self.new_anonymous_type(SymbolId::NIL, table, &[], &[], &infos)
    }

    /// The type that the assignment target `target`, of the type `ty`, takes of
    /// the expression `source` (none: a part of a pattern's value, or a loop's)
    /// of the type `given`: that of its signature, and not what TypeScript
    /// writes there, where the value is one that a key read of such a value may
    /// give ([`Self::is_read_back`]). The same of a variable whose type is that
    /// of the read it is initialized with (`let t = r[i]`).
    pub(crate) fn hook_written_back(
        &mut self,
        target: Node,
        ty: TypeId,
        (source, given): (Node, TypeId),
    ) -> TypeId {
        let known = &self.typed_facts.object_assign;
        if known.written.is_empty() && known.read.is_empty() {
            return ty;
        }
        let target = skip_parentheses(self.ast, target);
        let (read, written) = match known.written.get(&target).copied() {
            Some(held) if !held.takes_reads => return ty,
            Some(held) => (held.ty, ty),
            None => match self.variable_of_a_read(target) {
                Some(written) => (ty, written),
                None => return ty,
            },
        };
        let is_read_back = if source.is_some() {
            self.is_read_back((source, given), read, written)
        } else {
            self.is_part_read_back((target, given), read, written)
        };
        if is_read_back { read } else { written }
    }

    /// What TypeScript has as the type of the variable that the identifier
    /// `target` names, where that is less than its type here: it has none
    /// written, and is initialized with a read by a key.
    fn variable_of_a_read(&mut self, target: Node) -> Option<TypeId> {
        let ast = self.ast;
        if target.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let (initializer, _) = self
            .initializer_of_inferred(target)
            .filter(|&(_, own)| own)?;
        let initializer = skip_parentheses(ast, initializer);
        let read = self.typed_facts.object_assign.read.get(&initializer)?;
        (read.ty != read.written).then_some(read.written)
    }

    /// Whether the expression `node` reads by a key what TypeScript has of a
    /// type that is less.
    pub(super) fn is_wider_read(&self, node: Node) -> bool {
        let read = self.typed_facts.object_assign.read.get(&node);
        read.is_some_and(|read| read.ty != read.written)
    }

    /// [`Self::is_read_back`], of what a pattern or a loop gives the target
    /// `target`.
    fn is_part_read_back(
        &mut self,
        (target, given): (Node, TypeId),
        read: TypeId,
        written: TypeId,
    ) -> bool {
        let Some(source) = self.value_given_to(target) else {
            return self.is_type_assignable_to(given, read);
        };
        if let (&[value], true) = (source.values.as_slice(), source.is_alone) {
            return self.is_read_back((value, given), read, written);
        }
        !self.is_type_assignable_to(given, written)
            && self.is_type_assignable_to(given, read)
            && self.may_hold_a_read(&source.values)
    }

    /// The type of what the value holds that the element access `target` writes
    /// by a key, where its signature is wider than what TypeScript writes: the
    /// typed facts have the target of it.
    pub fn type_held_at(&self, target: Node) -> Option<TypeId> {
        let held = self.typed_facts.object_assign.written.get(&target);
        held.map(|held| held.ty)
    }

    /// What the `+=` onto the element access `target` may write a text to, of
    /// some texts alone, where its signature takes any
    /// ([`Self::member_beside_a_text`]).
    pub fn type_beside_a_text_at(&self, target: Node) -> Option<TypeId> {
        let held = self.typed_facts.object_assign.written.get(&target)?;
        held.beside_text
    }

    /// The type of the value of the compound assignment `operator` onto
    /// `target`, `result` by TypeScript, where the target holds more than
    /// TypeScript has it hold (I-2578, D-1628): `+=` of a number joins a text
    /// that is held, and an object's, and a logical one gives what is held or
    /// the right operand, of the type `right`. What is held is what a read has
    /// there: a write or a test before it may leave less.
    pub(crate) fn hook_value_of_update(
        &mut self,
        target: Node,
        operator: SyntaxKind,
        (right, result): (TypeId, TypeId),
    ) -> TypeId {
        let target = skip_outer_expressions(self.ast, target);
        let Some(held) = self.type_held_at(target) else {
            return result;
        };
        let held = self.get_flow_type_of_reference(target, held);
        let types = match operator {
            SyntaxKind::PlusEqualsToken => {
                let added = TypeFlags::NUMBER_LIKE
                    | TypeFlags::BOOLEAN_LIKE
                    | TypeFlags::NULLABLE
                    | TypeFlags::BIG_INT_LIKE;
                let is_joined = self
                    .members_of(held)
                    .into_iter()
                    .any(|member| !self.ty(member).flags.intersects(added));
                if !is_joined || !self.is_type_assignable_to_kind(result, TypeFlags::NUMBER_LIKE) {
                    return result;
                }
                [self.string_type, result]
            }
            SyntaxKind::AmpersandAmpersandEqualsToken => {
                [self.get_type_with_facts(held, TypeFacts::FALSY), right]
            }
            SyntaxKind::BarBarEqualsToken => {
                [self.get_type_with_facts(held, TypeFacts::TRUTHY), right]
            }
            SyntaxKind::QuestionQuestionEqualsToken => [self.get_non_nullable_type(held), right],
            _ => return result,
        };
        self.get_union_type(&types)
    }

    /// Whether the value takes the expression `source`, of the type `given`,
    /// where its signature reads `read` and TypeScript writes `written`, less:
    /// it may be what a key read of such a value gives (`r[j] = r[i]`, `const t
    /// = r[i]; r[j] = t`), which TypeScript has as `written`. So it is where the
    /// text has it come of such a read ([`Self::may_hold_a_read`]), but where a
    /// part of it that is no choice of others is surely nothing that TypeScript
    /// takes: no member of its type is, and it is nothing that a test narrowed
    /// of such a type, but of a variable whose type is written, nor a variable's
    /// that is initialized with what may be one.
    ///
    /// The parts have the types that their check recorded, and none is checked
    /// again: a source may hold another such write, at each depth.
    fn is_read_back(
        &mut self,
        (source, given): (Node, TypeId),
        read: TypeId,
        written: TypeId,
    ) -> bool {
        if read == written || self.is_type_assignable_to(given, written) {
            return false;
        }
        if !self.may_hold_a_read(&[source]) {
            return false;
        }
        let ast = self.ast;
        // An explicit stack: a source nests as deep as the parser allows. Each
        // with what an operator around it leaves of its value.
        let mut seen = FxHashSet::default();
        let mut pending = vec![(source, TypeFacts::NONE)];
        let mut steps = 0_usize;
        while let Some((node, left)) = pending.pop() {
            if !seen.insert(node) {
                continue;
            }
            let known = if node == source {
                Some(given)
            } else {
                self.typed_facts.last_checked(node).map(|facts| facts.ty)
            };
            let Some(ty) = known else {
                continue;
            };
            let ty = self.type_left_of(ty, left);
            if self.is_type_assignable_to(ty, written) {
                continue;
            }
            match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression => {
                    pending.push((node.expression(ast), left));
                    continue;
                }
                SyntaxKind::NonNullExpression => {
                    let left = left | TypeFacts::NE_UNDEFINED_OR_NULL;
                    pending.push((node.expression(ast), left));
                    continue;
                }
                SyntaxKind::ConditionalExpression => {
                    pending.extend([(node.when_true(ast), left), (node.when_false(ast), left)]);
                    continue;
                }
                SyntaxKind::BinaryExpression
                    if matches!(
                        node.operator_token(ast).kind(ast),
                        SyntaxKind::QuestionQuestionToken
                            | SyntaxKind::BarBarToken
                            | SyntaxKind::AmpersandAmpersandToken
                            | SyntaxKind::EqualsToken
                            | SyntaxKind::CommaToken
                    ) =>
                {
                    let of_left = match node.operator_token(ast).kind(ast) {
                        SyntaxKind::QuestionQuestionToken => Some(TypeFacts::NE_UNDEFINED_OR_NULL),
                        SyntaxKind::BarBarToken => Some(TypeFacts::TRUTHY),
                        SyntaxKind::AmpersandAmpersandToken => Some(TypeFacts::FALSY),
                        _ => None,
                    };
                    pending.extend(of_left.map(|of_left| (node.left(ast), left | of_left)));
                    // (TypeScript has no `b` of `a ?? b` where it knows `a`,
                    // which a wider read tells less of, nor beside a `never`.)
                    let left_side = node.left(ast);
                    let is_known = match of_left {
                        None => true,
                        Some(TypeFacts::NE_UNDEFINED_OR_NULL) => {
                            self.is_known_as_written(left_side, (read, written), &mut steps)
                        }
                        Some(_) => {
                            !self.holds_what_a_test_left(left_side, (read, written), &mut steps)
                        }
                    };
                    if is_known {
                        pending.push((node.right(ast), left));
                    }
                    continue;
                }
                _ => {}
            }
            // (Its type is TypeScript's: one of the values that `source` may
            // give is an error.)
            if node != source && !self.may_hold_a_read(&[node]) {
                return false;
            }
            let initializer = match node.kind(ast) {
                SyntaxKind::Identifier => self.initializer_of_inferred(node),
                _ => None,
            };
            if self.may_be_written(ty, read, written) {
                // (What it is initialized with may be of an operator's parts.)
                if let Some((initializer, true)) = initializer
                    && self.is_never_narrowed(node, NODES_OF_A_SOURCE)
                {
                    pending.push((initializer, left));
                }
                continue;
            }
            match initializer {
                Some((initializer, true)) => pending.push((initializer, TypeFacts::NONE)),
                // (Of a pattern's part, any of its value.)
                Some((initializer, false))
                    if self.holds_what_a_test_left(initializer, (read, written), &mut steps) => {}
                _ if self.holds_what_a_test_left(node, (read, written), &mut steps) => {}
                _ => return false,
            }
        }
        true
    }

    /// Whether a value of the type `ty` may be one that TypeScript writes where
    /// it takes `written`, or a key read's of the type `read`.
    fn may_be_written(&mut self, ty: TypeId, read: TypeId, written: TypeId) -> bool {
        ty == read
            || self
                .members_of(ty)
                .into_iter()
                .any(|member| self.is_type_assignable_to(member, written))
    }

    /// Whether the expression `node` is of a type that TypeScript has too: it is
    /// nothing that may be a key read's, wider than what may be written, nor
    /// what a test left of one.
    fn is_known_as_written(
        &mut self,
        node: Node,
        (read, written): (TypeId, TypeId),
        steps: &mut usize,
    ) -> bool {
        let node = skip_parentheses(self.ast, node);
        let Some(facts) = self.typed_facts.last_checked(node) else {
            return false;
        };
        let (ty, declared) = (facts.ty, facts.declared);
        let of_read = self.typed_facts.object_assign.read.get(&node);
        let of_read = of_read.map(|read| read.ty);
        let types = [Some(ty), of_read.or(declared)];
        types.into_iter().flatten().all(|ty| {
            let ty = self.get_type_with_facts(ty, TypeFacts::NE_UNDEFINED_OR_NULL);
            self.is_type_assignable_to(ty, written) || !self.may_be_written(ty, read, written)
        }) && !self.holds_what_a_test_left(node, (read, written), steps)
    }

    /// The initializer of the variable that the identifier `node` names, where
    /// the variable's type is not written, and whether it is the variable's own
    /// and not of a pattern that the variable is in.
    pub(super) fn initializer_of_inferred(&mut self, node: Node) -> Option<(Node, bool)> {
        let ast = self.ast;
        let symbol = self.get_resolved_symbol(node);
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return None;
        }
        let root = get_root_declaration(ast, declaration);
        (root.kind(ast) == SyntaxKind::VariableDeclaration
            && root.type_(ast).is_nil()
            && root.initializer(ast).is_some())
        .then(|| (root.initializer(ast), root == declaration))
    }

    /// Whether the expression `node` holds a read that a test left nothing of
    /// that TypeScript writes, though its type before the test had such: where
    /// the test was of a key read, TypeScript has a `never` there. Not one of a
    /// variable whose type is written. (Each node read is one of `steps`: past
    /// [`PARTS_OF_A_SOURCE`] there may be one.)
    fn holds_what_a_test_left(
        &mut self,
        node: Node,
        (read, written): (TypeId, TypeId),
        steps: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(part) = pending.pop() {
            *steps = steps.saturating_add(1);
            if *steps > PARTS_OF_A_SOURCE {
                return true;
            }
            // (A name that is no expression has no facts. An access whose
            // check has recorded none yet may be one.)
            let facts = self.typed_facts.last_checked(part);
            if facts.is_none()
                && matches!(
                    part.kind(ast),
                    SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression
                )
            {
                return true;
            }
            let facts = facts.map(|facts| (facts.ty, facts.declared, facts.symbol));
            if let Some((ty, declared, symbol)) = facts {
                let declared = match self.typed_facts.object_assign.read.get(&part) {
                    Some(read) => Some(read.ty),
                    None => declared,
                };
                if !self.is_variable_of_a_written_type(part, symbol)
                    && (ty == self.never_type || !self.may_be_written(ty, read, written))
                    && declared.is_some_and(|ty| self.may_be_written(ty, read, written))
                {
                    return true;
                }
            }
            part.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// Whether the expression `node`, of the symbol `symbol`, is an identifier
    /// that names no variable or parameter whose type is inferred.
    fn is_variable_of_a_written_type(&self, node: Node, symbol: Option<SymbolId>) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let declaration = symbol.map(|symbol| self.sym(symbol).value_declaration);
        !declaration.is_some_and(|declaration| {
            declaration.is_some() && {
                let root = get_root_declaration(ast, declaration);
                matches!(
                    root.kind(ast),
                    SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                ) && root.type_(ast).is_nil()
            }
        })
    }

    /// The type of the values of the type `ty` that the operators around an
    /// expression leave, each a fact of `left`.
    fn type_left_of(&mut self, ty: TypeId, left: TypeFacts) -> TypeId {
        // (`(a && b) || c` gives an `a` that is falsy and is not.)
        if left.intersects(TypeFacts::TRUTHY) && left.intersects(TypeFacts::FALSY) {
            return self.never_type;
        }
        let facts = [
            TypeFacts::NE_UNDEFINED_OR_NULL,
            TypeFacts::TRUTHY,
            TypeFacts::FALSY,
        ];
        let asked = facts.into_iter().filter(|&fact| left.intersects(fact));
        asked.fold(ty, |ty, fact| self.get_type_with_facts(ty, fact))
    }

    /// The type that the parameter of `signature` at `position`, of the type
    /// `ty`, takes: where its written type reads a type parameter by keys, `set<T,
    /// K extends keyof T>(o: T, k: K, v: T[K])`, and that is the value of an
    /// `Object.assign` with a wider signature, what a key writes there (I-2283).
    /// Only where the type parameter is not in it otherwise: `(o: T) => T[K]` is
    /// given the value itself.
    pub(crate) fn hook_written_parameter(
        &mut self,
        signature: SignatureId,
        position: i32,
        ty: TypeId,
    ) -> WrittenParameter {
        let as_read = WrittenParameter {
            context: ty,
            ty,
            is_value: true,
        };
        if self.typed_facts.object_assign.mark.is_none() {
            return as_read;
        }
        let has_rest = self.signature_has_rest_parameter(signature);
        let parameters = &self.sig(signature).parameters;
        let Ok(position) = usize::try_from(position) else {
            return as_read;
        };
        let last = parameters.len().saturating_sub(1);
        let rest = (has_rest && position >= last).then(|| position.saturating_sub(last));
        let at = if rest.is_some() { last } else { position };
        let Some(&parameter) = parameters.get(at) else {
            return as_read;
        };
        let links = self.value_symbol_links.get_by_id(&self.symbols, parameter);
        let (generic, mut mapper) = (links.target, links.mapper);
        if generic.is_nil() || mapper.is_nil() {
            return as_read;
        }
        let declaration = self.sym(generic).value_declaration;
        if declaration.is_nil() || declaration.kind(self.ast) != SyntaxKind::Parameter {
            return as_read;
        }
        let declared = self.get_type_of_parameter(generic);
        if rest.is_none()
            && let Some(written) = self.written_by_accesses(declared, mapper)
        {
            return WrittenParameter {
                context: written,
                ty: written,
                is_value: true,
            };
        }
        let mut is_wider = false;
        let reads = self.reads_of_parameters(declaration.type_(self.ast));
        for parameter in reads.parameters {
            let value = self.get_mapped_type(parameter, mapper);
            let written = self.type_as_written(value);
            if written != value {
                is_wider = true;
                mapper = self.prepend_type_mapping(parameter, written, mapper);
            }
        }
        if !is_wider {
            return as_read;
        }
        let mut written = self.instantiate_type(declared, mapper);
        if let Some(at) = rest {
            let at = u32::try_from(at).map_or(self.number_type, |at| {
                self.get_number_literal_type(crate::jsnum::Number(f64::from(at)))
            });
            written = self.get_indexed_access_type(written, at);
        }
        WrittenParameter {
            // (A function that is given has its own parameters of what the
            // value holds.)
            context: if reads.is_value { written } else { ty },
            ty: written,
            is_value: reads.is_value,
        }
    }

    /// What TypeScript writes by a parameter of the type `declared` at `mapper`,
    /// a `T[K]` or a union with one, however the program writes it, where that
    /// is less than what the value of an `Object.assign` holds.
    fn written_by_accesses(&mut self, declared: TypeId, mapper: MapperId) -> Option<TypeId> {
        let mut is_wider = false;
        let mut types = Vec::new();
        for member in self.members_of(declared) {
            let value = self.instantiate_type(member, mapper);
            let mut written = value;
            if self.ty(member).flags.intersects(TypeFlags::INDEXED_ACCESS) {
                let (object, key) = {
                    let access = self.ty(member).as_indexed_access_type();
                    (access.object_type, access.index_type)
                };
                let key = self.instantiate_type(key, mapper);
                let keys = TypeFlags::STRING | TypeFlags::NUMBER;
                if self.ty(key).flags.intersects(keys) {
                    let object = self.instantiate_type(object, mapper);
                    written = self.written_by_key(object, key, value);
                }
            }
            is_wider |= written != value;
            types.push(written);
        }
        is_wider.then(|| self.get_union_type(&types))
    }

    /// The type that a parameter takes of the argument `argument`, of the type
    /// `given`: `written`'s, or `read`, its own, where the argument is what a key
    /// read of the value may give ([`Self::is_read_back`]), or holds what is
    /// written and is one that TypeScript takes.
    pub(crate) fn hook_argument_read_back(
        &mut self,
        (argument, given): (Node, TypeId),
        read: TypeId,
        written: WrittenParameter,
    ) -> TypeId {
        if read == written.ty {
            return read;
        }
        let is_read_back = if written.is_value {
            self.is_read_back((argument, given), read, written.ty)
        } else {
            // (What holds such a value, or is given one, may have the value's
            // put into it: one that TypeScript takes is asked for that too.)
            self.is_type_assignable_to(given, written.ty) || self.may_hold_a_read(&[argument])
        };
        if is_read_back { read } else { written.ty }
    }

    /// The type parameters that the written type `node` of a parameter reads by
    /// keys, `T[K]`, and has nowhere else.
    fn reads_of_parameters(&mut self, node: Node) -> ReadParameters {
        let ast = self.ast;
        let mut found = ReadParameters {
            parameters: Vec::new(),
            is_value: true,
        };
        if node.is_nil() {
            return found;
        }
        let mut bare = FxHashSet::default();
        // An explicit stack: a type nests as deep as the parser allows. Each
        // with whether it is the parameter's value itself, or a member of it.
        let mut is_of_rest = node.parent(ast).dot_dot_dot_token(ast).is_some();
        let mut pending = vec![(node, true)];
        while let Some((node, is_value)) = pending.pop() {
            let mut are_values = false;
            match node.kind(ast) {
                SyntaxKind::IndexedAccessType => {
                    found.is_value &= is_value;
                    let object = skip_type_parentheses(ast, node.object_type(ast));
                    match self.type_parameter_named(object) {
                        Some(parameter) => found.parameters.push(parameter),
                        None => pending.push((object, false)),
                    }
                    pending.push((node.index_type(ast), false));
                    continue;
                }
                SyntaxKind::TypeReference => bare.extend(self.type_parameter_named(node)),
                // (Of its keys, a type tells no more.)
                SyntaxKind::TypeOperator
                    if node.operator(ast) == SyntaxKind::KeyOfKeyword
                        && self
                            .type_parameter_named(skip_type_parentheses(ast, node.type_(ast)))
                            .is_some() =>
                {
                    continue;
                }
                SyntaxKind::ParenthesizedType | SyntaxKind::UnionType => are_values = is_value,
                SyntaxKind::ArrayType => {
                    are_values = std::mem::take(&mut is_of_rest);
                }
                _ => {}
            }
            node.for_each_child(ast, |child| {
                pending.push((child, are_values));
                false
            });
        }
        found
            .parameters
            .retain(|parameter| !bare.contains(parameter));
        found
    }

    /// The type parameter that the written type `node` is.
    fn type_parameter_named(&mut self, node: Node) -> Option<TypeId> {
        if node.kind(self.ast) != SyntaxKind::TypeReference {
            return None;
        }
        let symbol = self.get_symbol_from_type_reference(node);
        let is_parameter = self
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::TYPE_PARAMETER);
        is_parameter.then(|| self.get_declared_type_of_type_parameter(symbol))
    }
}

/// What a parameter takes ([`Checker::hook_written_parameter`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct WrittenParameter {
    /// What an argument is checked against.
    pub(crate) context: TypeId,
    ty: TypeId,
    /// Whether an argument is what is written, and not a value or a function
    /// that holds or gives it.
    is_value: bool,
}

/// The type parameters that a written type reads by keys
/// ([`Checker::reads_of_parameters`]).
#[derive(Debug)]
struct ReadParameters {
    parameters: Vec<TypeId>,
    is_value: bool,
}
