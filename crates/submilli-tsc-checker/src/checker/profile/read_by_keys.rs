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
//! D-1526), which [`super::writes_by_keys`] reads. A spread and an object rest
//! of the value have the parts too (`hook_copy_of_assign`, I-2280).
//!
//! In a generic function the read has the members of the type parameter,
//! `T[keyof T & string]`, and a part of the read's own beside `T`, by which an
//! instance leaves out a member whose type is inferred from the read
//! (`hook_member_of_a_read`, I-2284). Which are, the program's text says
//! ([`super::inferred_from`], D-1525).
//!
//! What a read adds to TypeScript's type may be the function that returns the
//! read, whose type TypeScript infers with no cycle: the read has `{}` for it
//! (`function_of_a_cycle`, D-1585). An object that holds such a function is
//! noted (`AddedObjects`), a union that reduces its members by their subtypes
//! compares none of them (`hook_reduce_apart`), and the type inferred for a
//! function or a getter has `{}` for one that holds a function of its cycle
//! (`hook_returned_by_itself`).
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

use super::functions_called::MembersNamed;
use super::inferred_from::{InferredFrom, is_written};
use super::texts_of_keys::TextsOfKeys;
use super::told_again::ToldValues;
use super::written_records::is_target_of_a_sum;
use crate::prelude::*;

/// Most types read of what a function returns for the function itself
/// ([`Checker::hook_returned_by_itself`]).
const PARTS_OF_A_RETURN: usize = 4096;

/// Most types that hold one another in what a function returns, of which each
/// is written again without the function ([`Checker::cut_of_function`]).
const CUTS_IN_ANOTHER: usize = 512;

/// Most parts read of the left operand of a `??` or a `||`
/// ([`Checker::members_beside_reads`]); past them the context is of its type.
const PARTS_OF_A_LEFT_OPERAND: usize = 4096;

/// The value type of an index signature, of keys of the type `key`, that is
/// wider than TypeScript's.
#[derive(Debug, Clone, Copy)]
pub(super) struct WiderValue {
    pub(super) key: TypeId,
    pub(super) read: TypeId,
    /// TypeScript's.
    pub(super) written: TypeId,
}

/// The types of a read by a key, where no test narrows it.
#[derive(Debug, Clone, Copy)]
pub(super) struct WiderRead {
    pub(super) ty: TypeId,
    /// TypeScript's, which is what a key writes there.
    pub(super) written: TypeId,
}

/// What the target of a write by a key holds, more than what TypeScript writes
/// there.
#[derive(Debug, Clone, Copy)]
pub(super) struct HeldAtTarget {
    pub(super) ty: TypeId,
    /// Whether what a key read of such a value gives may be written there.
    pub(super) takes_reads: bool,
    /// A member whose texts are not every text, where a `+=` writes the target.
    pub(super) beside_text: Option<TypeId>,
}

/// A read by a key in a generic function.
#[derive(Debug, Clone, Copy)]
struct ReadInGeneric {
    node: Node,
    /// What TypeScript reads there: the signature's.
    value: TypeId,
}

/// Object types, by what declares each (a type that is widened is another
/// one of the same object), or by itself.
#[derive(Debug, Default)]
struct AddedObjects {
    symbols: FxHashSet<SymbolId>,
    types: FxHashSet<TypeId>,
    /// The classes of a `this` that a read is of: a call that gives the read has
    /// the instance's own class for it, or one below it (I-2698).
    classes: FxHashSet<TypeId>,
    /// What a test left of a read, where it left such objects alone.
    left: FxHashSet<TypeId>,
    /// What a read has for a function that returns the read
    /// (`Checker::function_of_a_cycle`).
    function: Option<TypeId>,
}

/// The parts of types that say how a key reads the value of `Object.assign`,
/// and what the reads ask of the program.
#[derive(Debug, Default)]
pub(crate) struct ReadByKeys {
    /// Whether every read is TypeScript's (`Checker::read_as_typescript`).
    pub(super) is_typescripts: bool,
    /// Whether a signature of a value is wider than TypeScript's
    /// (`Checker::mark_of_writes`).
    has_wider_signature: bool,
    /// The part that says that keys read a value so
    /// (`Checker::mark_of_keys`), once a call has it.
    pub(super) mark: Option<TypeId>,
    /// By the part of a read in a generic function, the read, and the reverse
    /// (`Checker::values_named_by`).
    reads: FxHashMap<TypeId, ReadInGeneric>,
    marks_of_reads: FxHashMap<Node, TypeId>,
    /// The objects that a read is of beside what TypeScript has it of
    /// (`Checker::note_members_read`).
    added: AddedObjects,
    /// By an element access that reads a value by a key.
    pub(super) read: FxHashMap<Node, WiderRead>,
    /// By one that writes a value which holds more than TypeScript's
    /// signature says.
    pub(super) written: FxHashMap<Node, HeldAtTarget>,
    /// By a type, that of the same members of which each signature is what a
    /// key writes (`Checker::type_as_written`).
    pub(super) as_written: FxHashMap<TypeId, TypeId>,
    /// By a variable that a write by a key asks about, the accesses of its value
    /// by a text of a key, where nothing reads it by its signature
    /// (`Checker::is_read_by_keys_alone`).
    pub(super) read_by_keys_alone: FxHashMap<SymbolId, Option<Rc<FxHashSet<Node>>>>,
    /// How often the type of a name was not asked for, as it may be what is being
    /// inferred, or what a call tells of its arguments, before its check: what
    /// that decides may be another later.
    pub(super) not_asked: usize,
    /// The variables whose value a write by a key was not told to be read by keys
    /// alone, for a type that could not be asked for.
    pub(super) names_not_told: FxIndexSet<SymbolId>,
    /// What a check of the program before this one told of its values
    /// (`Checker::take_told_values`).
    pub(super) told_before: Option<ToldValues>,
    /// The functions whose type predicates are being inferred: each has none till
    /// then (`Checker::hook_predicate_from_body`).
    pub(super) guards_in_progress: Vec<Node>,
    pub(super) texts: TextsOfKeys,
    /// By a function that returns such a value, what its one `return` gives
    /// (`Checker::returned_alone`).
    pub(super) returned_alone: FxHashMap<Node, Option<Node>>,
    /// By a member's name, the functions of the program that are one
    /// (`Checker::members_named`).
    pub(super) members_named: FxHashMap<Name, Option<MembersNamed>>,
    /// The names of the members that the library declares
    /// (`Checker::library_members`).
    pub(super) library_members: Option<Rc<FxHashSet<Name>>>,
    /// The variables of a written type that nothing narrows, of those that are
    /// the key of a value of `read_by_keys_alone`.
    pub(super) never_narrowed: FxHashSet<SymbolId>,
    pub(super) inferred: InferredFrom,
}

impl Checker<'_> {
    /// Has the checker, before it checks anything, type each read by a key as
    /// TypeScript does: what it reports is TypeScript's error (D-1626).
    pub(crate) fn read_as_typescript(&mut self) {
        self.typed_facts.object_assign.is_typescripts = true;
    }

    /// Whether the check typed a read or a write by a key otherwise than
    /// TypeScript does, so that TypeScript may have errors that it has not.
    #[must_use]
    pub fn reads_more_than_typescript(&self) -> bool {
        let known = &self.typed_facts.object_assign;
        known.has_wider_signature
            || !known.reads.is_empty()
            || !known.written.is_empty()
            || known.read.values().any(|read| read.ty != read.written)
    }

    /// The positions of the sources of the call of `Object.assign` resolved to
    /// `signature` that have an index signature whose key may name a member of
    /// another argument (rows `object-assign-instance-source`, O-217, I-1736,
    /// and `object-assign-record-source`, O-596). No member's type is asked
    /// for: it may be one that is being inferred from the call.
    pub(super) fn sources_read_by_keys(&mut self, signature: SignatureId) -> Vec<usize> {
        if self.typed_facts.object_assign.is_typescripts {
            return Vec::new();
        }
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
        self.typed_facts.object_assign.has_wider_signature = true;
        let mark = self.mark_of_keys();
        let record = self.prelude_alias("Record", 2)?;
        let types = self.create_tuple_type(&[mark, value.key, value.read, value.written]);
        let never = self.never_type;
        Some(self.get_type_alias_instantiation(record, &[never, types], None))
    }

    /// What `part` says, where it is [`Self::mark_of_writes`]'s.
    pub(super) fn written_beside(&mut self, part: TypeId) -> Option<WiderValue> {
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
            self.marked_as_copied(&[value], copied)
        } else {
            copied
        }
    }

    /// The type `copied` of a copy of values of the types `values`, of which
    /// one at least is an `Object.assign`'s, with the parts that say how a key
    /// reads it, and what a key writes where a signature of it is wider than
    /// TypeScript's, which has it of those of the values.
    fn marked_as_copied(&mut self, values: &[TypeId], copied: TypeId) -> TypeId {
        let mut marks = vec![self.mark_of_keys()];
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
        Some(self.marked_as_copied(&values, copied))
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

    /// Notes that what is told now may be told otherwise once a type is known.
    pub(super) const fn note_not_asked(&mut self) {
        let not_asked = &mut self.typed_facts.object_assign.not_asked;
        *not_asked = not_asked.saturating_add(1);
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
            let written = self.written_by_key(object, key, value);
            if access_node.is_some() {
                let held = if written == value {
                    let held = self.values_of_assign(object);
                    self.held_beside_a_record(access_node, &held, (key, value))
                } else {
                    let mut members = Vec::new();
                    if is_target_of_a_sum(self.ast, access_node) {
                        for held in self.values_of_assign(object) {
                            members.extend(self.members_a_key_names(
                                held,
                                key,
                                (access_node, value),
                            ));
                        }
                    }
                    Some(HeldAtTarget {
                        ty: value,
                        takes_reads: true,
                        beside_text: self.member_beside_a_text(access_node, &members),
                    })
                };
                // (What was not told where a type was inferred may be told now.)
                let known = &mut self.typed_facts.object_assign.written;
                match held {
                    Some(held) => known.insert(access_node, held),
                    None => known.remove(&access_node),
                };
            }
            return written;
        }
        if access_node.is_nil() || access_node.kind(self.ast) == SyntaxKind::IndexedAccessType {
            return value;
        }
        let mut values = vec![value];
        let held = self.values_of_assign(object);
        let is_assigns = !held.is_empty();
        let written = self.written_by_key(object, key, value);
        // (What a key wrote there may be any that a `string` reads.)
        let key = if is_assigns && written == value && self.is_read_of_a_write(access_node, object)
        {
            self.string_type
        } else {
            key
        };
        for held in held {
            values.extend(self.members_a_key_names(held, key, (access_node, value)));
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
            for part in self.parts_of(held) {
                // (`this` is read by its class's members, above: what a class
                // below declares more is not told.)
                if self.is_generic_object_type(part) && !self.is_this_type_parameter(part) {
                    values.push(self.values_named_by(part, key, (access_node, value)));
                }
            }
        }
        let read = if values.len() == 1 {
            value
        } else {
            self.get_union_type(&values)
        };
        if is_assigns || written != value {
            let types = WiderRead { ty: read, written };
            let known = &mut self.typed_facts.object_assign.read;
            known.insert(access_node, types);
        }
        read
    }

    /// The type of each member of the intersection `held` that a key of the
    /// type `key` may name at `read`, where TypeScript reads `value`, as
    /// TypeScript has it of the parts that declare it. (Not of one whose type
    /// may not be asked for here, as the read may be what it is inferred from
    /// ([`Self::may_be_asked`]): TypeScript, which does not ask, finds no cycle.
    /// Nor of a function that may return the read, where it may be called:
    /// [`Self::without_functions_of`].)
    fn members_a_key_names(
        &mut self,
        held: TypeId,
        key: TypeId,
        (read, value): (Node, TypeId),
    ) -> Vec<TypeId> {
        let is_called = self.is_callable(value);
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
                    let mut member = self.get_type_of_symbol(property);
                    let instead = self.function_of_a_cycle(is_called);
                    member = self.without_functions_of(member, read, instead);
                    let name = self.sym(property).name;
                    found.entry(name).or_default().push(member);
                }
            }
        }
        let mut values = Vec::with_capacity(found.len());
        for (_, types) in found {
            let member = self.get_intersection_type(&types);
            let member = self.get_type_with_facts(member, TypeFacts::NE_UNDEFINED);
            self.note_members_read(member);
            values.push(member);
        }
        values
    }

    /// Whether a value of the type `t` may be called.
    fn is_callable(&mut self, t: TypeId) -> bool {
        self.members_of(t).into_iter().any(|member| {
            let kinds = [SignatureKind::CALL, SignatureKind::CONSTRUCT];
            let kinds = kinds.into_iter();
            let mut kinds = kinds.map(|kind| self.get_signatures_of_type(member, kind));
            kinds.any(|signatures| !signatures.is_empty())
        })
    }

    /// Notes the object types of `t`, the type of a member that a key may name
    /// where TypeScript has it of the signature alone, as those a read adds
    /// ([`Self::is_added_by_a_read`]).
    pub(super) fn note_members_read(&mut self, t: TypeId) {
        // (A variable that is given the read is of the widened type.)
        let mut members = self.members_of(t);
        let widened = self.get_widened_type(t);
        if widened != t {
            members.extend(self.members_of(widened));
        }
        for member in members {
            let data = self.ty(member);
            let (flags, symbol) = (data.flags, data.symbol);
            let is_named = data.object_flags.intersects(ObjectFlags::REFERENCE);
            // (`this` too, whose class's members a comparison asks for.)
            let is_this = self.is_this_type_parameter(member);
            if is_this && symbol.is_some() {
                let class = self.get_declared_type_of_symbol(symbol);
                self.typed_facts.object_assign.added.classes.insert(class);
            }
            if flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION) || is_this {
                let added = &mut self.typed_facts.object_assign.added;
                if symbol.is_some() && !is_named && !is_this {
                    added.symbols.insert(symbol);
                } else {
                    added.types.insert(member);
                }
            }
        }
    }

    /// Whether the object type `t`, no union, is one that a read by a key is of
    /// where TypeScript has it of the signature alone.
    fn is_added_by_a_read(&mut self, t: TypeId) -> bool {
        let added = &self.typed_facts.object_assign.added;
        let symbol = self.ty(t).symbol;
        added.types.contains(&t)
            || symbol.is_some()
                && added.symbols.contains(&symbol)
                && !self.is_this_type_parameter(t)
            || self.is_of_a_class_read(t)
    }

    /// Whether `t` is an instance's type of a class of [`AddedObjects::classes`]
    /// or of one below it, or the `this` of one, by the bases that are known:
    /// none is asked for, as it may be what is being resolved.
    fn is_of_a_class_read(&mut self, t: TypeId) -> bool {
        if self.typed_facts.object_assign.added.classes.is_empty() {
            return false;
        }
        let of = if self.is_this_type_parameter(t) {
            let class = self.ty(t).symbol;
            self.get_declared_type_of_symbol(class)
        } else {
            t
        };
        let classes = &self.typed_facts.object_assign.added.classes;
        let mut seen = FxHashSet::default();
        let mut pending = vec![of];
        while let Some(part) = pending.pop() {
            let class = self.get_target_type(part);
            if classes.contains(&class) {
                return true;
            }
            if seen.insert(class)
                && let Some(bases) = self.ty(class).resolved_base_types()
            {
                pending.extend(bases.iter());
            }
        }
        false
    }

    /// What a read has for a member that is a function that returns the read,
    /// whose type would hold the read's: `{}`, one of its own, which every
    /// function is, and which TypeScript, that has nothing there, does not have
    /// called. None where what TypeScript reads may be called (`is_called`).
    fn function_of_a_cycle(&mut self, is_called: bool) -> TypeId {
        if is_called {
            return self.never_type;
        }
        if let Some(known) = self.typed_facts.object_assign.added.function {
            return known;
        }
        let members = self.symbols.new_table();
        let function = self.new_anonymous_type(SymbolId::NIL, members, &[], &[], &[]);
        self.typed_facts.object_assign.added.function = Some(function);
        function
    }

    /// The type `member` of a member, with `instead` for a function that may
    /// return what `read` reads, where its return type is not written: to call
    /// the read value, as TypeScript has it, would ask for that type while it is
    /// inferred, a cycle that TypeScript has not (I-2284), and to write it out
    /// is to write the read's type in itself.
    fn without_functions_of(&mut self, member: TypeId, read: Node, instead: TypeId) -> TypeId {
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
                instead
            } else {
                part
            }
        })
    }

    /// Notes that a test left the type `ty` of a name or a read of the type
    /// `declared`: where TypeScript has a `never`, as of a read by a key of
    /// which no member that TypeScript has is left.
    pub(crate) fn hook_left_of_a_read(&mut self, ty: TypeId, declared: TypeId) {
        let added = &self.typed_facts.object_assign.added;
        if ty == declared || added.symbols.is_empty() && added.types.is_empty() {
            return;
        }
        let is_added = |c: &mut Self, t: TypeId| {
            let members = c.members_of(t);
            members
                .into_iter()
                .all(|member| c.is_added_by_a_read(member))
        };
        if is_added(self, ty) && !is_added(self, declared) {
            self.typed_facts.object_assign.added.left.insert(ty);
        }
    }

    /// Reduces `members`, those of the union of `types`, by their subtypes as
    /// TypeScript does, but for those that a read by a key adds and that hold a
    /// function whose type is inferred: TypeScript, which has none of them
    /// there, asks for no such type, which may be the one being inferred
    /// (I-2403). `None` where there is none, else whether the rest was reduced.
    ///
    /// A read's type is a union of such a member and of what TypeScript reads,
    /// or what a test left of one; a member of another of `types` is
    /// TypeScript's too.
    pub(crate) fn hook_reduce_apart(
        &mut self,
        types: &[TypeId],
        members: &mut TypeSet,
        has_object_types: bool,
    ) -> Option<bool> {
        let added = &self.typed_facts.object_assign.added;
        if added.symbols.is_empty() && added.types.is_empty() {
            return None;
        }
        let mut apart = FxHashSet::default();
        let mut others = FxHashSet::default();
        for &t in types {
            let (added, own): (Vec<TypeId>, Vec<TypeId>) = self
                .members_of(t)
                .into_iter()
                .partition(|&member| self.is_added_by_a_read(member));
            let is_left = self.typed_facts.object_assign.added.left.contains(&t);
            // (A read has a value of TypeScript's type too: an `undefined`
            // beside the member is of a type that is written so.)
            let is_read = own
                .iter()
                .any(|&member| !self.ty(member).flags.intersects(TypeFlags::NULLABLE));
            if !is_read && !is_left {
                others.extend(added);
            } else {
                apart.extend(added);
            }
        }
        apart.retain(|&member| !others.contains(&member) && !self.is_written_apart(member));
        if apart.is_empty() {
            return None;
        }
        let mut rest: TypeSet = members.iter().copied().collect();
        rest.retain(|member| !apart.contains(member));
        let is_reduced = self.remove_subtypes(&mut rest, has_object_types);
        apart.extend(rest);
        members.retain(|member| apart.contains(member));
        Some(is_reduced)
    }

    /// Whether the object type `t` is one that a read by a key adds and that
    /// holds a function whose type is inferred, and names no type parameter of
    /// `context`: what a generic call infers from the read asks for none of its
    /// members (I-2698), as TypeScript has none of it there.
    pub(crate) fn is_apart_from_inference(
        &mut self,
        t: TypeId,
        context: InferenceContextId,
    ) -> bool {
        let added = &self.typed_facts.object_assign.added;
        !(added.symbols.is_empty() && added.types.is_empty())
            && self.is_added_by_a_read(t)
            && !self.is_written_apart(t)
            && !self.may_name_a_parameter_of(t, context)
    }

    /// Whether the type `t` may name a type parameter of `context`, which is then
    /// inferred from the same type: the parameter `l: List<T>` of a recursive call
    /// `wrap(l)`. An object's type names those of what its declaration is within.
    fn may_name_a_parameter_of(&mut self, t: TypeId, context: InferenceContextId) -> bool {
        let ast = self.ast;
        let inferences = &self.inference_context(context).inferences;
        let parameters: Vec<TypeId> = inferences.iter().map(|one| one.type_parameter).collect();
        let mut around = Vec::new();
        for &parameter in &parameters {
            let symbol = self.ty(parameter).symbol;
            if symbol.is_nil() {
                return true;
            }
            let declarations = self.sym(symbol).declarations.iter();
            around.extend(declarations.map(|declaration| declaration.parent(ast)));
        }
        let mut seen = FxHashSet::default();
        let mut pending = vec![t];
        while let Some(part) = pending.pop() {
            if !seen.insert(part) {
                continue;
            }
            if parameters.contains(&part) || seen.len() > PARTS_OF_A_RETURN {
                return true;
            }
            let data = self.ty(part);
            let (flags, of, symbol) = (data.flags, data.object_flags, data.symbol);
            if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(data.types());
                continue;
            }
            let is_this = self.is_this_type_parameter(part);
            if !is_this && !flags.intersects(TypeFlags::OBJECT) {
                if flags.intersects(TypeFlags::INSTANTIABLE)
                    && !flags.intersects(TypeFlags::TYPE_PARAMETER)
                {
                    return true;
                }
                continue;
            }
            let is_reference = of.intersects(ObjectFlags::REFERENCE);
            let is_within = symbol.is_nil()
                || self.sym(symbol).declarations.iter().any(|&made| {
                    let mut around = around.iter();
                    around.any(|around| around.contains(ast, made))
                });
            if is_within && !self.is_tuple_type(part)
                || of.intersects(ObjectFlags::INSTANTIATED) && !is_reference
            {
                return true;
            }
            if is_reference {
                pending.extend(self.get_type_arguments(part).iter());
            }
        }
        false
    }

    /// The type `t` of `left`, the left operand of `??` or `||`, as the context
    /// of the right one: without the members that a read by a key in it adds and
    /// that hold a function whose type is inferred, which TypeScript does not
    /// have there, and which may be the one being inferred (I-2403).
    pub(crate) fn hook_context_of_a_read(&mut self, left: Node, t: TypeId) -> TypeId {
        let added = &self.typed_facts.object_assign.added;
        // (What the lowering asks for once the check is over is what the operand
        // is used as, and is inferred from nothing.)
        let is_over = self.typed_facts.check_over;
        if is_over || added.symbols.is_empty() && added.types.is_empty() {
            return t;
        }
        let Some(written) = self.members_beside_reads(left) else {
            return t;
        };
        let members = self.members_of(t);
        let mut own = Vec::with_capacity(members.len());
        for &member in &members {
            if !self.is_added_by_a_read(member)
                || written.contains(&member)
                || self.is_written_apart(member)
            {
                own.push(member);
            }
        }
        if own.is_empty() || own.len() == members.len() {
            t
        } else {
            self.get_union_type(&own)
        }
    }

    /// The members that TypeScript has of the type of `node`, a read by a key, a
    /// choice of such and of other values, or what holds or gives one. `None`
    /// where no part of it is a read, or the type of a part is not known yet:
    /// none is checked again for it, as a part may ask for its own context,
    /// which asks for each part before it.
    fn members_beside_reads(&mut self, node: Node) -> Option<FxHashSet<TypeId>> {
        let ast = self.ast;
        let mut found = FxHashSet::default();
        let mut has_read = false;
        let mut seen = FxHashSet::default();
        // An explicit stack: a source nests as deep as the parser allows. Each
        // with whether `node` is of its type, and not of one that it holds.
        let mut pending = vec![(node, true)];
        while let Some((part, is_whole)) = pending.pop() {
            let part = skip_parentheses(ast, part);
            if !seen.insert(part) {
                continue;
            }
            if seen.len() > PARTS_OF_A_LEFT_OPERAND {
                return None;
            }
            match part.kind(ast) {
                SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::AwaitExpression
                | SyntaxKind::SpreadElement => {
                    pending.push((part.expression(ast), is_whole));
                    continue;
                }
                SyntaxKind::ConditionalExpression => {
                    let sides = [part.when_true(ast), part.when_false(ast)];
                    pending.extend(sides.map(|side| (side, is_whole)));
                    continue;
                }
                SyntaxKind::BinaryExpression => {
                    let operator = part.operator_token(ast).kind(ast);
                    if is_logical_or_coalescing_binary_operator(operator) {
                        let sides = [part.left(ast), part.right(ast)];
                        pending.extend(sides.map(|side| (side, is_whole)));
                        continue;
                    }
                    if matches!(operator, SyntaxKind::CommaToken | SyntaxKind::EqualsToken) {
                        pending.push((part.right(ast), is_whole));
                        continue;
                    }
                }
                _ => {}
            }
            let initializer = match part.kind(ast) {
                SyntaxKind::Identifier => self
                    .initializer_of_inferred(part)
                    .filter(|&(_, is_own)| is_own)
                    .map(|(value, _)| skip_parentheses(ast, value)),
                _ => None,
            };
            let read = initializer.unwrap_or(part);
            let read = self.typed_facts.object_assign.read.get(&read).copied();
            if let Some(read) = read {
                has_read = true;
                found.extend(self.members_of(read.written));
                continue;
            }
            let is_made = initializer.is_some()
                || matches!(
                    part.kind(ast),
                    SyntaxKind::CallExpression
                        | SyntaxKind::NewExpression
                        | SyntaxKind::ArrayLiteralExpression
                        | SyntaxKind::ObjectLiteralExpression
                        | SyntaxKind::PropertyAccessExpression
                        | SyntaxKind::ElementAccessExpression
                );
            if is_made && self.may_hold_a_read(&[part]) {
                has_read = true;
                let parts = match initializer {
                    Some(value) => vec![value],
                    None => self.parts_of_a_value(part),
                };
                pending.extend(parts.into_iter().map(|part| (part, false)));
                continue;
            }
            let ty = if part.kind(ast) == SyntaxKind::Identifier {
                Some(self.get_type_of_expression(part))
            } else {
                self.typed_facts.last_checked(part).map(|facts| facts.ty)
            };
            let Some(ty) = ty else {
                if is_whole {
                    return None;
                }
                continue;
            };
            // (`unknown` and `{}` are of the objects that the reads add too.)
            let data = self.ty(ty);
            let is_any = data.flags.intersects(TypeFlags::ANY_OR_UNKNOWN);
            let is_literal = data.object_flags.intersects(ObjectFlags::OBJECT_LITERAL);
            if is_any || !is_literal && self.is_empty_anonymous_object_type(ty) {
                return None;
            }
            let members = self.members_of(ty);
            if !is_whole {
                // (Of `[...xs, r[k]][0]`, an element of `xs` too.)
                for &member in &members {
                    if self
                        .ty(member)
                        .object_flags
                        .intersects(ObjectFlags::REFERENCE)
                    {
                        for argument in self.get_type_arguments(member).iter() {
                            found.extend(self.members_of(*argument));
                        }
                    }
                }
            }
            found.extend(members);
        }
        has_read.then_some(found)
    }

    /// The expressions that the type of `node`, a literal, a call or an access,
    /// is inferred from, where it is from any.
    fn parts_of_a_value(&mut self, node: Node) -> Vec<Node> {
        let ast = self.ast;
        let mut parts = Vec::new();
        match node.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => parts.extend(node.elements(ast).iter()),
            SyntaxKind::ObjectLiteralExpression => {
                for property in node.properties(ast).iter() {
                    match property.kind(ast) {
                        SyntaxKind::PropertyAssignment => parts.push(property.initializer(ast)),
                        SyntaxKind::ShorthandPropertyAssignment => parts.push(property.name(ast)),
                        SyntaxKind::SpreadAssignment => parts.push(property.expression(ast)),
                        _ => {}
                    }
                }
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                parts.push(node.expression(ast));
            }
            _ => {
                parts.extend(node.arguments(ast).iter());
                let callee = skip_parentheses(ast, node.expression(ast));
                if matches!(
                    callee.kind(ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                ) {
                    parts.push(callee.expression(ast));
                }
                let declaration = self
                    .recorded_signature(node)
                    .map_or(Node::NIL, |signature| self.sig(signature).declaration);
                parts.extend(returned_by(ast, declaration));
            }
        }
        parts
    }

    /// The type `returned` inferred for what the function or the getter
    /// `declaration` returns, in which what a read by a key adds that holds the
    /// function itself is `{}`, which any value of it is: the function's type
    /// would else name itself, and the lowering has no form for such a type
    /// (I-2284). One that names itself in TypeScript too stays as it is.
    pub(crate) fn hook_returned_by_itself(
        &mut self,
        declaration: Node,
        returned: TypeId,
    ) -> TypeId {
        let known = &self.typed_facts.object_assign;
        if known.read.is_empty() && known.reads.is_empty() {
            return returned;
        }
        if !self.holds_function(returned, declaration) {
            return returned;
        }
        let known = &self.typed_facts.object_assign;
        let mut reads: Vec<Node> = known.read.keys().copied().collect();
        reads.extend(known.reads.values().map(|read| read.node));
        let is_read = reads
            .into_iter()
            .any(|read| self.may_return_what_is_read(declaration, read));
        if !is_read {
            return returned;
        }
        let mut cut = CutOfFunction::new(declaration);
        let cut = self.cut_of_function(returned, &mut cut, CUTS_IN_ANOTHER);
        if get_function_flags(self.ast, declaration) != FunctionFlags::NORMAL {
            return cut;
        }
        // (One that holds the function by a type that the cut does not go into.)
        self.map_type(cut, &mut |c: &mut Checker, part: TypeId| {
            if c.holds_function(part, declaration) {
                c.empty_type_literal_type
            } else {
                part
            }
        })
    }

    /// The type `t` with `{}` for each part that a read by a key adds
    /// ([`Self::is_added_by_a_read`]) and that holds the function of `cut`, or
    /// one whose own type is inferred from its: in an object that a literal
    /// makes and in what a type is of, `depth` deep. (Of functions that each
    /// return a read of all, each type would else write out every other's.)
    fn cut_of_function(&mut self, t: TypeId, cut: &mut CutOfFunction, depth: usize) -> TypeId {
        if let Some(&known) = cut.known.get(&t) {
            return known;
        }
        let Some(deeper) = depth.checked_sub(1) else {
            return t;
        };
        let of_parts = self.map_type(t, &mut |c: &mut Checker, part: TypeId| {
            if let Some(&known) = cut.known.get(&part) {
                return known;
            }
            let of_part = c.cut_of_member(part, cut, deeper);
            cut.known.insert(part, of_part);
            of_part
        });
        cut.known.insert(t, of_parts);
        of_parts
    }

    /// [`Self::cut_of_function`], of a type that is no union.
    fn cut_of_member(&mut self, part: TypeId, cut: &mut CutOfFunction, deeper: usize) -> TypeId {
        if self.is_added_by_a_read(part) {
            return if self.holds_one_of(part, cut) {
                self.empty_type_literal_type
            } else {
                part
            };
        }
        if !self.holds_one_of(part, cut) {
            return part;
        }
        let data = self.ty(part);
        let (flags, symbol) = (data.object_flags, data.symbol);
        if flags.intersects(ObjectFlags::REFERENCE) {
            let arguments = self.get_type_arguments(part);
            let of_arguments: Vec<TypeId> = arguments
                .iter()
                .map(|&argument| self.cut_of_function(argument, cut, deeper))
                .collect();
            if of_arguments.as_slice() == arguments.as_ref() {
                return part;
            }
            let target = self.get_target_type(part);
            return self.create_type_reference(target, &of_arguments);
        }
        let is_literals = symbol.is_some()
            && self
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::OBJECT_LITERAL)
            && !flags.intersects(ObjectFlags::MAPPED);
        if !is_literals {
            return part;
        }
        let members = self.symbols.new_table();
        for property in self.get_properties_of_type(part) {
            let of_property = self.get_type_of_symbol(property);
            let of_cut = self.cut_of_function(of_property, cut, deeper);
            let kept = if of_cut == of_property {
                property
            } else {
                self.create_symbol_with_type(property, of_cut)
            };
            let name = self.sym(property).name;
            self.symbols.set(members, &name, kept);
        }
        let infos = self.get_index_infos_of_type(part);
        self.new_anonymous_type(symbol, members, &[], &[], &infos)
    }

    /// Whether a value of the type `t` holds the function or the getter
    /// `declaration`, by the types that are known: a class or an interface is
    /// named, whatever its members are.
    fn holds_function(&mut self, t: TypeId, declaration: Node) -> bool {
        self.holds_function_where(t, &mut |_: &mut Self, held| held == declaration)
    }

    /// [`Self::holds_function`], of the function of `cut`, or of one that TypeScript
    /// infers from it.
    fn holds_one_of(&mut self, t: TypeId, cut: &mut CutOfFunction) -> bool {
        let declaration = cut.declaration;
        self.holds_function_where(t, &mut |c: &mut Self, held| {
            held == declaration
                || *cut
                    .of_a_cycle
                    .entry(held)
                    .or_insert_with(|| c.may_return_a_type_of(held, declaration))
        })
    }

    /// Whether a value of the type `t` holds a function or a getter whose
    /// declaration `is_one`.
    fn holds_function_where(
        &mut self,
        t: TypeId,
        is_one: &mut dyn FnMut(&mut Self, Node) -> bool,
    ) -> bool {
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
            // (What another type is at type arguments holds what that does, and
            // its members are not asked for.)
            if flags.intersects(ObjectFlags::INSTANTIATED)
                && !flags.intersects(ObjectFlags::MEMBERS_RESOLVED)
                && let Some(object) = data.data.as_object_type()
                && object.target.is_some()
            {
                pending.push(object.target);
                continue;
            }
            if !flags.intersects(ObjectFlags::ANONYMOUS | ObjectFlags::MAPPED)
                || !self.members_are_told(part) && !self.properties_are_told(part)
            {
                continue;
            }
            for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
                for &asked in self.get_signatures_of_type(part, kind).iter() {
                    let mut signature = self.sig(asked);
                    let held = signature.declaration;
                    if held.is_some() && is_one(self, held) {
                        return true;
                    }
                    signature = self.sig(asked);
                    // (A method of an instance is one of the class's, at the
                    // instance's `this`, which returns what that does.)
                    while signature.resolved_return_type.is_nil() && signature.target.is_some() {
                        signature = self.sig(signature.target);
                    }
                    pending.extend(some_type(signature.resolved_return_type));
                }
            }
            for property in self.get_properties_of_type(part) {
                for held in self.sym(property).declarations.to_vec() {
                    if held.kind(self.ast) == SyntaxKind::GetAccessor && is_one(self, held) {
                        return true;
                    }
                }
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
    /// ([`Self::hook_member_of_a_read`]).
    fn values_named_by(
        &mut self,
        part: TypeId,
        key: TypeId,
        (read, value): (Node, TypeId),
    ) -> TypeId {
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
            known
                .reads
                .insert(mark, ReadInGeneric { node: read, value });
            mark
        };
        let object = self.get_intersection_type(&[part, mark]);
        self.get_indexed_access_type(object, named)
    }

    /// The type of `property`, of the type `object`, in a read by a key in a
    /// generic function, at the type arguments that `object` has
    /// ([`Self::values_named_by`]), where it is not the property's own: none
    /// where the type may be one that is being inferred from the read, and
    /// without a function that returns it where the value may be called, as of
    /// [`Self::members_a_key_names`].
    pub(crate) fn hook_member_of_a_read(
        &mut self,
        object: TypeId,
        property: SymbolId,
    ) -> Option<TypeId> {
        if self.typed_facts.object_assign.reads.is_empty() {
            return None;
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
            return None;
        }
        if !self.may_be_asked(property) {
            return Some(self.never_type);
        }
        let member = self.get_type_of_symbol(property);
        self.note_members_read(member);
        let mut left = member;
        for read in reads {
            let is_called = self.is_callable(read.value);
            let instead = self.function_of_a_cycle(is_called);
            left = self.without_functions_of(left, read.node, instead);
        }
        (left != member).then_some(left)
    }

    /// The members of the type `t` that are values of an `Object.assign`,
    /// read by keys ([`Self::mark_of_keys`]), or copies of one.
    pub(super) fn values_of_assign(&mut self, t: TypeId) -> Vec<TypeId> {
        let mut found = self.members_of(t);
        found.retain(|&member| self.ty(member).flags.intersects(TypeFlags::INTERSECTION));
        if !found.is_empty() {
            let mark = self.typed_facts.object_assign.mark;
            found
                .retain(|&member| mark.is_some_and(|mark| self.ty(member).types().contains(&mark)));
        }
        found
    }

    /// Whether the type `member`, which a read adds, is one that may be compared
    /// with TypeScript's: nothing in it is inferred ([`Self::is_all_written`]).
    fn is_written_apart(&mut self, member: TypeId) -> bool {
        self.typed_facts.object_assign.added.function != Some(member) && self.is_all_written(member)
    }

    /// Whether no function whose return type is inferred is reached from a
    /// value of the type `t`, by what the program writes, of
    /// [`PARTS_OF_A_RETURN`] types at most: a value of a primitive type, or an
    /// object of such members, whose functions' types are written.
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

/// The function or the getter whose return type is cut, and what is known of the
/// types in it ([`Checker::cut_of_function`]).
#[derive(Debug)]
struct CutOfFunction {
    declaration: Node,
    known: FxHashMap<TypeId, TypeId>,
    /// By a function that is held, whether its type is inferred from the type
    /// of `declaration`.
    of_a_cycle: FxHashMap<Node, bool>,
}

impl CutOfFunction {
    fn new(declaration: Node) -> Self {
        Self {
            declaration,
            known: FxHashMap::default(),
            of_a_cycle: FxHashMap::default(),
        }
    }
}

/// The expressions that the function `declaration` returns, where it has a body
/// and its return type is not written.
fn returned_by(ast: &Ast, declaration: Node) -> Vec<Node> {
    if declaration.is_nil() || is_written(ast, declaration) {
        return Vec::new();
    }
    let body = declaration.body(ast);
    if body.is_nil() {
        return Vec::new();
    }
    if body.kind(ast) != SyntaxKind::Block {
        return vec![body];
    }
    let mut returned = Vec::new();
    for_each_return_statement(ast, body, |statement| {
        let expression = statement.expression(ast);
        if expression.is_some() {
            returned.push(expression);
        }
        false
    });
    returned
}

/// `t`, where there is one.
fn some_type(t: TypeId) -> Option<TypeId> {
    t.is_some().then_some(t)
}
