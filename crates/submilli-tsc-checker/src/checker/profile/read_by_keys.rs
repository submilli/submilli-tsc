//! The value of an `Object.assign` with a source of an index signature, read
//! by a key (rows `object-assign-record-source`, O-596, and
//! `object-assign-instance-source`, O-217, I-1736; D-1486): the type of a read
//! is of the members too that the key may name.
//!
//! The call's type keeps TypeScript's signatures and says it by a part of its
//! own, an object type of no member (`mark_of_keys`), which `hook_read_by_key`
//! asks for where TypeScript reads an index signature. So what is written by a
//! key and what the value is assigned to stay TypeScript's, a repeated
//! `Object.assign` adds nothing, and a generic function's call has it by its
//! instantiation. An array's signature is itself wider (`index_beside`,
//! D-1411), so that the value is held at no signature of its elements alone: a
//! second part says what a key writes there (`mark_of_writes`, I-2283,
//! D-1526), and what an argument for a parameter of a type `T[K]` is taken at
//! (`hook_written_parameter`). What a key read of the value may be written
//! back to it, though the read is wider than what TypeScript writes there
//! (`hook_written_back`). A spread and an object rest of the value have the
//! parts too (`hook_copy_of_assign`, I-2280), but for the reads of a member
//! that may hold a function whose type is inferred (`is_all_written`, I-2402).
//!
//! In a generic function the read has the members of the type parameter,
//! `T[keyof T & string]`, and a part of the read's own beside `T`, by which an
//! instance leaves out a member whose type is inferred from the read
//! (`hook_unread_member`, I-2284). Which are, the program's text says
//! ([`super::inferred_from`], D-1525). The type inferred for a function whose
//! read holds that function has `{}` there (`hook_returned_by_itself`).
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

use super::inferred_from::{InferredFrom, is_written};
use crate::prelude::*;

/// Most types read of what a function returns for the function itself
/// ([`Checker::hook_returned_by_itself`]).
const PARTS_OF_A_RETURN: usize = 4096;

/// Most nodes read of a value that a key writes, for a read that a test
/// narrowed ([`Checker::holds_what_a_test_left`]).
const PARTS_OF_A_SOURCE: usize = 4096;

/// The value type of an index signature, of keys of the type `key`, that is
/// wider than TypeScript's.
#[derive(Debug, Clone, Copy)]
pub(super) struct WiderValue {
    pub(super) key: TypeId,
    pub(super) read: TypeId,
    /// TypeScript's.
    pub(super) written: TypeId,
}

/// The parts of types that say how a key reads the value of `Object.assign`,
/// and what the reads ask of the program.
#[derive(Debug, Default)]
pub(crate) struct ReadByKeys {
    /// The part that says that keys read a value so
    /// (`Checker::mark_of_keys`), once a call has it.
    mark: Option<TypeId>,
    /// The same of a spread or an object rest of such a value, once there is
    /// one (`Checker::hook_copy_of_assign`).
    mark_of_copies: Option<TypeId>,
    /// The reads in generic functions of such a copy.
    of_copies: FxHashSet<Node>,
    /// By the part of a read in a generic function, the read, and the reverse
    /// (`Checker::values_named_by`).
    reads: FxHashMap<TypeId, Node>,
    marks_of_reads: FxHashMap<Node, TypeId>,
    /// By an element access that reads a value by a key, the type it has
    /// where no test narrows it.
    read: FxHashMap<Node, TypeId>,
    /// By one that writes a value whose signature is wider than TypeScript's,
    /// what the signature reads.
    written: FxHashMap<Node, TypeId>,
    pub(super) inferred: InferredFrom,
}

impl Checker<'_> {
    /// The positions of the sources of the call of `Object.assign` resolved to
    /// `signature` that have an index signature whose key may name a member of
    /// another argument (rows `object-assign-instance-source`, O-217, I-1736,
    /// and `object-assign-record-source`, O-596). No member's type is asked
    /// for: it may be one that is being inferred from the call.
    pub(super) fn sources_read_by_keys(&mut self, signature: SignatureId) -> Vec<usize> {
        let arguments: Vec<TypeId> = (0..self.get_parameter_count(signature))
            .map(|position| self.get_type_at_position(signature, position))
            .collect();
        let mut found = Vec::new();
        for (at, &source) in arguments.iter().enumerate().skip(1) {
            if self.has_index(source) {
                found.push(at);
            }
        }
        if !found.is_empty() {
            let mut named = Vec::with_capacity(arguments.len());
            for &argument in &arguments {
                named.push(self.may_have_named(argument));
            }
            found.retain(|&source| {
                named
                    .iter()
                    .enumerate()
                    .any(|(at, &is_named)| is_named && at != source)
            });
        }
        found
    }

    /// Whether a value of the type `t` has an index signature, by a type that
    /// may be asked for it ([`Self::members_are_told`]).
    fn has_index(&mut self, t: TypeId) -> bool {
        let bound = self.get_base_constraint_or_type(t);
        self.members_of(bound).into_iter().any(|member| {
            !self.adds_nothing(member)
                && self.members_are_told(member)
                && !self.get_index_infos_of_type(member).is_empty()
        })
    }

    /// Whether a value of the type `t` may have a member of its own type
    /// that a key names: of a type parameter's value, at some type argument.
    fn may_have_named(&mut self, t: TypeId) -> bool {
        if self.is_generic_object_type(t) {
            return true;
        }
        self.members_of(t).into_iter().any(|member| {
            !self.adds_nothing(member)
                && (!self.members_are_told(member)
                    || self
                        .get_properties_of_type(member)
                        .into_iter()
                        .any(|property| self.is_named_by_keys_of_type(property)))
        })
    }

    /// Whether a key may name `property`: no symbol's, no `#name`, and none
    /// that the prelude declares, as an array's `length`.
    pub(super) fn is_named_by_keys_of_type(&mut self, property: SymbolId) -> bool {
        !self.is_known_symbol(property)
            && !self.is_private_identifier_symbol(property)
            && !self.is_declared_by_prelude(property)
    }

    /// The type `added` of what a source adds to an `Object.assign`'s value,
    /// each member of it that has an index signature with the part that says
    /// that a read of the value by a key gives a member that the key may name
    /// too ([`Self::hook_read_by_key`]), and with one for each signature of
    /// `wider`.
    pub(super) fn read_by_keys(&mut self, added: TypeId, wider: &[WiderValue]) -> TypeId {
        let mut parts = vec![self.mark_of_keys()];
        for &value in wider {
            parts.extend(self.mark_of_writes(value));
        }
        self.with_marks(added, &parts)
    }

    /// The type `t`, each member of it that has an index signature with the
    /// parts `marks`.
    fn with_marks(&mut self, t: TypeId, marks: &[TypeId]) -> TypeId {
        self.map_type(t, &mut |c: &mut Checker, member: TypeId| {
            if c.has_index(member) {
                let parts: Vec<TypeId> = std::iter::once(member)
                    .chain(marks.iter().copied())
                    .collect();
                c.get_intersection_type(&parts)
            } else {
                member
            }
        })
    }

    /// The part of a type that says that keys read it so: an interface of no
    /// member and no declaration, of which every object is and which each
    /// instantiation of a type keeps. No program can name it, and an
    /// interface's value may have more members than it tells, so TypeScript
    /// finds no index signature in it. Type texts, the typed facts and the
    /// lowering leave it out ([`Self::type_without_mark`]), as does what is
    /// inferred of a value beside another type.
    fn mark_of_keys(&mut self) -> TypeId {
        if let Some(mark) = self.typed_facts.object_assign.mark {
            return mark;
        }
        let mark = self.interface_of_no_member();
        self.typed_facts.object_assign.mark = Some(mark);
        mark
    }

    /// The part of the type of a spread or an object rest of such a value: a
    /// key reads it so too, but for a member that may hold a function whose
    /// type is inferred ([`Self::is_all_written`]).
    fn mark_of_copies(&mut self) -> TypeId {
        if let Some(mark) = self.typed_facts.object_assign.mark_of_copies {
            return mark;
        }
        let mark = self.interface_of_no_member();
        self.typed_facts.object_assign.mark_of_copies = Some(mark);
        mark
    }

    /// A new interface of no member and no declaration.
    fn interface_of_no_member(&mut self) -> TypeId {
        let symbol = self.new_symbol(SymbolFlags::INTERFACE, Name::INTERNAL_TYPE);
        let ty = self.new_object_type(ObjectFlags::INTERFACE, symbol);
        let members = self.symbols.new_table();
        self.set_structured_type_members(ty, members, &[], &[], &[]);
        ty
    }

    /// The part of a type that says that a key writes `value.written` where
    /// the index signature reads `value.read`: the prelude's `Record<never,
    /// [M, K, R, W]>` of [`Self::mark_of_keys`]'s `M` and the signature's keys
    /// `K`, an object type of no member that no program can write, and whose
    /// types each instantiation goes into.
    fn mark_of_writes(&mut self, value: WiderValue) -> Option<TypeId> {
        let mark = self.mark_of_keys();
        let record = self.prelude_alias("Record", 2)?;
        let types = self.create_tuple_type(&[mark, value.key, value.read, value.written]);
        let never = self.never_type;
        Some(self.get_type_alias_instantiation(record, &[never, types], None))
    }

    /// What `part` says, where it is [`Self::mark_of_writes`]'s.
    fn written_beside(&mut self, part: TypeId) -> Option<WiderValue> {
        let mark = self.typed_facts.object_assign.mark?;
        let data = self.ty(part);
        if !data.object_flags.intersects(ObjectFlags::MAPPED) {
            return None;
        }
        let &[_, types] = data.alias.as_ref()?.type_arguments.as_slice() else {
            return None;
        };
        if !self.is_tuple_type(types) {
            return None;
        }
        match self.get_type_arguments(types).as_ref() {
            &[first, key, read, written] if first == mark => {
                Some(WiderValue { key, read, written })
            }
            _ => None,
        }
    }

    /// Whether `part` is a part of a type that is the check's alone.
    fn is_mark(&mut self, part: TypeId) -> bool {
        let known = &self.typed_facts.object_assign;
        known.mark == Some(part)
            || known.mark_of_copies == Some(part)
            || known.reads.contains_key(&part)
            || self.written_beside(part).is_some()
    }

    /// `parts`, those of an intersection, without those of the check alone.
    pub fn hook_parts_shown(&mut self, mut parts: Vec<TypeId>) -> Vec<TypeId> {
        if self.typed_facts.object_assign.mark.is_some() {
            parts.retain(|&part| !self.is_mark(part));
        }
        parts
    }

    /// The type `t` without the parts of the check alone, of each member of a
    /// union: as the typed facts record it and the lowering writes it. (Such a
    /// part alone is `{}`.)
    pub fn type_without_mark(&mut self, t: TypeId) -> TypeId {
        // (No type is read for it before a call has made one: each read of a
        // loop's analysis has its price, O-130.)
        if self.typed_facts.object_assign.mark.is_none() {
            return t;
        }
        let flags = self.ty(t).flags;
        if !flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            return if flags.intersects(TypeFlags::OBJECT) && self.is_mark(t) {
                self.empty_type_literal_type
            } else {
                t
            };
        }
        let mut types = self.members_of(t);
        let mut is_marked = false;
        for ty in &mut types {
            if self.ty(*ty).flags.intersects(TypeFlags::INTERSECTION) {
                let parts = self.parts_of(*ty);
                let shown = self.hook_parts_shown(parts.clone());
                if shown.len() != parts.len() {
                    is_marked = true;
                    *ty = self.get_intersection_type(&shown);
                }
            }
        }
        if is_marked {
            self.get_union_type(&types)
        } else {
            t
        }
    }

    /// Whether the type `t`, no union, has a part of the check alone.
    fn has_marks(&mut self, t: TypeId) -> bool {
        self.parts_of(t).into_iter().any(|part| self.is_mark(part))
    }

    /// The type `copied` of what is copied of a value of the type `value`, a
    /// source of another `Object.assign`, read by a key as the value is.
    pub(super) fn with_marks_of(&mut self, value: TypeId, copied: TypeId) -> TypeId {
        if self.has_marks(value) {
            let mark = self.mark_of_keys();
            self.marked_as_copied(&[value], copied, mark)
        } else {
            copied
        }
    }

    /// The type `copied` of a copy of values of the types `values`, of which
    /// one at least is an `Object.assign`'s, with the parts that say how a key
    /// reads it, and what a key writes where a signature of it is wider than
    /// TypeScript's, which has it of those of the values.
    fn marked_as_copied(&mut self, values: &[TypeId], copied: TypeId, mark: TypeId) -> TypeId {
        let mut marks = vec![mark];
        for member in self.members_of(copied) {
            for info in self.get_index_infos_of_type(member) {
                let (key, read) = {
                    let info = self.index_info(info);
                    (info.key_type, info.value_type)
                };
                let mut written = Vec::with_capacity(values.len());
                for &value in values {
                    let held = self.get_applicable_index_info(value, key);
                    if held.is_some() {
                        let held = self.index_info(held).value_type;
                        written.push(self.written_by_key(value, key, held));
                    }
                }
                let written = self.get_union_type(&written);
                if written != read {
                    marks.extend(self.mark_of_writes(WiderValue { key, read, written }));
                }
            }
        }
        self.with_marks(copied, &marks)
    }

    /// The type of the copy that TypeScript types by `copy` from `values`, a
    /// spread's or an object rest's: of an `Object.assign`'s value, a key reads
    /// a copy that has its index signature as it reads the value (row
    /// `object-assign-record-source`, O-596, I-2280). `None` where none is such
    /// a value, and of a union, which TypeScript copies by each member.
    pub(crate) fn hook_copy_of_assign<const N: usize>(
        &mut self,
        values: [TypeId; N],
        copy: impl FnOnce(&mut Self, [TypeId; N]) -> TypeId,
    ) -> Option<TypeId> {
        self.typed_facts.object_assign.mark?;
        let mut is_marked = false;
        for value in values {
            if self.ty(value).flags.intersects(TypeFlags::UNION) {
                return None;
            }
            is_marked |= self.has_marks(value);
        }
        if !is_marked {
            return None;
        }
        let shown = values.map(|value| self.type_without_mark(value));
        let copied = copy(self, shown);
        let mark = self.mark_of_copies();
        Some(self.marked_as_copied(&values, copied, mark))
    }

    /// The type of what a key of the type `key` writes onto a value of the type
    /// `object`, whose index signature gives `value`: TypeScript's, where the
    /// signature is wider ([`Self::mark_of_writes`]). Of several signatures
    /// it is what each takes, as TypeScript has it.
    pub(super) fn written_by_key(&mut self, object: TypeId, key: TypeId, value: TypeId) -> TypeId {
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
                        written.push(read);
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

    /// Whether the type of `property` may be asked for where a type is being
    /// inferred: it is known or written ([`Self::is_told`],
    /// [`Self::type_stated_is_told`]), or no type that is being inferred may be
    /// inferred from it ([`Self::is_inferred_apart`]).
    pub(super) fn may_be_asked(&mut self, property: SymbolId) -> bool {
        self.is_told(property)
            || self.type_stated_is_told(property)
            || self.is_inferred_apart(property)
    }

    /// Row `object-assign-record-source` (O-596), and an array's elements
    /// (O-217, I-1736): the type of a read by a key of the type `key`, no
    /// property's name, of a value of the type `object` (`whole`: before its
    /// type parameters are read by their bounds), whose index signature gives
    /// `value`. Of the value of an `Object.assign`, it is of the types too of
    /// the members that the key may name: the value keeps those where the
    /// source has no such key, or they are written over the source's.
    ///
    /// Only of a read that the source writes, at `access_node`: what is
    /// written by a key stays TypeScript's ([`Self::written_by_key`]), as every
    /// member that it may name is not of the wider type. A type `T[K]` is
    /// what the signature gives: a getter returns it, a mapped type has it, and
    /// what a setter takes is asked for where it is called
    /// ([`Self::hook_written_parameter`]).
    pub(crate) fn hook_read_by_key(
        &mut self,
        (whole, object): (TypeId, TypeId),
        key: TypeId,
        value: TypeId,
        (access, access_node): (AccessFlags, Node),
    ) -> TypeId {
        if self.typed_facts.object_assign.mark.is_none() {
            return value;
        }
        if access.intersects(AccessFlags::WRITING) {
            if self.is_target_of_a_loop(access_node) {
                return value;
            }
            let written = self.written_by_key(object, key, value);
            if written != value && access_node.is_some() {
                self.typed_facts
                    .object_assign
                    .written
                    .insert(access_node, value);
            }
            return written;
        }
        if access_node.is_nil() || access_node.kind(self.ast) == SyntaxKind::IndexedAccessType {
            return value;
        }
        let mut values = vec![value];
        let held = self.values_of_assign(object);
        let is_assigns = !held.is_empty();
        for held in held {
            values.extend(self.members_a_key_names(held, key, access_node));
            let flags = self.ty(key).flags;
            for info in self.get_index_infos_of_type(held) {
                let (named, member) = {
                    let info = self.index_info(info);
                    (info.key_type, info.value_type)
                };
                if flags.intersects(TypeFlags::STRING)
                    || flags.intersects(TypeFlags::NUMBER) && named == self.string_type
                {
                    values.push(member);
                }
            }
        }
        for held in self.values_of_assign(whole) {
            if self.is_copy_of_assign(held) {
                let known = &mut self.typed_facts.object_assign;
                known.of_copies.insert(access_node);
            }
            for part in self.parts_of(held) {
                // (`this` is read by its class's members, above: what a class
                // below declares more is not told.)
                if self.is_generic_object_type(part) && !self.is_this_type_parameter(part) {
                    values.push(self.values_named_by(part, key, access_node));
                }
            }
        }
        let read = if values.len() == 1 {
            value
        } else {
            self.get_union_type(&values)
        };
        if is_assigns {
            self.typed_facts
                .object_assign
                .read
                .insert(access_node, read);
        }
        read
    }

    /// Whether `target` is what a `for...of` assigns its values to, which is
    /// taken as a pattern's target is (I-2399).
    fn is_target_of_a_loop(&self, target: Node) -> bool {
        if target.is_nil() {
            return false;
        }
        let ast = self.ast;
        let mut around = target;
        while around.parent(ast).is_some()
            && around.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression
        {
            around = around.parent(ast);
        }
        let place = around.parent(ast);
        place.is_some()
            && place.kind(ast) == SyntaxKind::ForOfStatement
            && place.initializer(ast) == around
    }

    /// The type of each member of the intersection `held` that a key of the
    /// type `key` may name, as TypeScript has it of the parts that declare it.
    /// (Not of one whose type may not be asked for here, as the `read` may be
    /// what it is inferred from ([`Self::may_be_asked`]): TypeScript, which
    /// does not ask, finds no cycle. Nor of a function
    /// that may return the read: [`Self::without_functions_of`]; nor, of a
    /// spread's copy, of one that may hold a function: [`Self::is_all_written`].)
    fn members_a_key_names(&mut self, held: TypeId, key: TypeId, read: Node) -> Vec<TypeId> {
        let is_copy = self.is_copy_of_assign(held);
        let mut found: FxIndexMap<Name, Vec<TypeId>> = FxIndexMap::default();
        for part in self.parts_of(held) {
            if !self.members_are_told(part) && !self.properties_are_told(part) {
                continue;
            }
            for property in self.get_properties_of_type(part) {
                if self.is_named_by_keys_of_type(property)
                    && self.is_named_by(property, key)
                    && self.may_be_asked(property)
                {
                    let member = self.get_type_of_symbol(property);
                    if is_copy && !self.is_all_written(member) {
                        continue;
                    }
                    let member = self.without_functions_of(member, read);
                    let name = self.sym(property).name;
                    found.entry(name).or_default().push(member);
                }
            }
        }
        let mut values = Vec::with_capacity(found.len());
        for (_, types) in found {
            let member = self.get_intersection_type(&types);
            values.push(self.get_type_with_facts(member, TypeFacts::NE_UNDEFINED));
        }
        values
    }

    /// The type `member` of a member, without a function that may return what
    /// `read` reads, where its return type is not written: to call the read
    /// value would ask for that type while it is inferred, a cycle that
    /// TypeScript has not (I-2284).
    fn without_functions_of(&mut self, member: TypeId, read: Node) -> TypeId {
        self.map_type(member, &mut |c: &mut Checker, part: TypeId| {
            let is_function = c.ty(part).object_flags.intersects(ObjectFlags::ANONYMOUS);
            if is_function
                && c.get_signatures_of_type(part, SignatureKind::CALL)
                    .iter()
                    .any(|&signature| {
                        let declaration = c.sig(signature).declaration;
                        declaration.is_some() && c.may_return_what_is_read(declaration, read)
                    })
            {
                c.never_type
            } else {
                part
            }
        })
    }

    /// The type `returned` inferred for what the function `declaration`
    /// returns, a part of which that holds the function itself is `{}`, which
    /// any value of it is, where it has the part of a read by a key: the
    /// function's type would else name itself, and the lowering has no form
    /// for such a type (I-2284). One that names itself in TypeScript too, and
    /// an `async` function's or a generator's, stays as it is.
    pub(crate) fn hook_returned_by_itself(
        &mut self,
        declaration: Node,
        returned: TypeId,
    ) -> TypeId {
        let known = &self.typed_facts.object_assign;
        if known.read.is_empty() && known.reads.is_empty() {
            return returned;
        }
        let mut holds = false;
        let cut = self.map_type(returned, &mut |c: &mut Checker, part: TypeId| {
            if c.holds_function(part, declaration) {
                holds = true;
                c.empty_type_literal_type
            } else {
                part
            }
        });
        if !holds || get_function_flags(self.ast, declaration) != FunctionFlags::NORMAL {
            return returned;
        }
        let known = &self.typed_facts.object_assign;
        let mut reads: Vec<Node> = known.read.keys().copied().collect();
        reads.extend(known.reads.values().copied());
        let is_read = reads
            .into_iter()
            .any(|read| self.may_return_what_is_read(declaration, read));
        if is_read { cut } else { returned }
    }

    /// Whether a value of the type `t` holds the function `declaration`, by
    /// the types that are known: a class or an interface is named, whatever
    /// its members are.
    fn holds_function(&mut self, t: TypeId, declaration: Node) -> bool {
        let mut seen = FxHashSet::default();
        let mut pending = vec![t];
        while let Some(part) = pending.pop() {
            if !seen.insert(part) {
                continue;
            }
            if seen.len() > PARTS_OF_A_RETURN {
                return false;
            }
            let data = self.ty(part);
            if data.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(data.types());
                continue;
            }
            let flags = data.object_flags;
            if flags.intersects(ObjectFlags::REFERENCE) {
                pending.extend(self.get_type_arguments(part).iter());
                continue;
            }
            if !flags.intersects(ObjectFlags::ANONYMOUS | ObjectFlags::MAPPED)
                || !self.members_are_told(part) && !self.properties_are_told(part)
            {
                continue;
            }
            for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                for &signature in self.get_signatures_of_type(part, kind).iter() {
                    let signature = self.sig(signature);
                    if signature.declaration == declaration {
                        return true;
                    }
                    if signature.resolved_return_type.is_some() {
                        pending.push(signature.resolved_return_type);
                    }
                }
            }
            for property in self.get_properties_of_type(part) {
                if self.is_told(property) {
                    pending.push(self.get_type_of_symbol(property));
                }
            }
        }
        false
    }

    /// The type of the members of the generic type `part` that an index
    /// signature of keys of the type `key` names at `read`: `T[keyof T &
    /// string]`. The object is `T` beside a part that says which read it is of,
    /// by which an instance leaves out the members that may not be asked for
    /// ([`Self::hook_unread_member`]).
    fn values_named_by(&mut self, part: TypeId, key: TypeId, read: Node) -> TypeId {
        let names = if key == self.number_type {
            let numeric = [self.number_type, self.numeric_string_type];
            self.get_union_type(&numeric)
        } else {
            key
        };
        let keys = self.get_index_type(part);
        let named = self.get_intersection_type(&[keys, names]);
        let mark = if let Some(&mark) = self.typed_facts.object_assign.marks_of_reads.get(&read) {
            mark
        } else {
            let mark = self.interface_of_no_member();
            let known = &mut self.typed_facts.object_assign;
            known.marks_of_reads.insert(read, mark);
            known.reads.insert(mark, read);
            mark
        };
        let object = self.get_intersection_type(&[part, mark]);
        self.get_indexed_access_type(object, named)
    }

    /// Whether `property`, of the type `object`, is left out of the type of a
    /// read by a key in a generic function, at the type arguments that `object`
    /// has ([`Self::values_named_by`]): its type may be one that is being
    /// inferred from the read, as of [`Self::members_a_key_names`].
    pub(crate) fn hook_unread_member(&mut self, object: TypeId, property: SymbolId) -> bool {
        if self.typed_facts.object_assign.reads.is_empty() {
            return false;
        }
        let mut reads = Vec::new();
        for member in self.members_of(object) {
            if self.ty(member).flags.intersects(TypeFlags::INTERSECTION) {
                let known = &self.typed_facts.object_assign.reads;
                let parts = self.ty(member).types();
                reads.extend(parts.iter().filter_map(|part| known.get(part).copied()));
            }
        }
        if reads.is_empty() {
            return false;
        }
        if !self.may_be_asked(property) {
            return true;
        }
        let known = &self.typed_facts.object_assign.of_copies;
        reads.iter().any(|read| known.contains(read)) && {
            let member = self.get_type_of_symbol(property);
            !self.is_all_written(member)
        }
    }

    /// The type that the assignment target `target`, of the type `ty`, takes of
    /// the expression `source` (none: a part of a pattern's value) of the type
    /// `given`: that of its signature, and not what TypeScript writes there,
    /// where the value is one that a key read of such a value
    /// may give ([`Self::is_read_back`]).
    pub(crate) fn hook_written_back(
        &mut self,
        target: Node,
        ty: TypeId,
        (source, given): (Node, TypeId),
    ) -> TypeId {
        let written = &self.typed_facts.object_assign.written;
        if written.is_empty() {
            return ty;
        }
        let target = skip_parentheses(self.ast, target);
        match written.get(&target).copied() {
            Some(read) if self.is_read_back((source, given), read, ty) => read,
            _ => ty,
        }
    }

    /// The type of what the value holds that the element access `target` writes
    /// by a key, where its signature is wider than what TypeScript writes: the
    /// typed facts have the target of it.
    pub(crate) fn type_held_at(&self, target: Node) -> Option<TypeId> {
        self.typed_facts.object_assign.written.get(&target).copied()
    }

    /// Whether the value takes the expression `source`, of the type `given`,
    /// where its signature reads `read` and TypeScript writes `written`, less:
    /// it may be what a key read of such a value gives (`r[j] = r[i]`, `const t
    /// = r[i]; r[j] = t`), which TypeScript has as `written`. So it is, but
    /// where a part of it that is no choice of others is surely nothing that
    /// TypeScript takes: no member of its type is, and it is nothing that a
    /// test narrowed of such a type, but of a variable whose type is written, nor
    /// a variable's that is initialized with what may be one.
    /// What a pattern gives (no `source`) is taken (I-2399).
    ///
    /// The parts have the types that their check recorded, and none is checked
    /// again: a source may hold another such write, at each depth.
    pub(crate) fn is_read_back(
        &mut self,
        (source, given): (Node, TypeId),
        read: TypeId,
        written: TypeId,
    ) -> bool {
        if read == written || self.is_type_assignable_to(given, written) {
            return false;
        }
        if source.is_nil() {
            return self.is_type_assignable_to(given, read);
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
            if self.may_be_written(ty, read, written) {
                continue;
            }
            let initializer = match node.kind(ast) {
                SyntaxKind::Identifier => self.initializer_of_inferred(node),
                _ => None,
            };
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
        let of_read = self.typed_facts.object_assign.read.get(&node).copied();
        let types = [Some(ty), of_read.or(declared)];
        types.into_iter().flatten().all(|ty| {
            let ty = self.get_type_with_facts(ty, TypeFacts::NE_UNDEFINED_OR_NULL);
            self.is_type_assignable_to(ty, written) || !self.may_be_written(ty, read, written)
        }) && !self.holds_what_a_test_left(node, (read, written), steps)
    }

    /// The initializer of the variable that the identifier `node` names, where
    /// the variable's type is not written, and whether it is the variable's own
    /// and not of a pattern that the variable is in.
    fn initializer_of_inferred(&mut self, node: Node) -> Option<(Node, bool)> {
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
                    Some(&declared) => Some(declared),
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

    /// The type that the parameter of `signature` at `position` takes, whose
    /// type is `ty`: of a `T[K]` where `T` is an `Object.assign`'s value of a
    /// wider signature, what a key writes there (`set<T, K extends keyof T>(o:
    /// T, k: K, v: T[K])`, I-2283).
    pub(crate) fn hook_written_parameter(
        &mut self,
        signature: SignatureId,
        position: i32,
        ty: TypeId,
    ) -> TypeId {
        if self.typed_facts.object_assign.mark.is_none() {
            return ty;
        }
        let parameter = usize::try_from(position)
            .ok()
            .and_then(|at| self.sig(signature).parameters.get(at).copied());
        let Some(parameter) = parameter else {
            return ty;
        };
        let links = self.value_symbol_links.get_by_id(&self.symbols, parameter);
        let (declared, mapper) = (links.target, links.mapper);
        if declared.is_nil() || mapper.is_nil() {
            return ty;
        }
        let declared = self.get_type_of_symbol(declared);
        if !self
            .ty(declared)
            .flags
            .intersects(TypeFlags::INDEXED_ACCESS)
        {
            return ty;
        }
        let (object, key) = {
            let access = self.ty(declared).as_indexed_access_type();
            (access.object_type, access.index_type)
        };
        let object = self.instantiate_type(object, mapper);
        let key = self.instantiate_type(key, mapper);
        let is_index = self
            .ty(key)
            .flags
            .intersects(TypeFlags::STRING | TypeFlags::NUMBER);
        if is_index {
            self.written_by_key(object, key, ty)
        } else {
            ty
        }
    }

    /// The members of the type `t` that are values of an `Object.assign`,
    /// read by keys ([`Self::mark_of_keys`]), or copies of one.
    fn values_of_assign(&mut self, t: TypeId) -> Vec<TypeId> {
        let mut found = self.members_of(t);
        found.retain(|&member| self.ty(member).flags.intersects(TypeFlags::INTERSECTION));
        if !found.is_empty() {
            let known = &self.typed_facts.object_assign;
            let marks = [known.mark, known.mark_of_copies];
            found.retain(|&member| {
                let parts = self.ty(member).types();
                marks.iter().flatten().any(|mark| parts.contains(mark))
            });
        }
        found
    }

    /// Whether the type `held`, one of [`Self::values_of_assign`], is of a
    /// spread or an object rest.
    fn is_copy_of_assign(&self, held: TypeId) -> bool {
        let known = &self.typed_facts.object_assign;
        let parts = self.ty(held).types();
        !known.mark.is_some_and(|mark| parts.contains(&mark))
    }

    /// Whether no function whose return type is inferred is reached from a
    /// value of the type `t`, by what the program writes, of
    /// [`PARTS_OF_A_RETURN`] types at most: a value of a primitive type, or an
    /// object of such members, whose functions' types are written. A read of a
    /// spread of an `Object.assign`'s value has no other member: TypeScript,
    /// which reads its signature alone, has no cycle by one (I-2402).
    fn is_all_written(&mut self, t: TypeId) -> bool {
        let ast = self.ast;
        let mut seen = FxHashSet::default();
        let mut pending = vec![t];
        while let Some(part) = pending.pop() {
            if !seen.insert(part) {
                continue;
            }
            if seen.len() > PARTS_OF_A_RETURN {
                return false;
            }
            let data = self.ty(part);
            if data.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(data.types());
                continue;
            }
            if data.flags.intersects(TypeFlags::INSTANTIABLE) {
                return false;
            }
            if !data.flags.intersects(TypeFlags::OBJECT) {
                continue;
            }
            let (flags, symbol) = (data.object_flags, data.symbol);
            if flags.intersects(ObjectFlags::REFERENCE) {
                pending.extend(self.get_type_arguments(part).iter());
            }
            if self.is_tuple_type(part) || symbol.is_some() && self.is_declared_by_prelude(symbol) {
                continue;
            }
            if !self.members_are_told(part) && !self.properties_are_told(part) {
                return false;
            }
            for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                for signature in self.get_signatures_of_type(part, kind).to_vec() {
                    let declaration = self.sig(signature).declaration;
                    if declaration.is_nil() || !is_written(ast, declaration) {
                        return false;
                    }
                    pending.push(self.get_return_type_of_signature(signature));
                }
            }
            for property in self.get_properties_of_type(part) {
                let declarations = self.sym(property).declarations.to_vec();
                let is_inferred = declarations.into_iter().any(|declaration| {
                    matches!(
                        declaration.kind(ast),
                        SyntaxKind::GetAccessor | SyntaxKind::PropertyDeclaration
                    ) && !is_written(ast, declaration)
                });
                if is_inferred || !self.is_told(property) && !self.type_stated_is_told(property) {
                    return false;
                }
                pending.push(self.get_type_of_symbol(property));
            }
        }
        true
    }

    /// Whether a key of the type `key`, a `string`, a `number` or a template's,
    /// may be the name of `property`.
    pub(super) fn is_named_by(&mut self, property: SymbolId, key: TypeId) -> bool {
        let flags = self.ty(key).flags;
        if flags.intersects(TypeFlags::STRING) {
            return true;
        }
        if flags.intersects(TypeFlags::NUMBER) {
            return is_numeric_literal_name(self.ast.names.text(&self.sym(property).name));
        }
        let name = self.get_string_literal_type(&self.ast.names.text(&self.sym(property).name));
        self.is_type_assignable_to(name, key)
    }
}
