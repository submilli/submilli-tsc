//! The structural types as the contract writes them (INT-005): unions in
//! the canonical form (`Type::union`), arrays and tuples with their
//! read-only views, object types (fields, an index signature), function
//! types (optional and rest parameters, a type guard), template literal
//! types, and the intersections that normalize: of object types to one
//! object type, of a type parameter and an object type to the parameter's
//! refinement (operator review O-50).
//!
//! An object type's members are asked of the checker once per type
//! (`types`, the memo), and every part built counts to the type's limits.

use std::collections::BTreeMap;

use submilli_front_end::types::{TupleType, Variadic};
use submilli_front_end::{
    GenericParameters, IndexSignature, ObjectField, PredicateKind, PredicateSubject, Type,
    TypePredicate, split_index_signatures,
};

use super::script::Lowerer;
use super::types::{Cause, Lowered, NotLowered, Outside, TypeLimit, Walk};
use crate::prelude::{
    ElementFlags, IndexInfoId, MinArgumentCountFlags, ObjectFlags, SignatureId, SignatureKind,
    SymbolFlags, SymbolId, TypeData, TypeFlags, TypeId, TypePredicateId, TypePredicateKind,
};
use crate::sources::{literal_text, text_of};

/// The predicate of a signature as the checker reads it.
#[derive(Clone, Copy)]
pub(super) enum SignaturePredicate {
    /// The signature has none.
    Absent,
    /// `x is T`, `asserts x is T` or `asserts x` (which asserts no type:
    /// `asserted` is none), of the parameter at `parameter_index`.
    OfParameter {
        kind: PredicateKind,
        parameter_index: u32,
        asserted: Option<TypeId>,
    },
    /// `this is T`, `asserts this is T` or `asserts this`, of the
    /// receiver, which TypeScript takes on any function or method: the
    /// contract's `PredicateSubject::This` (CD-037), which a consumer of a
    /// package's declaration narrows its receiver by; the back end reads
    /// no predicate (D-751, revising D-357, where the tree wrote none).
    OfThis {
        kind: PredicateKind,
        asserted: Option<TypeId>,
    },
    /// A predicate of a parameter that names none (the pin's error,
    /// TS1225, which covers it), or (a defence) a
    /// guard that asserts no type: no form in the contract either.
    Malformed,
}

/// How many intersections with a generic mapped type the written form of one
/// may hold, itself one: an alias applied twice in each of many nested
/// aliases (`type L1<T> = Readonly<L0<T>> & Partial<L0<T>>`) doubles them at
/// each, where TypeScript shares each type.
const MAX_MAPPED_PARTS: u32 = 64;

/// How many types deep the written form of such an intersection may nest: a
/// mapped type applied to its own members (`{ [K in keyof T]: D<T[K]> }`)
/// has no end.
const MAX_MAPPED_DEPTH: u32 = 64;

/// How many types the written form of such an intersection may hold, each
/// place counted: an alias of an alias of few characters names more than any
/// program holds.
const MAX_MAPPED_TYPES: u32 = 1 << 12;

/// What the written form of a type holds (`Lowerer::mapped_parts`).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct MappedParts {
    /// Its intersections with a generic mapped type.
    count: u32,
    /// The types it nests, itself the first.
    height: u32,
    /// The types it holds, each place counted.
    types: u32,
}

/// Why a type's written form is not counted: it has no end, or is too large
/// to tell.
#[derive(Clone, Copy, Debug)]
pub(super) struct Endless;

impl Lowerer<'_, '_> {
    /// A union: its members in the contract's canonical form, which folds
    /// `true | false` to `boolean` and an enum's members to the enum.
    pub(super) fn lower_union_type(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        let TypeData::Union(union) = &self.checker.ty(t).data else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        // A union the checker flattened from one that names an alias of a
        // union (`A | null`, and the `undefined` of an optional member
        // added to one): the members as the source wrote them, the alias
        // among them, so that this union met again inside the alias's
        // body (`type A = { b: A | null } | string`) ends at the alias's
        // back-edge, where the flattened union has no alias to end at.
        let origin = union.origin;
        if let Some(written) = self.written_union_members(t, origin) {
            let members = self.lower_types_within(&written, depth.saturating_add(1), walk)?;
            return Ok(Type::union(members));
        }
        let TypeData::Union(union) = &self.checker.ty(t).data else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        // A unique symbol among the members is the internal file's (the
        // key of a collection's iteration protocol in `keyof string[]`):
        // no value of a program is one (STC0027), so the union is of the
        // other members, as an object type has no field keyed by one.
        let members: Vec<TypeId> = union
            .union_or_intersection
            .types
            .iter()
            .copied()
            .filter(|member| {
                !self
                    .checker
                    .ty(*member)
                    .flags
                    .intersects(TypeFlags::UNIQUE_ES_SYMBOL)
            })
            .collect();
        if members.is_empty() {
            return Err(Outside::Unexpressed(Cause::Symbol).into());
        }
        let below = depth.saturating_add(1);
        let members = self.lower_types_within(&members, below, walk)?;
        Ok(Type::union(members))
    }

    /// The members of the union `t` as [`Self::lower_union_type`] lowers
    /// them, an alias of a union the source wrote there among them; `None`
    /// for another type.
    pub(super) fn members_of_union(&self, t: TypeId) -> Option<Vec<TypeId>> {
        let TypeData::Union(union) = &self.checker.ty(t).data else {
            return None;
        };
        Some(
            self.written_union_members(t, union.origin)
                .unwrap_or_else(|| union.union_or_intersection.types.to_vec()),
        )
    }

    /// The members of the union `origin` that the checker flattened into
    /// `t`, where one of them is an alias of a union: what the source
    /// wrote. `None` for a union of no such origin.
    pub(super) fn written_union_members(&self, t: TypeId, origin: TypeId) -> Option<Vec<TypeId>> {
        if origin.is_nil() || origin == t {
            return None;
        }
        let TypeData::Union(written) = &self.checker.ty(origin).data else {
            return None;
        };
        let members: Vec<TypeId> = written.union_or_intersection.types.to_vec();
        let names_an_aliased_union = members.iter().any(|member| {
            let ty = self.checker.ty(*member);
            ty.alias.is_some() && ty.flags.intersects(TypeFlags::UNION)
        });
        names_an_aliased_union.then_some(members)
    }

    /// An intersection that normalizes: of object types whose members are
    /// known, the object type of their members (so is one the tree writes no
    /// generic mapped part of, [`Self::is_mapped_intersection`]); of one type
    /// parameter and one object type, the parameter's refinement by it (`T &
    /// {}`). Any other is the contract's intersection of its members
    /// (CD-004).
    pub(super) fn lower_intersection_type(
        &mut self,
        t: TypeId,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let TypeData::Intersection(intersection) = &self.checker.ty(t).data else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let members = intersection.union_or_intersection.types.clone();
        let is_parameter = |lowerer: &Self, member: TypeId| {
            lowerer
                .checker
                .ty(member)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        };
        let below = depth.saturating_add(1);
        if let [first, second] = &*members
            && (is_parameter(self, *first) != is_parameter(self, *second))
        {
            let (parameter, shape) = if is_parameter(self, *first) {
                (*first, *second)
            } else {
                (*second, *first)
            };
            if !self.is_plain_object_type(shape) {
                return self.lower_generic_intersection(&members, depth, walk);
            }
            let original = self.lower_type_within(parameter, below, walk)?;
            let ty = self.lower_type_within(shape, below, walk)?;
            return Ok(Type::Refined {
                original: Box::new(original),
                ty: Box::new(ty),
            });
        }
        // (A generic mapped type, `Omit<T, "a">`, has members only `T` tells:
        // the object type would lose them, I-613.)
        if !members
            .iter()
            .all(|member| self.is_plain_object_type(*member))
            || self.is_mapped_intersection_at(t, depth)
        {
            return self.lower_generic_intersection(&members, depth, walk);
        }
        let object = self.lower_known_members(t, depth, walk)?;
        // Kept for the object type's runtime test, as a structural type's
        // (I-673): TypeScript relates to the intersection what it relates
        // to each of its members.
        if !members
            .iter()
            .any(|member| self.is_object_literal_type(*member))
        {
            self.note_object_instance(&object, t);
        }
        Ok(object)
    }

    /// The object type of the members TypeScript knows of the intersection
    /// `t`, each of the type the checker gives it there.
    fn lower_known_members(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        let properties = self.checker.get_properties_of_type(t);
        let indexes = self.checker.get_index_infos_of_type(t);
        self.lower_object_members(&properties, &indexes, depth, walk)
    }

    /// `t` lowered as what a member of its values is found in: of an
    /// intersection with a generic mapped type
    /// ([`Self::is_mapped_intersection`]), whose values are plain objects
    /// read by name, the object type of the members TypeScript knows; of
    /// any other type, its lowering.
    pub(super) fn lower_type_of_members(&mut self, t: TypeId) -> Result<Option<Type>, TypeLimit> {
        if !self.is_mapped_intersection(t) {
            return self.lower_type(t);
        }
        self.lower_part(|lowerer, walk| lowerer.lower_known_members(t, 1, walk))
    }

    /// Whether the tree writes `t` as an intersection of object types alone,
    /// one a generic mapped type (`Partial<T> & { x: 1 }`, I-613). One whose
    /// written form holds more than [`MAX_MAPPED_PARTS`] such intersections,
    /// or itself, or a part the tree does not express or writes as a class's
    /// instance (whose members the back end reads by the class) is written
    /// as the object type of the members TypeScript knows. So is each while
    /// what a run-time test compares is written ([`Self::by_members`]).
    pub(super) fn is_mapped_intersection(&mut self, t: TypeId) -> bool {
        self.is_mapped_intersection_at(t, 0)
    }

    /// [`Self::is_mapped_intersection`], asked `depth` types deep in the
    /// type being lowered: the question lowers the members of `t`, so its
    /// levels are counted from there (`levels_around`), however many
    /// questions are open in one another.
    fn is_mapped_intersection_at(&mut self, t: TypeId, depth: u32) -> bool {
        let t = self.at_instance(t);
        if self.members_only {
            return false;
        }
        if let Some(known) = self.mapped_intersections.get(&t) {
            return *known;
        }
        // Met in the lowering of its own members: it holds itself.
        if let Some(met) = self.open_intersections.get_mut(&t) {
            *met = true;
            return false;
        }
        let mapped = self.has_mapped_part(t) && {
            self.open_intersections.insert(t, false);
            let writes = self.is_small_enough(t) && self.members_lower(t, depth);
            // (What met it was written with its other form: that is its form.)
            let met = self.open_intersections.remove(&t).unwrap_or(false);
            writes && !met
        };
        self.mapped_intersections.insert(t, mapped);
        mapped
    }

    /// Whether the written form of `t` ends within the limits of an
    /// intersection's.
    fn is_small_enough(&mut self, t: TypeId) -> bool {
        self.checker.begin_query();
        let mut visited = 0;
        self.mapped_parts(t, 0, &mut visited)
            .is_ok_and(|parts| parts.count <= MAX_MAPPED_PARTS)
    }

    /// Whether `t` is an intersection of object types alone, one a generic
    /// mapped type.
    pub(super) fn has_mapped_part(&mut self, t: TypeId) -> bool {
        let members = self.intersection_members(t);
        members
            .iter()
            .any(|member| self.checker.is_generic_mapped_type(*member))
            && members
                .iter()
                .all(|member| self.is_plain_object_type(*member))
    }

    /// The members of the intersection `t`; none of any other type.
    pub(super) fn intersection_members(&self, t: TypeId) -> Vec<TypeId> {
        match &self.checker.ty(t).data {
            TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => Vec::new(),
        }
    }

    /// Whether each member of the intersection `t`, met `depth` types deep,
    /// has a lowering within the type limits, which reads its members by
    /// name.
    fn members_lower(&mut self, t: TypeId, depth: u32) -> bool {
        let around = self.levels_around;
        self.levels_around = around.saturating_add(depth);
        let lower = self.intersection_members(t).into_iter().all(|member| {
            matches!(self.lower_type(member), Ok(Some(part))
                    if super::elements::is_mapped_or_object(&part))
        });
        self.levels_around = around;
        lower
    }

    /// The intersections with a generic mapped type in `t` written out as a
    /// tree, itself one, each type's counted once ([`MappedParts`]);
    /// `visited` is the types counted so far in the one asked about.
    ///
    /// # Errors
    ///
    /// Where `t` holds itself, or the type asked about nests past
    /// [`MAX_MAPPED_DEPTH`] types or holds more than [`MAX_MAPPED_TYPES`].
    /// (An error is not kept: it says nothing of a type inside.)
    fn mapped_parts(
        &mut self,
        t: TypeId,
        depth: u32,
        visited: &mut u32,
    ) -> Result<MappedParts, Endless> {
        if !self
            .checker
            .ty(t)
            .flags
            .intersects(TypeFlags::STRUCTURED_OR_INSTANTIABLE)
        {
            return Ok(MappedParts::default());
        }
        let kept = match self.mapped_parts.get(&t) {
            Some(kept) => Some((*kept)?),
            None => None,
        };
        let (height, types) = kept.map_or((1, 1), |kept| (kept.height, kept.types));
        *visited = visited.saturating_add(types);
        if depth.saturating_add(height) > MAX_MAPPED_DEPTH || *visited > MAX_MAPPED_TYPES {
            return Err(Endless);
        }
        if let Some(kept) = kept {
            return Ok(kept);
        }
        // (Met again before it is counted: `t` holds itself.)
        self.mapped_parts.insert(t, Err(Endless));
        let counted = self.count_parts(t, depth, visited);
        match counted {
            Ok(_) => self.mapped_parts.insert(t, counted),
            Err(Endless) => self.mapped_parts.remove(&t),
        };
        counted
    }

    /// [`Self::mapped_parts`] of a `t` not counted yet.
    fn count_parts(
        &mut self,
        t: TypeId,
        depth: u32,
        visited: &mut u32,
    ) -> Result<MappedParts, Endless> {
        let mut parts = MappedParts {
            count: u32::from(self.has_mapped_part(t)),
            height: 1,
            types: 1,
        };
        for child in self.written_children(t) {
            let held = self.mapped_parts(child, depth.saturating_add(1), visited)?;
            parts.count = parts.count.saturating_add(held.count);
            parts.height = parts.height.max(held.height.saturating_add(1));
            parts.types = parts.types.saturating_add(held.types);
        }
        Ok(parts)
    }

    /// Whether `t` is an object literal's type (fresh or regular), which an
    /// object type's runtime test never asks about: TypeScript relates to
    /// an object literal's type only what has no property it lacks
    /// (`propertiesRelatedTo`'s `isObjectLiteralType` target), so a string
    /// or an array, which a written `{ length: number }` admits, is not
    /// assignable to `{ length: 0 }`'s type, which lowers to the same
    /// object type (INT-142's behavior review, round 2).
    fn is_object_literal_type(&self, t: TypeId) -> bool {
        self.checker
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::OBJECT_LITERAL)
    }

    /// Whether `t` is an object type that holds members only: no array,
    /// tuple or byte array (the prelude's `Uint8Array`, a kind of its own
    /// in the contract, read by index; outside the subset for its generic
    /// methods before INT-049, so never flattened with an object), and
    /// nothing called or constructed.
    pub(super) fn is_plain_object_type(&mut self, t: TypeId) -> bool {
        self.checker.ty(t).flags.intersects(TypeFlags::OBJECT)
            && !self.checker.is_array_or_tuple_type(t)
            && !self.is_generic_array_mapped_type(t)
            && !self.is_byte_array_type(t)
            && self
                .checker
                .get_signatures_of_type(t, SignatureKind::CALL)
                .is_empty()
            && self
                .checker
                .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
                .is_empty()
    }

    /// Whether `t` is a mapped type the checker left generic over a type
    /// parameter whose bound is an array or a tuple (`Partial<U>` of a `U
    /// extends number[]`): its values are arrays (TypeScript maps an array
    /// to an array, `instantiateMappedArrayType`), whose members are no
    /// object's to flatten (I-393).
    fn is_generic_array_mapped_type(&mut self, t: TypeId) -> bool {
        if !self.checker.is_generic_mapped_type(t) {
            return false;
        }
        let apparent = self.checker.get_apparent_type_exported(t);
        self.checker.is_array_or_tuple_type(apparent)
    }

    /// An object type: an array, a tuple, a named type of the global scope
    /// (`named`), or a structural type.
    pub(super) fn lower_object_type(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        // A generic member the runtime calls on its own, with no type
        // arguments, wherever the value is (D-339): refused, as the type
        // was before INT-049 (INT-047).
        if self.calls_a_generic_member_implicitly(t) {
            // (Of a class's value, its own cause.)
            let constructs = self
                .checker
                .get_signatures_of_type(t, SignatureKind::CONSTRUCT);
            let cause = if constructs.is_empty() {
                Cause::ImplicitlyCalled
            } else {
                Cause::ClassValue
            };
            return Err(Outside::Unexpressed(cause).into());
        }
        let (object_flags, symbol) = {
            let ty = self.checker.ty(t);
            (ty.object_flags, ty.symbol)
        };
        if let Some(arguments) = self.type_arguments_of(t) {
            if self.checker.is_array_type(t) {
                return self.lower_array_type(t, &arguments, depth, walk);
            }
            if self.checker.is_tuple_type(t) {
                return self.lower_tuple_type(t, &arguments, depth, walk);
            }
            return self.lower_named_type(t, symbol, &arguments, depth, walk);
        }
        if object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE) {
            // A declared type of no type parameter.
            return self.lower_named_type(t, symbol, &[], depth, walk);
        }
        // A tuple's own target and an array that is still evolving are
        // no types of a value.
        if object_flags.intersects(ObjectFlags::TUPLE | ObjectFlags::EVOLVING_ARRAY) {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        }
        // A mapped type over a type parameter stays generic (CD-004).
        if self.checker.is_generic_mapped_type(t) {
            return self.lower_mapped_type(t, depth, walk);
        }
        self.lower_structural_type(t, depth, walk)
    }

    /// The type arguments of `t`, a reference to a generic type
    /// (`Map<string, number>`, `T[]`, a tuple): the reference's, or, of a
    /// generic interface's or class's own declared type (`Map<K, V>`
    /// inside `Map`), its type parameters. `None` for any other type.
    pub(super) fn type_arguments_of(&mut self, t: TypeId) -> Option<Vec<TypeId>> {
        let own = match &self.checker.ty(t).data {
            TypeData::TypeReference(_) => None,
            // The checker lists the type's own `this` type after its
            // type parameters.
            TypeData::Interface(interface) => match interface.all_type_parameters.split_last() {
                Some((_, parameters)) if !parameters.is_empty() => Some(parameters.to_vec()),
                Some(_) | None => return None,
            },
            // The tuple of no element is its own target.
            TypeData::Tuple(tuple) if tuple.element_infos.is_empty() => Some(Vec::new()),
            _ => return None,
        };
        Some(match own {
            Some(parameters) => parameters,
            None => self.checker.get_type_arguments(t).to_vec(),
        })
    }

    /// `T[]`, or `readonly T[]` as the read-only view of the array.
    fn lower_array_type(
        &mut self,
        t: TypeId,
        arguments: &[TypeId],
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let readonly = self.checker.is_readonly_array_type(t);
        let Some(element) = arguments.first().copied() else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let below = if readonly {
            // The view is a node of its own above the array.
            self.charge_nodes(walk, 1)?;
            depth.saturating_add(2)
        } else {
            depth.saturating_add(1)
        };
        let element = self.lower_type_within(element, below, walk)?;
        let array = Type::Array(Box::new(element));
        Ok(if readonly {
            Type::Readonly(Box::new(array))
        } else {
            array
        })
    }

    /// A tuple of required elements and then optional ones, each optional
    /// one holding `undefined` too, as the contract writes it; `readonly`
    /// as the read-only view. A variadic element (`...U`) is the contract's
    /// (CD-032, INT-091), with required elements alone after it; a rest
    /// element is behind a feature (row `tuple-rest`).
    fn lower_tuple_type(
        &mut self,
        t: TypeId,
        arguments: &[TypeId],
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let target = match &self.checker.ty(t).data {
            TypeData::TypeReference(reference) => reference.object.target,
            TypeData::Tuple(_) => t,
            _ => return Err(Outside::Unexpressed(Cause::Unnamed).into()),
        };
        let (flags, readonly) = match &self.checker.ty(target).data {
            TypeData::Tuple(tuple) => (
                tuple
                    .element_infos
                    .iter()
                    .map(|info| info.flags)
                    .collect::<Vec<ElementFlags>>(),
                tuple.readonly,
            ),
            _ => return Err(Outside::Unexpressed(Cause::Unnamed).into()),
        };
        // TypeScript's normalized tuple (`createNormalizedTupleType`): its
        // optional elements end the fixed elements before a variadic one,
        // and a variadic element stays one only where it is generic
        // (`...U` of a `U extends unknown[]`).
        let mut optional = 0usize;
        let mut variadic_at = None;
        for (index, element) in flags.iter().enumerate() {
            if element.intersects(ElementFlags::REST) {
                return Err(Outside::RestTuple.into());
            }
            if element.intersects(ElementFlags::VARIADIC) {
                // The contract's tuple holds one variadic element, and
                // required elements alone after it (CD-034).
                if variadic_at.is_some() {
                    return Err(Outside::VariadicTuple.into());
                }
                variadic_at = Some(index);
            } else if element.intersects(ElementFlags::OPTIONAL) {
                if variadic_at.is_some() {
                    return Err(Outside::VariadicTuple.into());
                }
                optional = optional.saturating_add(1);
            } else if optional > 0 {
                // A defence: the pin rejects a required element after an
                // optional one (TS1257), and normalizes an optional one
                // before a variadic and a required one to required.
                return Err(Outside::Unexpressed(Cause::Unnamed).into());
            }
        }
        let Some(element_types) = arguments.get(..flags.len()) else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let below = if readonly {
            self.charge_nodes(walk, 1)?;
            depth.saturating_add(2)
        } else {
            depth.saturating_add(1)
        };
        let prefix = variadic_at.unwrap_or(flags.len());
        let required = prefix.saturating_sub(optional);
        let mut elements = Vec::with_capacity(flags.len());
        let mut variadic = None;
        for (index, element) in element_types.iter().enumerate() {
            let lowered = self.lower_type_within(*element, below, walk)?;
            if Some(index) == variadic_at {
                variadic = Some(Variadic {
                    at: index,
                    ty: Box::new(lowered),
                });
            } else if index >= required && index < prefix {
                elements.push(Type::union(vec![lowered, Type::Undefined]));
            } else {
                elements.push(lowered);
            }
        }
        let tuple = Type::Tuple(TupleType {
            elements,
            optional,
            variadic,
        });
        Ok(if readonly {
            Type::Readonly(Box::new(tuple))
        } else {
            tuple
        })
    }

    /// A structural object type: a function type (one call signature and
    /// nothing else) or an object type (members and index signatures,
    /// nothing called). A type with a construct signature is a class
    /// value's (row `class-values`), and one called in more than one way
    /// or with members beside its call an overload set or an expando.
    /// Whether the object type `t` has a member the runtime calls on its
    /// own ([`IMPLICITLY_CALLED`]: JavaScript's `ToPrimitive` and
    /// `ToString` call `toString` and `valueOf` at a template's span, an
    /// operand of `+` or a unary operator, `String(v)`, `console.log`, an
    /// array's `join`, `toString` and `sort`; `toLocaleString` and `toJSON`
    /// the host's formatting) of a type with a generic call signature:
    /// such a call passes no type arguments, from any place the value
    /// reaches (D-339).
    pub(super) fn calls_a_generic_member_implicitly(&mut self, t: TypeId) -> bool {
        let properties = self.checker.get_properties_of_type(t);
        for property in properties.iter() {
            let name = literal_text(self.ast.names.text(&self.checker.sym(*property).name));
            if !IMPLICITLY_CALLED.contains(&name.as_str()) {
                continue;
            }
            let member = self.checker.get_type_of_symbol(*property);
            if self.has_a_generic_call_signature(member) {
                return true;
            }
        }
        // An index signature whose key may be one of those names (any key
        // but a number's or a symbol's: `string`, a template literal's
        // pattern) holds such a member a program stores at run time
        // (`r["toString"] = gstr`, review round 14's fix check).
        let indexes = self.checker.get_index_infos_of_type(t);
        for index in indexes.iter() {
            let (key, value) = {
                let info = self.checker.index_info(*index);
                (info.key_type, info.value_type)
            };
            let numeric_or_symbol = self
                .checker
                .ty(key)
                .flags
                .intersects(TypeFlags::NUMBER_LIKE | TypeFlags::ES_SYMBOL_LIKE);
            if !numeric_or_symbol && self.has_a_generic_call_signature(value) {
                return true;
            }
        }
        false
    }

    /// Whether the type `t`, or a member of the union `t`, has a call
    /// signature with type parameters.
    fn has_a_generic_call_signature(&mut self, t: TypeId) -> bool {
        let members = match &self.checker.ty(t).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![t],
        };
        members.into_iter().any(|member| {
            let signatures = self
                .checker
                .get_signatures_of_type(member, SignatureKind::CALL);
            signatures
                .iter()
                .any(|signature| !self.checker.sig(*signature).type_parameters.is_empty())
        })
    }

    fn lower_structural_type(&mut self, t: TypeId, depth: u32, walk: &mut Walk) -> Lowered {
        if !self
            .checker
            .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
            .is_empty()
        {
            return Err(Outside::Unexpressed(Cause::ClassValue).into());
        }
        let calls = self.checker.get_signatures_of_type(t, SignatureKind::CALL);
        let properties = self.checker.get_properties_of_type(t);
        let indexes = self.checker.get_index_infos_of_type(t);
        match &*calls {
            [] => {
                let object = self.lower_object_members(&properties, &indexes, depth, walk)?;
                // Kept for the object type's runtime test, which asks the
                // checker what satisfies it (`interfaces`, I-673).
                if !self.is_object_literal_type(t) {
                    self.note_object_instance(&object, t);
                }
                Ok(object)
            }
            [signature] if properties.is_empty() && indexes.is_empty() => {
                if self.checker.sig(*signature).type_parameters.is_empty() {
                    return self.lower_function_type(*signature, depth, walk);
                }
                // A generic function type, wherever it is (INT-038,
                // INT-049).
                self.generic_function_types.insert(t);
                self.lower_generic_function_type(*signature, depth, walk)
            }
            // An overloaded function's or method's value, a package's
            // (`overload_sets`, CD-035); a program's own overloads are row
            // `overloads`'.
            [_, _, ..] if properties.is_empty() && indexes.is_empty() => {
                if self.is_package_function_type(t) {
                    self.lower_overload_set(&calls, depth, walk)
                } else {
                    Err(Outside::Overloads.into())
                }
            }
            // An instantiation expression's instance of an interface with
            // members beside its generic call signature
            // (`instantiated_parts`): the intersection of the function and
            // the object of these members, which TypeScript relates to it
            // both ways. (A type written so has no form of its own, I-753.)
            [signature]
                if self
                    .checker
                    .ty(t)
                    .object_flags
                    .intersects(ObjectFlags::INSTANTIATION_EXPRESSION_TYPE)
                    && self.checker.sig(*signature).type_parameters.is_empty() =>
            {
                let below = depth.saturating_add(1);
                let function = self.lower_function_type(*signature, below, walk)?;
                let members = self.lower_object_members(&properties, &indexes, below, walk)?;
                Ok(Type::intersection(vec![function, members]))
            }
            _ => Err(Outside::Unexpressed(Cause::FunctionWithMembers).into()),
        }
    }

    /// The object type of the members `properties` and the index
    /// signatures `indexes`. An optional member's type is written without
    /// the `undefined` a read of it adds (the contract's
    /// `ObjectField::read_ty` adds it back).
    fn lower_object_members(
        &mut self,
        properties: &[SymbolId],
        indexes: &[IndexInfoId],
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let below = depth.saturating_add(1);
        let mut fields = BTreeMap::new();
        for property in properties {
            let (name, flags) = {
                let symbol = self.checker.sym(*property);
                (symbol.name, symbol.flags)
            };
            // A member keyed by a symbol is no field: no program names
            // one (`Symbol` is the checker's own, STC0027), and the
            // global scope has them only for the checker's iteration
            // protocol (a mapped type over `Map` maps its
            // `[Symbol.iterator]` too).
            if name.is_internal() {
                continue;
            }
            let declared = self.checker.get_type_of_symbol(*property);
            let ty = self.lower_type_within(declared, below, walk)?;
            let optional = flags.intersects(SymbolFlags::OPTIONAL);
            let field = ObjectField {
                ty: if optional { without_undefined(ty) } else { ty },
                optional,
                readonly: self.checker.is_readonly_symbol(*property),
                method: flags.intersects(SymbolFlags::METHOD),
            };
            fields.insert(literal_text(self.ast.names.text(&name)), field);
        }
        let (index, more_indexes) = self.lower_index_signatures(indexes, below, walk)?;
        Ok(Type::Object {
            fields,
            index,
            more_indexes,
        })
    }

    /// The contract's index signatures of the index signatures `indexes`
    /// (CD-013): one per signature, each with its own key, value and
    /// `readonly`, stored as an object type stores them
    /// (`split_index_signatures`: the `string` signature, else the first,
    /// as `index`, the rest in order as `more_indexes`).
    pub(super) fn lower_index_signatures(
        &mut self,
        indexes: &[IndexInfoId],
        depth: u32,
        walk: &mut Walk,
    ) -> Result<(Option<IndexSignature>, Vec<IndexSignature>), NotLowered> {
        let mut signatures = Vec::with_capacity(indexes.len());
        for index in indexes {
            let (key, value, readonly, annotated) = {
                let info = self.checker.index_info(*index);
                // A signature a program wrote (`{ [key: string]: V }`),
                // which `keyof` reads as `string | number`; a mapped
                // type's (`Record<string, V>`) has no declaration, and its
                // `keyof` is its key.
                (
                    info.key_type,
                    info.value_type,
                    info.is_readonly,
                    info.declaration.is_some(),
                )
            };
            let key = self.lower_type_within(key, depth, walk)?;
            let value = self.lower_type_within(value, depth, walk)?;
            signatures.push(IndexSignature {
                string_keyof_includes_number: annotated,
                key: Box::new(key),
                value: Box::new(value),
                readonly,
            });
        }
        Ok(split_index_signatures(signatures))
    }

    /// The type of a function of the signature `signature`: its
    /// parameters, each optional one holding `undefined` too, the rest
    /// parameter's array last, and a type guard's predicate. A rest
    /// parameter of a tuple's type is that rest parameter, which holds
    /// what a call passes (INT-044, D-316); one of a tuple that ends in a
    /// rest element, the parameters TypeScript reads it as: one for each
    /// element, and the array of the tuple's own rest element. A
    /// signature with type parameters has a generic function type
    /// (`Type::Function`'s `generics`, `generic_values`, INT-038,
    /// INT-049), which [`Self::lower_function_type_with`] writes; here one
    /// is written with none, as the caller asks. A rest parameter of a
    /// type parameter's type (or a generic value's) is that rest
    /// parameter, of the type, which a call instantiates (INT-050). One
    /// with a `this` parameter is outside the subset: O-60 rejects the
    /// script's (`receivers`), and a package declares none.
    pub(super) fn lower_function_type(
        &mut self,
        signature: SignatureId,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        self.lower_function_type_with(signature, GenericParameters::default(), depth, walk)
    }

    /// [`lower_function_type`](Self::lower_function_type) of `signature`
    /// with `generics`, its own type parameters, named and bounded: none,
    /// or one for each of the signature's.
    pub(super) fn lower_function_type_with(
        &mut self,
        signature: SignatureId,
        generics: GenericParameters,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let parameters = {
            let data = self.checker.sig(signature);
            if data.this_parameter.is_some() {
                return Err(Outside::Unexpressed(Cause::ThisParameter).into());
            }
            if data.type_parameters.len() != generics.names.len() {
                return Err(Outside::Unexpressed(Cause::Unnamed).into());
            }
            data.parameters.clone()
        };
        let has_rest = self.checker.signature_has_rest_parameter(signature);
        let declared_fixed = parameters.len().saturating_sub(usize::from(has_rest));
        // The types of the parameters a call passes one by one, and what
        // takes the arguments after them.
        let mut fixed: Vec<TypeId> = Vec::with_capacity(parameters.len());
        // Each of TypeScript's type at its position (`getTypeOfParameter`):
        // with `undefined` for a parameter of a default, which a call may
        // pass where a required one follows (INT-037).
        for parameter in parameters.iter().take(declared_fixed) {
            fixed.push(self.checker.get_type_of_parameter(*parameter));
        }
        let mut rest = None;
        if has_rest && let Some(last) = parameters.last() {
            let declared = self.checker.get_type_of_symbol(*last);
            let declared = self.rest_base(declared);
            rest = match self.rest_tuple(declared) {
                // A tuple of no rest element is the rest parameter it is,
                // which holds what a call passes (INT-044, D-316): a call
                // packs the tuple of its written arguments.
                RestTuple::Elements(_, None) | RestTuple::Variadic => {
                    Some(RestParameter::Tuple(declared))
                }
                // An instance of a variadic rest (`(...a: [string, ...A])`
                // at `A = number[]`) that ends in a rest element is a tuple
                // of a rest element, which the instance's value packs as
                // its generic type's substitution does (the contract's
                // normalization), not as the parameters below: row
                // `tuple-rest`'s, as the tuple's type is (INT-091).
                RestTuple::Elements(_, Some(_)) if self.instantiates_variadic_rest(signature) => {
                    return Err(Outside::RestTuple.into());
                }
                // One that ends in a rest element is the parameters
                // TypeScript reads it as, its elements one by one and the
                // array of its rest element (the contract's tuple has no
                // rest element).
                RestTuple::Elements(elements, tail) => {
                    fixed.extend(elements);
                    tail.map(RestParameter::Elements)
                }
                RestTuple::Unexpressed => return Err(Outside::Unexpressed(Cause::Unnamed).into()),
                // (A rest of `never`, `(...args: never) => T`, takes no
                // argument that any call has, as `never[]` takes no element:
                // the contract writes a rest parameter as an array or a
                // tuple.)
                RestTuple::NotATuple
                    if {
                        let reduced = self.checker.get_reduced_type(declared);
                        self.checker.ty(reduced).flags.intersects(TypeFlags::NEVER)
                    } =>
                {
                    Some(RestParameter::Elements(declared))
                }
                RestTuple::NotATuple => Some(RestParameter::Array(declared)),
            };
        }
        // The parameters a call must pass: the ones a declaration does not
        // mark optional (a parameter whose type accepts `void` counts, as
        // the contract counts written `?` only).
        let required = self
            .checker
            .get_min_argument_count_ex(signature, MinArgumentCountFlags::VOID_IS_NON_OPTIONAL);
        // (A rest parameter's tuple's required elements count among the
        // fewest arguments: the fixed parameters before it are required
        // then.)
        let kept_tuple = matches!(rest, Some(RestParameter::Tuple(_)));
        let Some(optional) = usize::try_from(required)
            .ok()
            .map(|required| {
                if kept_tuple {
                    required.min(fixed.len())
                } else {
                    required
                }
            })
            .and_then(|required| fixed.len().checked_sub(required))
        else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let required = fixed.len().saturating_sub(optional);
        let below = depth.saturating_add(1);
        let mut params = Vec::with_capacity(fixed.len().saturating_add(1));
        for (index, parameter) in fixed.iter().enumerate() {
            let lowered = self.lower_type_within(*parameter, below, walk)?;
            params.push(if index >= required {
                Type::union(vec![lowered, Type::Undefined])
            } else {
                lowered
            });
        }
        let has_rest = rest.is_some();
        match rest {
            Some(RestParameter::Array(array)) => {
                let lowered = self.lower_type_within(array, below, walk)?;
                // An array, or a type built from a type parameter (INT-050),
                // which a call instantiates with an array or a tuple, or a
                // union or an intersection of them (I-250, D-456).
                if !matches!(lowered.peel(), Type::Array(_))
                    && !self.is_rest_slot_of(array, &lowered)
                {
                    return Err(Outside::Unexpressed(Cause::Unnamed).into());
                }
                params.push(lowered);
            }
            Some(RestParameter::Tuple(tuple)) => {
                let lowered = self.lower_type_within(tuple, below, walk)?;
                // A defence: the checker's tuple is the contract's.
                if !matches!(lowered.peel(), Type::Tuple(_)) {
                    return Err(Outside::Unexpressed(Cause::Unnamed).into());
                }
                params.push(lowered);
            }
            Some(RestParameter::Elements(element)) => {
                // The array is a node of its own above the element.
                self.charge_nodes(walk, 1)?;
                let element = self.lower_type_within(element, below.saturating_add(1), walk)?;
                params.push(Type::Array(Box::new(element)));
            }
            None => {}
        }
        let ret = self.checker.get_return_type_of_signature(signature);
        let ret = self.lower_type_within(ret, below, walk)?;
        let predicate = self.lower_type_predicate(signature, below, walk)?;
        Ok(Type::Function {
            generics,
            params,
            optional,
            ret: Box::new(ret),
            predicate: predicate.map(Box::new),
            has_rest,
        })
    }

    /// Whether `signature` is an instance of a signature whose rest
    /// parameter is a generic variadic tuple (`[string, ...A]` of an `A
    /// extends unknown[]`): an instantiation's chain of targets
    /// (`Signature::target`, which the checker's `instantiateSignature`
    /// and `getSignatureInstantiation` set) reaches one. A chain too long
    /// to follow counts as one (fail-safe: its rest is refused).
    pub(super) fn instantiates_variadic_rest(&mut self, signature: SignatureId) -> bool {
        let Some(targets) = self.signature_targets(signature) else {
            return true;
        };
        targets.into_iter().any(|target| {
            let rest = self.checker.sig(target).parameters.last().copied();
            self.checker.signature_has_rest_parameter(target)
                && rest.is_some_and(|rest| {
                    let declared = self.checker.get_type_of_symbol(rest);
                    self.checker.is_generic_tuple_type(declared)
                })
        })
    }

    /// The elements of `t`, the tuple type of a rest parameter, as the
    /// parameters they are: the types of the elements a call passes one by
    /// one, and the element type of the tuple's rest element when it ends
    /// in one.
    fn rest_tuple(&mut self, t: TypeId) -> RestTuple {
        if !self.checker.is_tuple_type(t) {
            return RestTuple::NotATuple;
        }
        let target = match &self.checker.ty(t).data {
            TypeData::TypeReference(reference) => reference.object.target,
            _ => t,
        };
        let TypeData::Tuple(tuple) = &self.checker.ty(target).data else {
            return RestTuple::Unexpressed;
        };
        let flags: Vec<ElementFlags> = tuple.element_infos.iter().map(|info| info.flags).collect();
        let arguments = self.type_arguments_of(t).unwrap_or_default();
        let Some(elements) = arguments.get(..flags.len()) else {
            return RestTuple::Unexpressed;
        };
        // A tuple of a variadic element (`...args: [string, ...U]`) is the
        // tuple it is, as one of no rest element is (INT-091); the tuple's
        // lowering refuses one of a rest element too with row
        // `tuple-rest`'s note, and one of two variadic elements with
        // CD-034's.
        if flags
            .iter()
            .any(|flag| flag.intersects(ElementFlags::VARIADIC))
        {
            return RestTuple::Variadic;
        }
        let mut fixed = Vec::with_capacity(flags.len());
        let mut tail = None;
        for (index, (flag, element)) in flags.iter().zip(elements).enumerate() {
            if flag.intersects(ElementFlags::REST) {
                if index.saturating_add(1) != flags.len() {
                    return RestTuple::Unexpressed;
                }
                tail = Some(*element);
            } else {
                fixed.push(*element);
            }
        }
        RestTuple::Elements(fixed, tail)
    }

    /// The predicate of `signature`, if it has one: a type guard (`x is
    /// T`, `this is T`) or an assertion (`asserts x is T`, `asserts x`;
    /// CD-012), of the parameter it names or of the receiver (CD-037).
    pub(super) fn lower_type_predicate(
        &mut self,
        signature: SignatureId,
        depth: u32,
        walk: &mut Walk,
    ) -> Result<Option<TypePredicate>, NotLowered> {
        let (kind, (subject, parameter_index), asserted) = match self.signature_predicate(signature)
        {
            SignaturePredicate::Absent => return Ok(None),
            SignaturePredicate::Malformed => {
                return Err(Outside::Unexpressed(Cause::Unnamed).into());
            }
            SignaturePredicate::OfParameter {
                kind,
                parameter_index,
                asserted,
            } => (
                kind,
                (PredicateSubject::Parameter, parameter_index),
                asserted,
            ),
            SignaturePredicate::OfThis { kind, asserted } => {
                (kind, (PredicateSubject::This, 0), asserted)
            }
        };
        let asserted_type = match asserted {
            Some(asserted) => self.lower_type_within(asserted, depth, walk)?,
            // `asserts x` asserts no type (the contract writes `unknown`).
            None => Type::Unknown,
        };
        Ok(Some(TypePredicate {
            parameter_index,
            asserted_type,
            kind,
            subject,
        }))
    }

    /// The predicate of `signature` as the checker reads it
    /// (`getTypePredicateOfSignature`: written, or inferred for a function
    /// whose body tests its parameter).
    pub(super) fn signature_predicate(&mut self, signature: SignatureId) -> SignaturePredicate {
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate == TypePredicateId::NIL {
            return SignaturePredicate::Absent;
        }
        let (kind, index, asserted) = {
            let predicate = self.checker.pred(predicate);
            (predicate.kind, predicate.parameter_index, predicate.t)
        };
        let asserted = (!asserted.is_nil()).then_some(asserted);
        let asserts = match asserted {
            Some(_) => PredicateKind::Asserts,
            None => PredicateKind::AssertsTruthy,
        };
        let kind = if kind == TypePredicateKind::IDENTIFIER {
            PredicateKind::Guard
        } else if kind == TypePredicateKind::ASSERTS_IDENTIFIER {
            asserts
        } else {
            // `this is T`, `asserts this is T` or `asserts this` (a guard
            // asserts a type).
            let kind = if kind == TypePredicateKind::THIS {
                PredicateKind::Guard
            } else {
                asserts
            };
            return match (kind, asserted) {
                (PredicateKind::Guard, None) => SignaturePredicate::Malformed,
                _ => SignaturePredicate::OfThis { kind, asserted },
            };
        };
        // (A predicate of a parameter names one, and a guard asserts a
        // type.)
        match (u32::try_from(index), kind, asserted) {
            (Err(_), ..) | (_, PredicateKind::Guard, None) => SignaturePredicate::Malformed,
            (Ok(parameter_index), ..) => SignaturePredicate::OfParameter {
                kind,
                parameter_index,
                asserted,
            },
        }
    }

    /// The type the predicate of `signature` asserts, where it asserts
    /// one: the type that is outside the subset where the rest of a
    /// predicate is in it.
    pub(super) fn asserted_type(&mut self, signature: SignatureId) -> Option<TypeId> {
        match self.signature_predicate(signature) {
            SignaturePredicate::OfParameter { asserted, .. }
            | SignaturePredicate::OfThis { asserted, .. } => asserted,
            SignaturePredicate::Absent | SignaturePredicate::Malformed => None,
        }
    }

    /// A template literal type: its texts and the types between them,
    /// which the checker has already normalized (a literal in a hole is
    /// text, a union in one a union of templates).
    pub(super) fn lower_template_literal_type(
        &mut self,
        t: TypeId,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let TypeData::TemplateLiteral(template) = &self.checker.ty(t).data else {
            return Err(Outside::Unexpressed(Cause::Unnamed).into());
        };
        let parts = template
            .texts
            .iter()
            .map(|text| literal_text(text))
            .collect();
        let types = template.types.clone();
        let substitutions = self.lower_types_within(&types, depth.saturating_add(1), walk)?;
        Ok(Type::TemplateLiteral {
            parts,
            substitutions,
        })
    }
}

/// What the type of a rest parameter is, as parameters.
enum RestTuple {
    /// No tuple: an array, or a type parameter.
    NotATuple,
    /// A tuple with a rest element before its end (and no variadic
    /// element), or one whose elements cannot be read.
    Unexpressed,
    /// A tuple with a variadic element (a rest element beside it too,
    /// which the tuple's own lowering refuses with row `tuple-rest`'s
    /// note): the tuple a call packs.
    Variadic,
    /// A tuple: the elements a call passes one by one, and the element
    /// type of the rest element it ends in, if it does.
    Elements(Vec<TypeId>, Option<TypeId>),
}

/// What takes the arguments after a function's fixed parameters.
enum RestParameter {
    /// A rest parameter of this type, an array's.
    Array(TypeId),
    /// The rest element of a rest parameter's tuple, of this element type.
    Elements(TypeId),
    /// A rest parameter of this type, a tuple's of no rest element.
    Tuple(TypeId),
}

/// `ty`, the declared type of an optional member, without the `undefined`
/// the checker adds to it.
pub(super) fn without_undefined(ty: Type) -> Type {
    match ty {
        Type::Union(members) if members.contains(&Type::Undefined) => Type::union(
            members
                .into_iter()
                .filter(|member| *member != Type::Undefined)
                .collect(),
        ),
        other => other,
    }
}

/// The members the runtime calls on a value on its own, with no type
/// arguments ([`Lowerer::calls_a_generic_member_implicitly`]).
const IMPLICITLY_CALLED: [&str; 4] = ["toString", "valueOf", "toLocaleString", "toJSON"];
