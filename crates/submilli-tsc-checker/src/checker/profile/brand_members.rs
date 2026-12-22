//! Row `brand-member` (the operator's O-135; PRF-027, D-987): the reads of
//! a branded primitive's phantom members.
//!
//! A brand is an intersection of a primitive and an object type
//! (`string & { __brand: "UserId" }`, [`Checker::is_brand`]): its values
//! are the primitive's, so a member of the object type that the primitive
//! has not (its apparent type declares no such property and no index
//! signature takes the key) is `undefined` in JavaScript, where TypeScript
//! gives it the type the object type states. In `submilli` mode a read of a
//! value has the type `undefined` for such a member; one whose stated type
//! holds `undefined` (`__brand?: "UserId"`) keeps it. Of a receiver of
//! several values (a union, a type parameter's), each value's part is its
//! own: `number | undefined` of `(string & { a: number }) | { a: number }`.
//!
//! The sites are the reads of a value: a property access; an indexed access
//! in an expression's position (an element access, an object pattern's
//! element; a key of a type parameter is read at its constraint); the type
//! the flow walk gives a pattern's target, and the discriminants the walk
//! narrows a union by, so that `x.k !== "a"` keeps a brand whose `k` is
//! stated `"a"` (and the pin's map of a large union by its key property,
//! which is of the stated types, is not asked). A type's own member (`UserId["__brand"]`,
//! `typeof id.__brand`, a conditional type's `infer`) is TypeScript's: a
//! brand is read from the type.
//!
//! An intersection with an array or a tuple is no brand: `Array.isArray`
//! makes one of each primitive a `string | readonly string[]` holds
//! (`string & any[]`), whose values are arrays, not the primitive's. Its
//! members keep TypeScript's types.
//!
//! What it does not own: a write through a brand (`member_rules.rs` of the
//! product crate, row `branded-primitive-object-view`) and a brand's
//! relation to an object type (`primitive_views`, the same row).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin; each call of its hooks in the pin's code is
//! marked and listed in `docs/interventions.md`; Go: none.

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

use rustc_hash::{FxHashMap, FxHashSet};

use super::RefusedNarrowing;
use super::primitive_views::BRANDED;
use crate::prelude::*;

/// The types that may be a brand, or a type variable's of one.
const MAY_BE_BRAND: TypeFlags =
    TypeFlags(TypeFlags::INTERSECTION.bits() | TypeFlags::INSTANTIABLE.bits());

/// The types of the reads asked so far, by the receiver's type and the
/// name, and by the receiver's and the key's: the type where a brand lacks
/// the member, `None` where the pin's holds. An answer is of the stated
/// types of the members, which the pin has asked for at each site before
/// the hook: one that is circular there is already the error's `any`, and
/// later asks give that same type.
#[derive(Default)]
pub(crate) struct BrandReads {
    members: FxHashMap<(TypeId, Name), Option<TypeId>>,
    /// (By the constraints, so that generic functions over one brand share
    /// an answer; and whether the key is a type parameter's.)
    elements: FxHashMap<(TypeId, TypeId, bool), Option<TypeId>>,
}

/// What a read names its member by.
enum Key {
    /// A property's name.
    Name(Name),
    /// A key of this type, which names no one property (a `number`, a
    /// template literal), read through an index signature.
    Index(TypeId),
}

impl Checker<'_> {
    /// Row `brand-member`: the type of a read of the property `name` of a
    /// value of `receiver`, where the pin's is `pin`; `pin` in `pin` mode
    /// and where no value of `receiver` is a brand that lacks the member.
    pub(crate) fn hook_brand_member(
        &mut self,
        receiver: TypeId,
        name: &Name,
        pin: TypeId,
    ) -> TypeId {
        self.brand_member(receiver, name).unwrap_or(pin)
    }

    /// The type of a read of the property `name` of a value of `receiver`
    /// where a brand among its values lacks it; `None` where the pin's type
    /// holds. Kept by receiver and name: a flow walk asks it at each test of
    /// a member of a large union.
    fn brand_member(&mut self, receiver: TypeId, name: &Name) -> Option<TypeId> {
        self.compiler_options.submilli_scope()?;
        if !self
            .ty(receiver)
            .flags
            .intersects(TypeFlags(TypeFlags::UNION.bits() | MAY_BE_BRAND.bits()))
        {
            return None;
        }
        let key = (receiver, name.clone());
        if let Some(&kept) = self.brand_reads.members.get(&key) {
            return kept;
        }
        let read = self
            .brand_values(receiver)
            .and_then(|values| self.brand_read(&values, &[Key::Name(name.clone())]));
        self.brand_reads.members.insert(key, read);
        read
    }

    /// Whether a brand of the union `t` lacks its key property `name`, so
    /// that the pin's map of the union's members by the stated types of
    /// that property does not say which a value is; never in `pin` mode.
    pub(crate) fn hook_phantom_key(&mut self, t: TypeId, name: &str) -> bool {
        let name = self.ast.names.intern(name);
        self.brand_member(t, &name).is_some()
    }

    /// Whether every value of `receiver` is a brand's that lacks the member
    /// `name`, whatever type states it, or nullish (an optional chain's):
    /// the read is `undefined`, and of no place (for the lowering).
    pub fn is_phantom_member(&mut self, receiver: TypeId, name: &str) -> bool {
        let key = Key::Name(self.ast.names.intern(name));
        self.brand_values(receiver).is_some_and(|values| {
            values.iter().all(|&value| {
                self.ty(value).flags.intersects(TypeFlags::NULLABLE)
                    || (self.is_phantom_brand(value) && !self.primitive_part_has(value, &key))
            })
        })
    }

    /// [`Checker::hook_brand_member`] of the property named `name`, for the
    /// lowering.
    pub fn brand_member_read(&mut self, receiver: TypeId, name: &str, pin: TypeId) -> TypeId {
        let name = self.ast.names.intern(name);
        self.hook_brand_member(receiver, &name, pin)
    }

    /// [`Checker::hook_brand_member`] of the property access `node`, a read
    /// (no assignment's target, no type query's name), noted for the hints.
    pub(crate) fn hook_brand_property_access(
        &mut self,
        node: Node,
        receiver: TypeId,
        name: Node,
        pin: TypeId,
    ) -> TypeId {
        if node.kind(self.ast) != SyntaxKind::PropertyAccessExpression
            || is_private_identifier(self.ast, name)
            || get_assignment_target_kind(self.ast, node) != AssignmentKind::NONE
        {
            return pin;
        }
        let read = self.hook_brand_member(receiver, &name.text_name(self.ast), pin);
        self.note_brand_read(node, read, pin);
        read
    }

    /// [`Checker::hook_brand_member`] of the indexed access of `receiver`
    /// by a key of the type `index`, where `flags` say that it reads a
    /// value (an element access, an object pattern's element; not a type's
    /// own `T[K]`, nor an assignment's target): the union of the reads of
    /// each value of the key, a type parameter's at its constraint. Noted
    /// for the hints at `node`, where it has one.
    pub(crate) fn hook_brand_element(
        &mut self,
        (receiver, index): (TypeId, TypeId),
        flags: AccessFlags,
        node: Node,
        pin: TypeId,
    ) -> TypeId {
        if !flags.intersects(AccessFlags::EXPRESSION_POSITION)
            || flags.intersects(AccessFlags::WRITING)
            || pin.is_nil()
            || self.is_error_type(pin)
        {
            return pin;
        }
        let read = self.brand_element(receiver, index).unwrap_or(pin);
        self.note_brand_read(node, read, pin);
        read
    }

    /// [`Checker::brand_member`] of the read by a key of the type `index`.
    /// Kept by receiver and key: the read is of each value by each key.
    fn brand_element(&mut self, receiver: TypeId, index: TypeId) -> Option<TypeId> {
        self.compiler_options.submilli_scope()?;
        // (Before the constraints, which every element access would ask for.)
        let values = self.brand_values(receiver)?;
        let generic = self.is_generic_index_type(index);
        let receiver = self.get_base_constraint_or_type(receiver);
        let index = self.get_base_constraint_or_type(index);
        let asked = (receiver, index, generic);
        if let Some(&kept) = self.brand_reads.elements.get(&asked) {
            return kept;
        }
        let keys = self.element_keys(receiver, index, generic);
        let read = {
            match keys.as_slice() {
                [Key::Name(name)] => self.brand_member(receiver, name),
                keys => self.brand_read(&values, keys),
            }
        };
        self.brand_reads.elements.insert(asked, read);
        read
    }

    /// The keys of a read of `receiver` by a key of the type `constraint`,
    /// a type parameter's where `generic` says so: one whose constraint names
    /// no member (`K extends keyof T`, whose own is `string | number |
    /// symbol`) may be any of the receiver's keys that it takes.
    fn element_keys(&mut self, receiver: TypeId, constraint: TypeId, generic: bool) -> Vec<Key> {
        let mut keys = Vec::new();
        let mut open = Vec::new();
        for key in self.constituents(constraint) {
            if !generic || self.is_type_usable_as_property_name(key) {
                keys.push(self.key_of(key));
            } else {
                open.push(key);
            }
        }
        if !open.is_empty() {
            let named = self.get_index_type(receiver);
            let taken = self.get_union_type(&open);
            for key in self.constituents(named) {
                if self.is_type_assignable_to(key, taken) {
                    keys.push(self.key_of(key));
                }
            }
        }
        keys
    }

    fn key_of(&mut self, key: TypeId) -> Key {
        if self.is_type_usable_as_property_name(key) {
            Key::Name(self.get_property_name_from_type_as_name(key))
        } else {
            Key::Index(key)
        }
    }

    fn note_brand_read(&mut self, node: Node, read: TypeId, pin: TypeId) {
        if read != pin && node.is_some() {
            self.refused_narrowings
                .insert(node, RefusedNarrowing::BrandMember);
        }
    }

    /// The members of the union `t`, or `t` alone.
    fn constituents(&self, t: TypeId) -> Vec<TypeId> {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::UNION) {
            ty.types_list().to_vec()
        } else {
            vec![t]
        }
    }

    /// The types of the values of `receiver` (a union's members, a type
    /// variable's at its constraint), in `submilli` mode, where one of them
    /// is a brand.
    fn brand_values(&mut self, receiver: TypeId) -> Option<Vec<TypeId>> {
        self.compiler_options.submilli_scope()?;
        let ty = self.ty(receiver);
        let may_hold = if ty.flags.intersects(TypeFlags::UNION) {
            ty.types_list()
                .iter()
                .any(|&member| self.ty(member).flags.intersects(MAY_BE_BRAND))
        } else {
            ty.flags.intersects(MAY_BE_BRAND)
        };
        if !may_hold {
            return None;
        }
        let constituents = self.constituents(receiver);
        let mut values = Vec::with_capacity(constituents.len());
        for member in constituents {
            if self.ty(member).flags.intersects(MAY_BE_BRAND) {
                let base = self.get_base_constraint_or_type(member);
                values.extend(self.constituents(base));
            } else {
                values.push(member);
            }
        }
        values
            .iter()
            .any(|&value| self.is_phantom_brand(value))
            .then_some(values)
    }

    /// Whether the values of `t` are a primitive's whose object part's
    /// members are phantom: a brand with no array or tuple among its parts,
    /// whose values are arrays.
    fn is_phantom_brand(&self, t: TypeId) -> bool {
        self.is_brand(t)
            && !self
                .ty(t)
                .types_list()
                .iter()
                .any(|&part| self.is_array_or_tuple_type(part))
    }

    /// The type of a read by `keys` of a value of one of `values`, where a
    /// brand among them lacks a member of the read whose stated type holds
    /// no `undefined`; `None` where none does (the pin's type holds).
    fn brand_read(&mut self, values: &[TypeId], keys: &[Key]) -> Option<TypeId> {
        const HOLDS_UNDEFINED: TypeFlags = TypeFlags(
            TypeFlags::ANY_OR_UNKNOWN.bits() | TypeFlags::VOID.bits() | TypeFlags::UNDEFINED.bits(),
        );
        let undefined = self.undefined_type;
        let mut lacked = false;
        let mut seen = FxHashSet::default();
        let mut read = Vec::new();
        for &value in values {
            let is_brand = self.is_phantom_brand(value);
            for key in keys {
                let Some(stated) = self.stated_member(value, key) else {
                    continue;
                };
                let lacks = is_brand
                    && !self.maybe_type_of_kind(stated, HOLDS_UNDEFINED)
                    && !self.primitive_part_has(value, key);
                lacked |= lacks;
                let part = if lacks { undefined } else { stated };
                if seen.insert(part) {
                    read.push(part);
                }
            }
        }
        lacked.then(|| self.get_union_type(&read))
    }

    /// The type TypeScript states for the member `key` of a value of `t`: a
    /// property's, or an index signature's.
    fn stated_member(&mut self, t: TypeId, key: &Key) -> Option<TypeId> {
        let apparent = self.get_reduced_apparent_type(t);
        if let Key::Name(name) = key {
            let property = self.get_type_of_property_of_type(apparent, name);
            if property.is_some() {
                return Some(property);
            }
        }
        let info = self.index_info_of(apparent, key);
        info.is_some().then(|| self.index_info(info).value_type)
    }

    /// Whether the primitive of the brand `brand` has the member `key`: its
    /// apparent type declares it, or has an index signature that takes it.
    fn primitive_part_has(&mut self, brand: TypeId, key: &Key) -> bool {
        self.ty(brand)
            .types_list()
            .iter()
            .filter(|&&part| self.ty(part).flags.intersects(BRANDED))
            .copied()
            .collect::<Vec<_>>()
            .into_iter()
            .any(|primitive| self.stated_member(primitive, key).is_some())
    }

    /// The index signature of `t` that takes `key`.
    fn index_info_of(&mut self, t: TypeId, key: &Key) -> IndexInfoId {
        match key {
            Key::Name(name) => {
                let text = self.ast.names.text(name).to_string();
                self.get_applicable_index_info_for_name(t, &text)
            }
            Key::Index(key) => self.get_applicable_index_info(t, *key),
        }
    }
}
