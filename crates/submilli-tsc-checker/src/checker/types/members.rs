//! Reads of properties, signatures and index infos of a type, and named members.

use crate::checker::NO_SORT_ORDER;
use crate::checker::SymbolSortKey;
use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:19282 getPropertiesOfType
    pub fn get_properties_of_type(&mut self, t: TypeId) -> SharedList<SymbolId> {
        let t = self.get_reduced_apparent_type(t);
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            return self.get_properties_of_union_or_intersection_type(t);
        }
        self.get_properties_of_object_type(t)
    }

    /// `get_properties_of_type(t).len()` without a copy of the list.
    pub fn get_properties_of_type_count(&mut self, t: TypeId) -> usize {
        let t = self.get_reduced_apparent_type(t);
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            self.resolve_properties_of_union_or_intersection_type(t);
            return self
                .ty(t)
                .as_union_or_intersection_type()
                .resolved_properties
                .len();
        }
        if self.ty(t).flags.intersects(TypeFlags::OBJECT) {
            return self.resolve_structured_type_members(t).properties.len();
        }
        0
    }

    // Go: checker/checker.go:19290 getPropertiesOfObjectType
    pub fn get_properties_of_object_type(&mut self, t: TypeId) -> SharedList<SymbolId> {
        if self.ty(t).flags.intersects(TypeFlags::OBJECT) {
            return self.resolve_structured_type_members(t).properties.clone();
        }
        SharedList::default()
    }

    // Go: checker/checker.go:19297 getPropertiesOfUnionOrIntersectionType
    pub fn get_properties_of_union_or_intersection_type(
        &mut self,
        t: TypeId,
    ) -> SharedList<SymbolId> {
        self.resolve_properties_of_union_or_intersection_type(t);
        self.ty(t)
            .as_union_or_intersection_type()
            .resolved_properties
            .clone()
    }

    /// The body of Go `getPropertiesOfUnionOrIntersectionType`. It stores the
    /// list in `resolved_properties`.
    fn resolve_properties_of_union_or_intersection_type(&mut self, t: TypeId) {
        if self
            .ty(t)
            .as_union_or_intersection_type()
            .resolved_properties
            .is_nil()
        {
            let mut checked: FxHashSet<Name> = FxHashSet::default();
            let mut props: Vec<SymbolId> = Vec::new();
            let t_flags = self.ty(t).flags;
            for i in 0..self.ty(t).types().len() {
                let current = self.type_at(t, i);
                let current_props = self.get_properties_of_type(current);
                // PORT: room for this constituent's properties up front. A
                // union usually stops after its first constituent, so the set
                // and the list grow once.
                checked.reserve(current_props.len());
                props.reserve(current_props.len());
                for prop in current_props {
                    let prop_name = self.sym(prop).name.clone();
                    if checked.insert(prop_name.clone()) {
                        let combined_prop = self.get_property_of_union_or_intersection_type(
                            t,
                            &prop_name,
                            t_flags.intersects(TypeFlags::INTERSECTION), /*skipObjectFunctionPropertyAugment*/
                        );
                        if combined_prop.is_some() {
                            props.push(combined_prop);
                        }
                    }
                }
                // The properties of a union type are those that are present in all constituent types, so
                // we only need to check the properties of the first type without index signature
                if t_flags.intersects(TypeFlags::UNION)
                    && self.get_index_infos_of_type(current).is_empty()
                {
                    break;
                }
            }
            self.ty_mut(t)
                .as_union_or_intersection_type_mut()
                .resolved_properties = SharedList::non_nil(&props);
        }
    }

    // Go: checker/checker.go:19323 getPropertyOfType
    pub fn get_property_of_type(&mut self, t: TypeId, name: &Name) -> SymbolId {
        self.get_property_of_type_ex(
            t, name, false, /*skipObjectFunctionPropertyAugment*/
            false, /*includeTypeOnlyMembers*/
        )
    }

    // Go: checker/checker.go:19335 getPropertyOfTypeEx
    /// Return the symbol for the property with the given name in the given type. Creates synthetic union properties when
    /// necessary, maps primitive types and type parameters are to their apparent types, and augments with properties from
    /// Object and Function as appropriate.
    ///
    /// t: a type to look up property from
    /// name: a name of property to look up in a given type
    pub fn get_property_of_type_ex(
        &mut self,
        t: TypeId,
        name: &Name,
        skip_object_function_property_augment: bool,
        include_type_only_members: bool,
    ) -> SymbolId {
        let t = self.get_reduced_apparent_type(t);
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::OBJECT) {
            let resolved = self.resolve_structured_type_members(t);
            let members = resolved.members;
            let mut symbol = self.symbols.get(members, name);
            if symbol.is_some() {
                let t_symbol = self.ty(t).symbol;
                if !include_type_only_members
                    && t_symbol.is_some()
                    && self
                        .sym(t_symbol)
                        .flags
                        .intersects(SymbolFlags::VALUE_MODULE)
                    && self
                        .module_symbol_links
                        .get(t_symbol)
                        .type_only_export_star_map
                        .get(self.ast.names.text(name))
                        .is_some_and(|n| n.is_some())
                {
                    // If this is the type of a module, `resolved.members.get(name)` might have effectively skipped over
                    // an `export type * from './foo'`, leaving `symbolIsValue` unable to see that the symbol is being
                    // viewed through a type-only export.
                    return SymbolId::NIL;
                }
                if self.symbol_is_value_ex(symbol, include_type_only_members) {
                    return symbol;
                }
            }
            if skip_object_function_property_augment {
                return SymbolId::NIL;
            }
            // PERF (propfilt1): Go next reads the signatures of `t` and
            // looks the name up in the function type and in Object
            // (checker.go:19326-19341, getPropertyOfObjectType at :21807).
            // When those types are resolved, each lookup is one map read,
            // so a name that the filters of their member names reject
            // gives nil and changes no state. The filters return that nil
            // with no lookups.
            if self.augment_lookups_miss(t, name) {
                return SymbolId::NIL;
            }
            let resolved = self.ty(t).as_structured_type();
            let call_count = resolved.call_signatures().len();
            let construct_count = resolved.construct_signatures().len();
            let function_type = if t == self.any_function_type {
                self.global_function_type
            } else if call_count != 0 {
                self.global_callable_function_type
            } else if construct_count != 0 {
                self.global_newable_function_type
            } else {
                TypeId::NIL
            };
            if function_type.is_some() {
                symbol = self.get_property_of_object_type(function_type, name);
                if symbol.is_some() {
                    return symbol;
                }
            }
            let global_object_type = self.global_object_type;
            return self.get_property_of_object_type(global_object_type, name);
        } else if flags.intersects(TypeFlags::INTERSECTION) {
            let prop = self.get_property_of_union_or_intersection_type(
                t, name, true, /*skipObjectFunctionPropertyAugment*/
            );
            if prop.is_some() {
                return prop;
            }
            if !skip_object_function_property_augment {
                return self.get_property_of_union_or_intersection_type(
                    t,
                    name,
                    skip_object_function_property_augment,
                );
            }
            return SymbolId::NIL;
        } else if flags.intersects(TypeFlags::UNION) {
            return self.get_property_of_union_or_intersection_type(
                t,
                name,
                skip_object_function_property_augment,
            );
        }
        SymbolId::NIL
    }

    /// True when Go's lookups of `name` in the function type of `t` and in
    /// Object give nil, by the filters of their member names. False when a
    /// filter keeps the name, and while a type that the lookups read is
    /// not resolved: the lookups then run and resolve it, as in Go. No Go
    /// counterpart.
    #[inline]
    fn augment_lookups_miss(&mut self, t: TypeId, name: &Name) -> bool {
        let bits = augment_filter_bits(name);
        match self.augment_filters.all {
            Some(all) => !augment_filter_has(&all, bits),
            None => self.augment_lookups_miss_partial(t, bits),
        }
    }

    /// `augment_lookups_miss` while not all 4 filters are built: tests the
    /// filters of the two types that Go reads for `t`.
    #[inline(never)]
    fn augment_lookups_miss_partial(&mut self, t: TypeId, bits: (usize, usize)) -> bool {
        // The function type of checker.go:19329-19335.
        let resolved = self.ty(t).as_structured_type();
        let function_slot = if t == self.any_function_type {
            Some(AUGMENT_FUNCTION)
        } else if !resolved.call_signatures().is_empty() {
            Some(AUGMENT_CALLABLE)
        } else if !resolved.construct_signatures().is_empty() {
            Some(AUGMENT_NEWABLE)
        } else {
            None
        };
        function_slot.is_none_or(|slot| self.augment_filter_rejects(slot, bits))
            && self.augment_filter_rejects(AUGMENT_OBJECT, bits)
    }

    /// True when the filter of `slot` rejects the name with `bits`. Builds
    /// the filter first when its type has members that `augment_members_set`
    /// did not see: they were set before the checker set the global, or
    /// the type has no table. False while the type is nil or not resolved.
    #[inline]
    pub(crate) fn augment_filter_rejects(&mut self, slot: usize, bits: (usize, usize)) -> bool {
        let g = self.augment_globals()[slot];
        if g.is_nil() {
            return false;
        }
        if self.augment_filters.of[slot] != g {
            let ty = self.ty(g);
            if ty.flags.intersects(TypeFlags::OBJECT)
                && !ty.object_flags.intersects(ObjectFlags::MEMBERS_RESOLVED)
            {
                return false;
            }
            self.build_augment_filter(g);
        }
        !augment_filter_has(&self.augment_filters.bits[slot], bits)
    }

    /// The types of the slots of `augment_filters`, in slot order.
    fn augment_globals(&self) -> [TypeId; 4] {
        [
            self.global_function_type,
            self.global_callable_function_type,
            self.global_newable_function_type,
            self.global_object_type,
        ]
    }

    /// Builds the filters of `t` from the members that
    /// `resolve_object_type_members` just set, when `t` is one of the 4
    /// types. A nested resolution of `t` (a late bound name of `t` that
    /// needs `t`) sets members that the outer one then replaces, so each
    /// set builds again.
    #[inline]
    pub(crate) fn augment_members_set(&mut self, t: TypeId) {
        if self.augment_globals().contains(&t) {
            self.build_augment_filter(t);
        }
    }

    /// Builds again the filters that are built, from the current tables of
    /// their types. Go `mergeModuleAugmentation` can add names in place to
    /// the members map of Object or Function (`mergeSymbol`, checker.go:1487
    /// and :14414), and a type with no late bound members has that map as
    /// its members (`combineSymbolTables` returns it, :14331-14336).
    /// `initialize_checker` calls this after each module augmentation
    /// merge. No Go counterpart.
    pub fn rebuild_augment_filters(&mut self) {
        let of = self.augment_filters.of;
        self.augment_filters = AugmentFilters::default();
        for (slot, g) in of.into_iter().enumerate() {
            if g.is_some() && self.augment_filters.of[slot] != g {
                self.build_augment_filter(g);
            }
        }
    }

    /// Builds the filter of `g` from its members table, in each slot of
    /// `g` (with `strictBindCallApply` off, the 3 function slots are all
    /// Function), and the union when all 4 types are set and their slots
    /// are built. While `initialize_checker` has not set a type, its slot
    /// is nil, and a union then would miss its names when it is set. `g`
    /// is resolved, or not an object type: then it has no table (Go
    /// `getPropertyOfObjectType` gives nil for it), and its filter is
    /// empty.
    #[cold]
    #[inline(never)]
    fn build_augment_filter(&mut self, g: TypeId) {
        let mut bits = [0u64; 4];
        let ty = self.ty(g);
        if ty.flags.intersects(TypeFlags::OBJECT) {
            for (name, _) in self.symbols.iter(ty.as_structured_type().members) {
                let (a, b) = augment_filter_bits(&name);
                bits[a >> 6] |= 1 << (a & 63);
                bits[b >> 6] |= 1 << (b & 63);
            }
        }
        let globals = self.augment_globals();
        let filters = &mut self.augment_filters;
        for (slot, global) in globals.into_iter().enumerate() {
            if global == g {
                filters.of[slot] = g;
                filters.bits[slot] = bits;
            }
        }
        filters.all = None;
        if globals.iter().all(|global| global.is_some()) && filters.of == globals {
            let mut all = [0u64; 4];
            for slot_bits in &filters.bits {
                for (word, slot_word) in all.iter_mut().zip(slot_bits) {
                    *word |= slot_word;
                }
            }
            filters.all = Some(all);
        }
    }

    /// Drops the filters of `t` and the union at the `get_base_types`
    /// reset: the members of `t` resolve again, and
    /// `augment_members_set` builds them then.
    #[inline]
    pub(super) fn drop_augment_filter_of(&mut self, t: TypeId) {
        let filters = &mut self.augment_filters;
        for of in &mut filters.of {
            if *of == t {
                *of = TypeId::NIL;
                filters.all = None;
            }
        }
    }

    // Go: checker/checker.go:19387 getTypeOfPropertyOfType
    // Return the type of the given property in the given type, or nil if no such property exists
    pub fn get_type_of_property_of_type(&mut self, t: TypeId, name: &Name) -> TypeId {
        let prop = self.get_property_of_type_ex(
            t, name, false, /*skipObjectFunctionPropertyAugment*/
            false, /*includeTypeOnlyMembers*/
        );
        if prop.is_some() {
            return self.get_type_of_symbol(prop);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:19395 getSignaturesOfType
    pub fn get_signatures_of_type(
        &mut self,
        t: TypeId,
        kind: SignatureKind,
    ) -> SharedList<SignatureId> {
        let reduced = self.get_reduced_apparent_type(t);
        self.get_signatures_of_structured_type(reduced, kind)
    }

    // Go: checker/checker.go:19399 getSignaturesOfStructuredType
    pub fn get_signatures_of_structured_type(
        &mut self,
        t: TypeId,
        kind: SignatureKind,
    ) -> SharedList<SignatureId> {
        let ty = self.ty(t);
        if !ty.flags.intersects(TypeFlags::STRUCTURED_TYPE) {
            return SharedList::default();
        }
        // PERF: a resolved type reads its members here and the rest is out
        // of line.
        if !ty.object_flags.intersects(ObjectFlags::MEMBERS_RESOLVED) {
            return self.get_signatures_of_unresolved_structured_type(t, kind);
        }
        Self::signatures_of_resolved(ty.as_structured_type(), kind)
    }

    /// `get_signatures_of_structured_type` of a type whose members are not
    /// resolved: its resolved members.
    #[inline(never)]
    fn get_signatures_of_unresolved_structured_type(
        &mut self,
        t: TypeId,
        kind: SignatureKind,
    ) -> SharedList<SignatureId> {
        let resolved = self.resolve_structured_type_members(t);
        Self::signatures_of_resolved(resolved, kind)
    }

    /// The signatures of `kind` of resolved members.
    #[inline(always)]
    fn signatures_of_resolved(
        resolved: &StructuredType,
        kind: SignatureKind,
    ) -> SharedList<SignatureId> {
        let Some(d) = &resolved.signatures_data else {
            return SharedList::default();
        };
        let call_count = d.call_signature_count as usize;
        if kind == SignatureKind::CALL {
            return d.signatures.slice(0..call_count);
        }
        d.signatures.slice(call_count..d.signatures.len())
    }

    /// `instantiate_signatures(&get_signatures_of_type(t, kind), m)` without a
    /// copy of the source list. Resolved members never change, so the
    /// signatures are read in place, in order.
    pub fn instantiate_signatures_of_type(
        &mut self,
        t: TypeId,
        kind: SignatureKind,
        m: MapperId,
    ) -> Vec<SignatureId> {
        let t = self.get_reduced_apparent_type(t);
        if !self.ty(t).flags.intersects(TypeFlags::STRUCTURED_TYPE) {
            return Vec::new();
        }
        let resolved = self.resolve_structured_type_members(t);
        let call_count = resolved.call_signature_count() as usize;
        let range = if kind == SignatureKind::CALL {
            0..call_count
        } else {
            call_count..resolved.signatures().len()
        };
        let mut result = Vec::with_capacity(range.len());
        for i in range {
            let signature = self.ty(t).as_structured_type().signatures()[i];
            result.push(self.instantiate_signature(signature, m));
        }
        result
    }

    // Go: checker/checker.go:19413 getIndexInfosOfType
    pub fn get_index_infos_of_type(&mut self, t: TypeId) -> SharedList<IndexInfoId> {
        let reduced = self.get_reduced_apparent_type(t);
        self.get_index_infos_of_structured_type(reduced)
    }

    // Go: checker/checker.go:19417 getIndexInfosOfStructuredType
    pub fn get_index_infos_of_structured_type(&mut self, t: TypeId) -> SharedList<IndexInfoId> {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::STRUCTURED_TYPE) {
            // PERF: as in `get_signatures_of_structured_type`.
            if !ty.object_flags.intersects(ObjectFlags::MEMBERS_RESOLVED) {
                return self.get_index_infos_of_unresolved_structured_type(t);
            }
            return ty.as_structured_type().index_infos_list();
        }
        SharedList::default()
    }

    /// `get_index_infos_of_structured_type` of a type whose members are not
    /// resolved: its resolved members.
    #[inline(never)]
    fn get_index_infos_of_unresolved_structured_type(
        &mut self,
        t: TypeId,
    ) -> SharedList<IndexInfoId> {
        self.resolve_structured_type_members(t).index_infos_list()
    }

    // Go: checker/checker.go:19426 getIndexInfoOfType
    // Return the indexing info of the given kind in the given type. Creates synthetic union index types when necessary and
    // maps primitive types and type parameters are to their apparent types.
    pub fn get_index_info_of_type(&mut self, t: TypeId, key_type: TypeId) -> IndexInfoId {
        let index_infos = self.get_index_infos_of_type(t);
        self.find_index_info(&index_infos, key_type)
    }

    // Go: checker/checker.go:19432 getIndexTypeOfType
    // Return the index type of the given kind in the given type. Creates synthetic union index types when necessary and
    // maps primitive types and type parameters are to their apparent types.
    pub fn get_index_type_of_type(&mut self, t: TypeId, key_type: TypeId) -> TypeId {
        let info = self.get_index_info_of_type(t, key_type);
        if info.is_some() {
            return self.index_info(info).value_type;
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:19440 getIndexTypeOfTypeEx
    pub fn get_index_type_of_type_ex(
        &mut self,
        t: TypeId,
        key_type: TypeId,
        default_type: TypeId,
    ) -> TypeId {
        let result = self.get_index_type_of_type(t, key_type);
        if result.is_some() {
            return result;
        }
        default_type
    }

    // Go: checker/checker.go:19447 getApplicableIndexInfo
    pub fn get_applicable_index_info(&mut self, t: TypeId, key_type: TypeId) -> IndexInfoId {
        let index_infos = self.get_index_infos_of_type(t);
        self.find_applicable_index_info(&index_infos, key_type)
    }

    // Go: checker/checker.go:19451 getApplicableIndexInfoForName
    pub fn get_applicable_index_info_for_name(&mut self, t: TypeId, name: &str) -> IndexInfoId {
        if is_late_bound_name(name) {
            let es_symbol_type = self.es_symbol_type;
            return self.get_applicable_index_info(t, es_symbol_type);
        }
        let key_type = self.get_string_literal_type(name);
        self.get_applicable_index_info(t, key_type)
    }

    // Go: checker/checker.go:19458 findApplicableIndexInfo
    pub fn find_applicable_index_info(
        &mut self,
        index_infos: &[IndexInfoId],
        key_type: TypeId,
    ) -> IndexInfoId {
        // Index signatures for type 'string' are considered only when no other index signatures apply.
        let mut string_index_info = IndexInfoId::NIL;
        // PORT: most types have a few index infos, so the lists stay on the
        // stack.
        let mut applicable_infos: SmallVec<[IndexInfoId; 8]> = SmallVec::new();
        for &info in index_infos {
            let info_key_type = self.index_info(info).key_type;
            if info_key_type == self.string_type {
                string_index_info = info;
            } else if self.is_applicable_index_type(key_type, info_key_type) {
                applicable_infos.push(info);
            }
        }
        // When more than one index signature is applicable we create a synthetic IndexInfo. Instead of computing
        // the intersected key type, we just use unknownType for the key type as nothing actually depends on the
        // keyType property of the returned IndexInfo.
        match applicable_infos.len() {
            0 => {
                let string_type = self.string_type;
                if string_index_info.is_some()
                    && self.is_applicable_index_type(key_type, string_type)
                {
                    return string_index_info;
                }
                IndexInfoId::NIL
            }
            1 => applicable_infos[0],
            _ => {
                let mut is_readonly = true;
                let mut types: SmallVec<[TypeId; 8]> =
                    SmallVec::with_capacity(applicable_infos.len());
                for &info in &applicable_infos {
                    types.push(self.index_info(info).value_type);
                    if !self.index_info(info).is_readonly {
                        is_readonly = false;
                    }
                }
                let unknown_type = self.unknown_type;
                let value_type = self.get_intersection_type(&types);
                self.new_index_info(unknown_type, value_type, is_readonly, Node::NIL, &[])
            }
        }
    }

    // Go: checker/checker.go:19493 isApplicableIndexType
    pub fn is_applicable_index_type(&mut self, source: TypeId, target: TypeId) -> bool {
        // A 'string' index signature applies to types assignable to 'string' or 'number', and a 'number' index
        // signature applies to types assignable to 'number', `${number}` and numeric string literal types.
        if self.is_type_assignable_to(source, target) {
            return true;
        }
        if target == self.string_type {
            let number_type = self.number_type;
            if self.is_type_assignable_to(source, number_type) {
                return true;
            }
        }
        target == self.number_type
            && (source == self.numeric_string_type
                || self.ty(source).flags.intersects(TypeFlags::STRING_LITERAL)
                    && is_numeric_literal_name(self.get_string_literal_value_ref(source)))
    }
}

/// PERF (propfilt1): 256-bit filters of the member names of the 4 types
/// that `get_property_of_type_ex` falls back to, 2 bits for each name
/// (`augment_filter_bits`). No Go counterpart.
#[derive(Clone, Copy, Default)]
pub struct AugmentFilters {
    /// For each slot (`AUGMENT_FUNCTION` and the others), the type that
    /// `bits` holds the names of. Nil while the slot has no filter.
    pub of: [TypeId; 4],
    pub bits: [[u64; 4]; 4],
    /// The union of the 4 filters, once all 4 are built.
    pub all: Option<[u64; 4]>,
}

/// The slots of `Checker::augment_filters`: Go `globalFunctionType`,
/// `globalCallableFunctionType`, `globalNewableFunctionType` and
/// `globalObjectType`.
pub const AUGMENT_FUNCTION: usize = 0;
pub const AUGMENT_CALLABLE: usize = 1;
pub const AUGMENT_NEWABLE: usize = 2;
pub const AUGMENT_OBJECT: usize = 3;

/// The two bits of `name` in an `AugmentFilters` filter, from its id.
/// Equal texts have one id.
#[inline]
pub(crate) fn augment_filter_bits(name: &Name) -> (usize, usize) {
    let mixed = name.id().wrapping_mul(0x9E37_79B9);
    ((mixed >> 24) as usize, ((mixed >> 16) & 255) as usize)
}

/// False when `filter` rejects the name with `bits`.
#[inline]
pub(crate) fn augment_filter_has(filter: &[u64; 4], (a, b): (usize, usize)) -> bool {
    filter[a >> 6] & (1 << (a & 63)) != 0 && filter[b >> 6] & (1 << (b & 63)) != 0
}

#[cfg(test)]
mod augment_filter_tests {
    use super::*;

    /// The types of the type aliases of `a.ts`, in source order. Each
    /// scenario declares the same 10 aliases, so every lookup runs on a
    /// plain object, a callable, a newable, a type with both signatures,
    /// a class constructor, `Function`, `Object`, an array, `{}` and a
    /// primitive (its apparent type).
    const ALIASES: &str = r#"
type T0 = { a: number };
type T1 = () => void;
type T2 = new () => {};
type T3 = { (): void; new (): {} };
type T4 = typeof K;
type T5 = Function;
type T6 = Object;
type T7 = string[];
type T8 = {};
type T9 = string;
"#;

    /// Loads `files` with the `compilerOptions` body `options`, checks
    /// `a.ts`, and calls `f` on its checker with the codes of its
    /// diagnostics and the types of its type aliases. Each call writes its
    /// files in a temp dir of its own.
    pub(super) fn with_checked_a<R>(
        files: &[(&str, String)],
        options: &str,
        f: impl FnOnce(&mut Checker, Vec<i32>, Vec<TypeId>) -> R,
    ) -> R {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "submilli_tsc_augfilter_{}_{call}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        let list: Vec<String> = files.iter().map(|(name, _)| format!("{name:?}")).collect();
        std::fs::write(
            dir.join("tsconfig.json"),
            format!(
                r#"{{ "compilerOptions": {{ {options} }}, "files": [{}] }}"#,
                list.join(", ")
            ),
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let program = crate::program::load_input(
            crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()).unwrap(),
        )
        .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
        let _ = std::fs::remove_dir_all(&dir);
        let ast = program.ast();
        let mut pool = CheckerPool::new(&program);
        let file = crate::program::source_files(&program)
            .into_iter()
            .find(|&file| source_file_info(ast, file).file_name.ends_with("/a.ts"))
            .expect("a.ts is not in the program");
        let result = crate::program::with_type_checker_for_file(&mut pool, file, move |checker| {
            let codes = checker
                .get_diagnostics_exported(file)
                .iter()
                .map(|d| d.code)
                .collect();
            let types = file
                .statements(ast)
                .iter()
                .filter(|s| s.kind(ast) == SyntaxKind::TypeAliasDeclaration)
                .map(|alias| checker.get_type_from_type_node(alias.type_(ast)))
                .collect();
            f(checker, codes, types)
        });
        result
    }

    /// Go `getPropertyOfTypeEx(t, name, false, false)` for a type whose
    /// apparent type is an object type, with the two lookups of
    /// checker.go:19326-19341 always made.
    fn property_of_object_type(c: &mut Checker, t: TypeId, name: &Name) -> SymbolId {
        let own = c.get_property_of_type_ex(t, name, true, false);
        if own.is_some() {
            return own;
        }
        let t = c.get_reduced_apparent_type(t);
        let resolved = c.resolve_structured_type_members(t);
        let (calls, constructs) = (
            resolved.call_signatures().len(),
            resolved.construct_signatures().len(),
        );
        let function_type = if t == c.any_function_type {
            c.global_function_type
        } else if calls != 0 {
            c.global_callable_function_type
        } else if constructs != 0 {
            c.global_newable_function_type
        } else {
            TypeId::NIL
        };
        if function_type.is_some() {
            let symbol = c.get_property_of_object_type(function_type, name);
            if symbol.is_some() {
                return symbol;
            }
        }
        let object = c.global_object_type;
        c.get_property_of_object_type(object, name)
    }

    /// The names to look up: the members of the 4 filter types, every
    /// global and the members and exports of each, `extra`, and 256 names
    /// that no declaration has.
    fn names_to_try(c: &Checker, extra: &[&str]) -> Vec<Name> {
        let mut seen = FxHashSet::default();
        let mut names = Vec::new();
        let mut add = |name: Name| {
            if seen.insert(name.id()) {
                names.push(name);
            }
        };
        for g in [
            c.global_function_type,
            c.global_callable_function_type,
            c.global_newable_function_type,
            c.global_object_type,
        ] {
            for (name, _) in c.symbols.entries(c.ty(g).as_structured_type().members) {
                add(name);
            }
        }
        for (name, symbol) in c.symbols.entries(c.globals) {
            add(name);
            for table in [c.sym(symbol).members, c.sym(symbol).exports] {
                for (member, _) in c.symbols.entries(table) {
                    add(member);
                }
            }
        }
        for &text in extra {
            add(c.ast.names.intern(text));
        }
        for i in 0..256 {
            add(c.ast.names.intern(&format!("noSuchMember{i}")));
        }
        names
    }

    /// True when each slot of `augment_filters` holds the filter of its
    /// type, and the union is built.
    fn all_filters_built(c: &Checker) -> bool {
        c.augment_filters.of == c.augment_globals() && c.augment_filters.all.is_some()
    }

    /// Resolves the 4 filter types by lookups that Go makes too, then
    /// misses once on each kind of type, so the 4 filters are built.
    fn build_filter(c: &mut Checker, types: &[TypeId]) {
        let (plain, callable, newable) = (types[0], types[1], types[2]);
        let miss = c.ast.names.intern("noSuchMember0");
        for t in [callable, newable, c.any_function_type, plain] {
            c.get_property_of_type(t, &c.ast.names.intern("toString"));
            assert!(c.get_property_of_type_ex(t, &miss, false, false).is_nil());
        }
        assert!(all_filters_built(c), "the filters are not built");
    }

    /// Every name on every alias type (and on Go's any function type) gives
    /// Go's symbol. Returns how many names the filters reject on a
    /// callable, so a test can check that it skipped lookups.
    fn assert_lookups_match_go(c: &mut Checker, types: &[TypeId], extra: &[&str]) -> usize {
        build_filter(c, types);
        let names = names_to_try(c, extra);
        let mut all = types.to_vec();
        all.push(c.any_function_type);
        for &t in &all {
            let apparent = c.get_reduced_apparent_type(t);
            assert!(c.ty(apparent).flags.intersects(TypeFlags::OBJECT));
            for name in &names {
                let want = property_of_object_type(c, t, name);
                let got = c.get_property_of_type_ex(t, name, false, false);
                assert_eq!(got, want, "{:?} on type {t:?}", c.ast.names.text(&name));
            }
        }
        assert!(all_filters_built(c), "a filter was dropped");
        names
            .iter()
            .filter(|name| c.augment_lookups_miss(types[1], name))
            .count()
    }

    /// True when `name` on `t` is found and declared in `a.ts` or `b.ts`.
    fn found_in_test_file(ast: &Ast, c: &mut Checker, t: TypeId, name: &str) -> bool {
        let name = ast.names.intern(name);
        let symbol = c.get_property_of_type_ex(t, &name, false, false);
        symbol.is_some()
            && c.sym(symbol).declarations.iter().any(|d| {
                let file_name = source_file_file_name(ast, get_source_file_of_node(ast, *d));
                file_name.ends_with("/a.ts") || file_name.ends_with("/b.ts")
            })
    }

    const STRICT: &str = r#""strict": true, "target": "es2020", "types": []"#;

    /// `declare global` adds a member to each of the 4 types. The filter
    /// holds them, so a plain object, a callable and a newable find them
    /// through the fallback.
    #[test]
    fn filter_keeps_global_augmentations() {
        let a = format!(
            r#"export {{}};
declare global {{
    interface Object {{ objAug(): void }}
    interface Function {{ fnAug: number }}
    interface CallableFunction {{ callAug: string }}
    interface NewableFunction {{ newAug: boolean }}
}}
declare const plain: {{ a: number }};
declare const call: () => void;
declare const ctor: new () => {{}};
declare const both: {{ (): void; new (): {{}} }};
declare class K {{ static s: number }}
declare const u: {{ a: number }} | {{ b: number }};
call.apply; ctor.bind; plain.toString;
if ("a" in u) {{}}
plain.objAug(); call.objAug(); call.fnAug; call.callAug;
ctor.newAug; ctor.fnAug; ctor.objAug(); both.callAug; K.newAug; K.fnAug;
plain.absentMember;
{ALIASES}"#
        );
        let (codes, rejected, found) = with_checked_a(&[("a.ts", a)], STRICT, |c, codes, types| {
            let ast = c.ast;
            let found = [
                (types[0], "objAug"),
                (types[1], "objAug"),
                (types[1], "fnAug"),
                (types[1], "callAug"),
                (types[2], "newAug"),
                (types[2], "fnAug"),
                (types[4], "newAug"),
                (types[5], "objAug"),
                (types[9], "objAug"),
            ]
            .map(|(t, name)| found_in_test_file(ast, c, t, name));
            let extra = ["objAug", "fnAug", "callAug", "newAug", "absentMember"];
            (codes, assert_lookups_match_go(c, &types, &extra), found)
        });
        // Go N gives only TS2339 for `absentMember`.
        assert_eq!(codes, [2339]);
        assert_eq!(found, [true; 9]);
        assert!(rejected > 128, "the filter rejected {rejected} names");
    }

    /// A script merges members into the global interfaces, also with late
    /// bound names (`[fnKey]`, `[objKey]`). The filter holds the merged
    /// tables.
    #[test]
    fn filter_keeps_merged_and_late_bound_members() {
        let b = r#"interface Object { scriptObj: number }
interface Function { scriptFn(): void }
declare const fnKey: unique symbol;
declare const objKey: unique symbol;
interface Function { [fnKey]: number }
interface Object { [objKey]: string }
"#;
        let a = format!(
            r#"export {{}};
declare const plain: {{ a: number }};
declare const call: () => void;
declare const ctor: new () => {{}};
declare class K {{ static s: number }}
call.apply; ctor.bind; plain.toString;
const n: number = call[fnKey];
const m: number = ctor[fnKey];
const s: string = plain[objKey];
const t: string = call[objKey];
plain.scriptObj; call.scriptFn(); call.scriptObj; K.scriptFn();
{ALIASES}"#
        );
        let (codes, rejected, found) = with_checked_a(
            &[("a.ts", a), ("b.ts", b.to_string())],
            STRICT,
            |c, codes, types| {
                let ast = c.ast;
                let found = [
                    (types[0], "scriptObj"),
                    (types[1], "scriptFn"),
                    (types[1], "scriptObj"),
                    (types[2], "scriptFn"),
                ]
                .map(|(t, name)| found_in_test_file(ast, c, t, name));
                let extra = ["scriptObj", "scriptFn"];
                (codes, assert_lookups_match_go(c, &types, &extra), found)
            },
        );
        assert_eq!(codes, Vec::<i32>::new());
        assert_eq!(found, [true; 4]);
        assert!(rejected > 128, "the filter rejected {rejected} names");
    }

    /// With `strictBindCallApply` off, CallableFunction and NewableFunction
    /// are the Function type, and the es5 lib has no `Symbol` members.
    #[test]
    fn filter_follows_lib_es5_without_strict_bind_call_apply() {
        let a = format!(
            r#"export {{}};
declare global {{
    interface Function {{ fnAug: number }}
}}
declare const plain: {{ a: number }};
declare const call: () => void;
declare const ctor: new () => {{}};
declare class K {{ static s: number }}
call.apply; ctor.bind; plain.toString;
call.fnAug; ctor.fnAug; K.fnAug; plain.fnAug;
{ALIASES}"#
        );
        let options = r#""strict": true, "strictBindCallApply": false, "target": "es2015", "lib": ["es5"], "types": []"#;
        let (codes, rejected, same) = with_checked_a(&[("a.ts", a)], options, |c, codes, types| {
            let same = c.global_callable_function_type == c.global_function_type
                && c.global_newable_function_type == c.global_function_type;
            (codes, assert_lookups_match_go(c, &types, &["fnAug"]), same)
        });
        // Go N gives only TS2339 for `plain.fnAug`.
        assert_eq!(codes, [2339]);
        assert!(same);
        assert!(rejected > 128, "the filter rejected {rejected} names");
    }

    /// With `noLib`, the globals come from a file of the project. There
    /// NewableFunction is a type alias, so Go `getGlobalType` gives the
    /// empty object type, which has no members.
    #[test]
    fn filter_follows_no_lib_globals() {
        let globals = r#"interface Object { o1: number }
interface Function { f1: number }
interface CallableFunction extends Function { c1: number }
interface Array<T> { length: number }
interface String {}
interface Boolean {}
interface Number {}
interface RegExp {}
interface IArguments {}
type NewableFunction = { n1: number }
"#;
        let a = format!(
            r#"export {{}};
declare const plain: {{ a: number }};
declare const call: () => void;
declare const ctor: new () => {{}};
declare class K {{ static s: number }}
call.c1; call.f1; call.o1; ctor.o1; plain.o1;
ctor.f1; ctor.n1;
{ALIASES}"#
        );
        let options = r#""strict": true, "noLib": true, "target": "es2020", "types": []"#;
        let (codes, rejected, empty) = with_checked_a(
            &[("a.ts", a), ("globals.d.ts", globals.to_string())],
            options,
            |c, codes, types| {
                let empty = c.global_newable_function_type == c.empty_object_type;
                (
                    codes,
                    assert_lookups_match_go(c, &types, &["o1", "f1", "c1", "n1"]),
                    empty,
                )
            },
        );
        // Go N gives TS2339 for `ctor.f1` and `ctor.n1` (and TS2316 in
        // globals.d.ts).
        assert_eq!(codes, [2339, 2339]);
        assert!(empty);
        assert!(rejected > 128, "the filter rejected {rejected} names");
    }

    /// When the members of Function are set again (the outer resolution
    /// of a nested one, here with a member added to the declared table),
    /// its filter is built again from the new table. The `get_base_types`
    /// reset drops the filter of its type.
    #[test]
    fn filter_follows_members_changes() {
        let a = format!(
            r#"export {{}};
declare class K {{ static s: number }}
{ALIASES}"#
        );
        let (added_found, reset_dropped) = with_checked_a(&[("a.ts", a)], STRICT, |c, _, types| {
            build_filter(c, &types);
            let function = c.global_function_type;
            // A name that the filters reject (ids, and so bits, depend on
            // intern order).
            let any_function = c.any_function_type;
            let added = (0..)
                .map(|i| c.ast.names.intern(&format!("addedLater{i}")))
                .find(|name| c.augment_lookups_miss(any_function, name))
                .unwrap();
            let table = c
                .symbols
                .clone_table(c.ty(function).as_interface_type().declared_members);
            let symbol = c.new_symbol(SymbolFlags::PROPERTY, added);
            c.symbols.set(table, &added, symbol);
            c.ty_mut(function).as_interface_type_mut().declared_members = table;
            let flags = c
                .ty(function)
                .object_flags
                .without(ObjectFlags::MEMBERS_RESOLVED);
            c.ty_mut(function).object_flags = flags;
            c.resolve_structured_type_members(function);
            assert!(all_filters_built(c));
            assert!(!c.augment_lookups_miss(any_function, &added));
            let added_found =
                c.get_property_of_type_ex(any_function, &added, false, false) == symbol;

            build_filter(c, &types);
            let callable = c.global_callable_function_type;
            c.ty_mut(callable)
                .as_interface_type_mut()
                .base_types_resolved = false;
            c.ty_mut(callable)
                .as_interface_type_mut()
                .resolved_base_types = SharedList::default();
            c.get_base_types(callable);
            let reset_dropped = c.augment_filters.of[AUGMENT_CALLABLE].is_nil()
                && c.augment_filters.all.is_none()
                && !c
                    .ty(callable)
                    .object_flags
                    .intersects(ObjectFlags::MEMBERS_RESOLVED);
            assert_lookups_match_go(c, &types, &[c.ast.names.text(&added)]);
            (added_found, reset_dropped)
        });
        assert!(added_found);
        assert!(reset_dropped);
    }

    /// While NewableFunction is not resolved, misses on a callable and on
    /// a plain object use the filters of the resolved types, with no union,
    /// and build nothing again. A miss on a newable makes Go's lookups,
    /// which resolve NewableFunction and so build only its filter, and the
    /// union.
    #[test]
    fn filter_of_each_type_is_built_once() {
        let a = r#"export {};
type T0 = { a: number };
type T1 = () => void;
type T2 = new () => {};
"#;
        with_checked_a(&[("a.ts", a.to_string())], STRICT, |c, _, types| {
            let (plain, callable, newable) = (types[0], types[1], types[2]);
            let newable_function = c.global_newable_function_type;
            let resolved = |c: &Checker| {
                c.ty(newable_function)
                    .object_flags
                    .intersects(ObjectFlags::MEMBERS_RESOLVED)
            };
            assert!(!resolved(c), "NewableFunction is resolved too early");
            let miss = c.ast.names.intern("noSuchMember0");
            for t in [callable, plain] {
                c.get_property_of_type(t, &c.ast.names.intern("toString"));
                assert!(c.get_property_of_type_ex(t, &miss, false, false).is_nil());
            }
            let of = c.augment_filters.of;
            assert_eq!(of[AUGMENT_CALLABLE], c.global_callable_function_type);
            assert_eq!(of[AUGMENT_OBJECT], c.global_object_type);
            assert!(of[AUGMENT_NEWABLE].is_nil());
            assert!(c.augment_filters.all.is_none());
            // A new build would write the real bits over these.
            for slot in [AUGMENT_CALLABLE, AUGMENT_OBJECT] {
                c.augment_filters.bits[slot] = [!0; 4];
            }
            for i in 0..64 {
                let miss = c.ast.names.intern(&format!("noSuchMember{i}"));
                for t in [plain, callable] {
                    assert!(c.get_property_of_type_ex(t, &miss, false, false).is_nil());
                }
            }
            assert!(!resolved(c));
            assert!(
                c.get_property_of_type_ex(newable, &miss, false, false)
                    .is_nil()
            );
            assert!(
                resolved(c),
                "the newable miss did not resolve NewableFunction"
            );
            assert!(all_filters_built(c));
            for slot in [AUGMENT_CALLABLE, AUGMENT_OBJECT] {
                assert_eq!(
                    c.augment_filters.bits[slot], [!0; 4],
                    "slot {slot} was built again"
                );
            }
        });
    }

    /// The union waits for all 4 types (R183 reviewer item 2).
    /// `initialize_checker` sets Object before Function, CallableFunction
    /// and NewableFunction (Go checker.go:1364-1367). A filter of Object
    /// built between them must not make a union of Object's names alone:
    /// once Function is set, the lookups of its names would skip it.
    #[test]
    fn union_waits_for_all_4_types() {
        let a = r#"export {};
type T0 = { a: number };
type T1 = () => void;
type T2 = new () => {};
"#;
        let (early_union, skipped) =
            with_checked_a(&[("a.ts", a.to_string())], STRICT, |c, _, types| {
                build_filter(c, &types);
                let globals = c.augment_globals();
                c.global_function_type = TypeId::NIL;
                c.global_callable_function_type = TypeId::NIL;
                c.global_newable_function_type = TypeId::NIL;
                c.augment_filters = AugmentFilters::default();
                c.build_augment_filter(globals[AUGMENT_OBJECT]);
                let early_union = c.augment_filters.all.is_some();
                c.global_function_type = globals[AUGMENT_FUNCTION];
                c.global_callable_function_type = globals[AUGMENT_CALLABLE];
                c.global_newable_function_type = globals[AUGMENT_NEWABLE];
                let function = c.ty(globals[AUGMENT_FUNCTION]).as_structured_type().members;
                let names: Vec<Name> = c.symbols.iter(function).map(|(name, _)| name).collect();
                let any_function = c.any_function_type;
                let ast = c.ast;
                let skipped: Vec<String> = names
                    .iter()
                    .filter(|name| c.augment_lookups_miss(any_function, name))
                    .map(|name| ast.names.text(name).to_string())
                    .collect();
                assert_lookups_match_go(c, &types, &[]);
                (early_union, skipped)
            });
        assert!(!early_union, "a union of Object's names alone");
        assert_eq!(skipped, Vec::<String>::new());
    }

    /// The source of 40 names `{prefix}0` to `{prefix}39` that a module
    /// augmentation adds to `iface`, and of an assignment of `value` to a
    /// type with each name, which needs the name on the apparent type of
    /// `value`.
    fn late_members(iface: &str, prefix: &str, value: &str) -> (String, String) {
        let decls = (0..40)
            .map(|i| format!("  interface {iface} {{ {prefix}{i}: number }}\n"))
            .collect();
        let uses = (0..40)
            .map(|i| format!("const s{i}: {{ {prefix}{i}: number }} = {value};\n"))
            .collect();
        (decls, uses)
    }

    /// Checks `a.ts` of `files` with `options` and the commonjs module.
    /// Gives the codes of `a.ts`, the types that the 4 slots hold, the 4
    /// types, and whether the union is built.
    fn check_augmentation(
        files: &[(&str, String)],
        options: &str,
    ) -> (Vec<i32>, [TypeId; 4], [TypeId; 4], bool) {
        let options = format!(r#"{options}, "module": "commonjs""#);
        with_checked_a(files, &options, |c, codes, _| {
            let filters = c.augment_filters;
            (
                codes,
                filters.of,
                c.augment_globals(),
                filters.all.is_some(),
            )
        })
    }

    /// `x.ts` with an `export=` whose check resolves Object (and with
    /// `calls`, the function types), so their filters are built in the
    /// module augmentation loop of `initialize_checker`.
    fn x_ts(calls: bool) -> (&'static str, String) {
        let text = if calls {
            r#"declare function f(): void;
declare class C {}
declare const p: { a: number };
const o = { r1: f.call, r2: C.apply, r3: p.toString, r4: p.missingX };
export = o.r1;
"#
        } else {
            r#"declare const p: { a: number };
const o = { r3: p.toString };
export = o.r3;
"#
        };
        ("x.ts", text.to_string())
    }

    fn g_ts() -> (&'static str, String) {
        ("g.ts", "export = globalThis;\n".to_string())
    }

    /// The augmentation of `./x` resolves Object, then the augmentation of
    /// `./g` (`export = globalThis`) adds 3 names to the members of the
    /// merged Object in place (Go `mergeSymbol`, checker.go:1487 and
    /// :14414). The filter is built again with them.
    #[test]
    fn filter_follows_augmentation_merged_into_object() {
        let a = r#"import "./x";
import "./g";
declare global { interface Object { a1: number } }
declare module "./x" { interface Q {} }
declare module "./g" { interface Object { late1: number; late2: number; late3: number } }
declare const p2: { b: number };
const s1: { late1: number } = p2;
const s2 = p2["late2"];
const s3: { late3: number } = p2;
"#;
        let files = [("a.ts", a.to_string()), x_ts(false), g_ts()];
        let (codes, of, globals, _) = check_augmentation(&files, STRICT);
        // Go N gives only TS2671 for `./x`.
        assert_eq!(codes, [2671]);
        assert_eq!(of[AUGMENT_OBJECT], globals[AUGMENT_OBJECT]);
    }

    /// As above with 40 names, after the check of `./x` resolved all 4
    /// types, so lookups test the union.
    #[test]
    fn union_follows_augmentation_merged_into_object() {
        let (decls, uses) = late_members("Object", "zq", "p2");
        let reads: Vec<String> = (0..40).map(|i| format!("p2[\"zq{i}\"]")).collect();
        let a = format!(
            r#"import "./x";
import "./g";
declare global {{
  interface Object {{ a1: number }}
  interface Function {{ f1: number }}
}}
declare module "./x" {{ interface Q {{ q: number }} }}
declare module "./g" {{
{decls}}}
declare const p2: {{ b: number }};
export const r = [{}];
{uses}"#,
            reads.join(", ")
        );
        let files = [("a.ts", a), x_ts(true), g_ts()];
        let (codes, of, globals, all) = check_augmentation(&files, STRICT);
        // Go N gives only TS2671 for `./x` (and TS2339 in `x.ts`).
        assert_eq!(codes, [2671]);
        assert_eq!(of, globals);
        assert!(all);
    }

    /// As above when only Object is resolved, so lookups test its filter
    /// alone.
    #[test]
    fn object_filter_follows_augmentation_merged_into_object() {
        let (decls, uses) = late_members("Object", "zq", "p2");
        let a = format!(
            r#"import "./x";
import "./g";
declare global {{ interface Object {{ a1: number }} }}
declare module "./x" {{ interface Q {{ q: number }} }}
declare module "./g" {{
{decls}}}
declare const p2: {{ b: number }};
{uses}"#
        );
        let files = [("a.ts", a), x_ts(false), g_ts()];
        let (codes, of, globals, all) = check_augmentation(&files, STRICT);
        // Go N gives only TS2671 for `./x`.
        assert_eq!(codes, [2671]);
        assert_eq!(of[AUGMENT_OBJECT], globals[AUGMENT_OBJECT]);
        assert!(!all);
    }

    /// The augmentation adds 40 names to Function. With the es5 lib and
    /// `strictBindCallApply` off, the 3 function slots are all Function.
    #[test]
    fn function_filter_follows_augmentation_merged_into_function() {
        let (decls, uses) = late_members("Function", "fq", "f2");
        let a = format!(
            r#"import "./x";
import "./g";
declare global {{ interface Function {{ f1: number }} }}
declare module "./x" {{ interface Q {{ q: number }} }}
declare module "./g" {{
{decls}}}
declare function f2(): void;
{uses}"#
        );
        let (_, x) = x_ts(true);
        let x = x.replace("export =", "const t1: { fx1: number } = f;\nexport =");
        let files = [("a.ts", a), ("x.ts", x), g_ts()];
        let options = r#""strict": true, "strictBindCallApply": false, "target": "es2015", "lib": ["es5"], "types": []"#;
        let (codes, of, globals, _) = check_augmentation(&files, options);
        // Go N gives only TS2671 for `./x` (and TS2322 and TS2339 in
        // `x.ts`).
        assert_eq!(codes, [2671]);
        assert_eq!(globals[..3], [globals[AUGMENT_FUNCTION]; 3]);
        assert_eq!(of[..3], globals[..3]);
    }

    /// The augmented module is ambient: `declare module "glob" { export =
    /// globalThis; }`.
    #[test]
    fn filter_follows_augmentation_of_ambient_module() {
        let (decls, uses) = late_members("Object", "zq", "p2");
        let a = format!(
            r#"import "./x";
import "glob";
declare global {{ interface Object {{ a1: number }} }}
declare module "./x" {{ interface Q {{ q: number }} }}
declare module "glob" {{
{decls}}}
declare const p2: {{ b: number }};
{uses}"#
        );
        let ambient = r#"declare module "glob" { export = globalThis; }"#;
        let files = [("amb.d.ts", ambient.to_string()), ("a.ts", a), x_ts(false)];
        let (codes, of, globals, _) = check_augmentation(&files, STRICT);
        // Go N gives only TS2671 for `./x`.
        assert_eq!(codes, [2671]);
        assert_eq!(of[AUGMENT_OBJECT], globals[AUGMENT_OBJECT]);
    }

    /// Skeptic program e25 (propfilt1-skeptic-c, R183 reviewer item 3).
    /// The merge of `./x` resolves Object (its `export=` reads
    /// `p.toString`), the merge of `./g` (`export = globalThis`) adds
    /// `late1` and `late2` to the members of Object in place, and the merge
    /// of `./y` then reads them. So the filter must be built again after
    /// each merge, not once after the loop (mutant M2).
    #[test]
    fn filter_follows_each_module_augmentation_merge() {
        let a = r#"import "./x";
import "./y";
import "./g";
declare global { interface Object { a1: number } }
declare module "./x" { interface Q {} }
declare module "./g" { interface Object { late1: number; late2: number } }
declare module "./y" { interface R {} }
export {};
"#;
        let x = r#"declare const p: { a: number };
const o = { s: p.toString };
export = o.s;
"#;
        let y = r#"declare const q: { a: number };
const o = { s: q["late1"], t: q satisfies { late2: number }, u: q["missingY"] };
export = o.s;
"#;
        let files = [
            ("a.ts", a.to_string()),
            ("x.ts", x.to_string()),
            ("y.ts", y.to_string()),
            g_ts(),
        ];
        let (a_codes, y_codes) = with_checked_a(&files, STRICT, |c, codes, _| {
            let ast = c.ast;
            let y = c
                .files
                .iter()
                .copied()
                .find(|&file| source_file_file_name(ast, file).ends_with("/y.ts"))
                .expect("y.ts is not in the program");
            let y_codes: Vec<i32> = c
                .get_diagnostics_exported(y)
                .iter()
                .map(|d| d.code)
                .collect();
            (codes, y_codes)
        });
        // Go N (tsgo-oracle-673a5f17d713): TS2671 for `./x` and `./y`, and
        // in `y.ts` only TS7053 for `missingY`, and TS1203 for its `export =`
        // now that `module` is ESNext (D-049).
        assert_eq!(a_codes, [2671, 2671]);
        assert_eq!(y_codes, [7053, 1203]);
    }
}

#[cfg(test)]
mod object_literal_name_tests {
    use super::augment_filter_tests::with_checked_a;
    use super::*;

    /// Duplicate names in object literals (`check_grammar_object_literal_expression`
    /// keyed by `get_effective_property_name_key`): an identifier, a string,
    /// a numeric name, a computed literal, a computed const name and a
    /// unique symbol with one text are one key, with up to 8 names inline
    /// (o11) and after the ninth name (o12).
    #[test]
    fn object_literal_duplicate_names_are_one_key() {
        let a = r#"const K = "c";
const K2 = "k8";
declare const sym: unique symbol;
const h = 1;
export const o1 = { a: 1, "a": 2 };
export const o2 = { "b": 1, ["b"]: 2 };
export const o3 = { c: 1, [K]: 2 };
export const o4 = { 1: 0, "1": 0, [1]: 0 };
export const o5 = { get d() { return 1; }, set "d"(v: number) {} };
export const o6 = { get ["e"]() { return 1; }, get e() { return 2; } };
export const o7 = { f() {}, ["f"]() {} };
export const o8 = { g: 1, get "g"() { return 1; } };
export const o9 = { [sym]: 1, [sym]: 2 };
export const o10 = { h, h };
export const o11 = { m0: 0, m1: 0, m2: 0, m3: 0, m4: 0, m5: 0, m6: 0, m7: 0, "m0": 0 };
export const o12 = { k0: 0, k1: 0, k2: 0, k3: 0, k4: 0, k5: 0, k6: 0, k7: 0, k8: 0, k9: 0, "k2": 0, [K2]: 0 };
"#;
        let files = [("a.ts", a.to_string())];
        let options = r#""strict": true, "noEmit": true, "target": "es2022", "module": "commonjs""#;
        let lines = with_checked_a(&files, options, |c, _, _| {
            let program = c.program;
            let ast = c.ast;
            let file = c
                .files
                .iter()
                .copied()
                .find(|&file| source_file_file_name(ast, file).ends_with("/a.ts"))
                .expect("a.ts is not in the program");
            let diags = crate::program::get_semantic_diagnostics_with_checker(program, c, file);
            crate::program::sort_and_deduplicate_diagnostics(ast, diags)
                .iter()
                .map(|d| {
                    let text = crate::program::format_diagnostic(program, d);
                    text[text.find("a.ts(").expect("a.ts diagnostic")..]
                        .trim_end()
                        .to_string()
                })
                .collect::<Vec<_>>()
        });
        // Go: `tsgo-oracle-fed0bf24149f -p tsconfig.json --pretty false` on
        // a.ts with these options.
        let go = [
            "a.ts(5,27): error TS1117: An object literal cannot have multiple properties with the same name.",
            "a.ts(6,29): error TS1117: An object literal cannot have multiple properties with the same name.",
            "a.ts(7,27): error TS1117: An object literal cannot have multiple properties with the same name.",
            "a.ts(8,27): error TS1117: An object literal cannot have multiple properties with the same name.",
            "a.ts(8,35): error TS1117: An object literal cannot have multiple properties with the same name.",
            "a.ts(10,25): error TS2300: Duplicate identifier '[\"e\"]'.",
            "a.ts(10,52): error TS1118: An object literal cannot have multiple get/set accessors with the same name.",
            "a.ts(10,52): error TS2300: Duplicate identifier 'e'.",
            "a.ts(11,21): error TS2300: Duplicate identifier 'f'.",
            "a.ts(11,29): error TS2300: Duplicate identifier '[\"f\"]'.",
            "a.ts(12,31): error TS1119: An object literal cannot have property and accessor with the same name.",
            "a.ts(13,31): error TS1117: An object literal cannot have multiple properties with the same name.",
            "a.ts(14,25): error TS1117: An object literal cannot have multiple properties with the same name.",
            "a.ts(15,78): error TS1117: An object literal cannot have multiple properties with the same name.",
            "a.ts(16,92): error TS1117: An object literal cannot have multiple properties with the same name.",
            "a.ts(16,101): error TS1117: An object literal cannot have multiple properties with the same name.",
        ];
        assert_eq!(lines, go);
    }
}

#[cfg(test)]
mod member_resolution_tests {
    use super::*;
    use crate::checker::union_sort_tests::with_alias_types;

    /// A member lookup on an instantiated interface reference resolves its
    /// whole member table first (Go `getPropertyOfType` through
    /// `resolveStructuredTypeMembers`). The lazy member tables of
    /// microsoft/TypeScript#64475 (deleted in DEL-005) resolved only the
    /// member asked for.
    #[test]
    fn a_member_lookup_resolves_the_full_table() {
        const SOURCE: &str = r#"
interface Base<T> { value: T; shared: string; }
interface Derived<T> extends Base<T[]> { own: T; shared: "derived"; }
type T0 = Derived<number>;
"#;
        let got = with_alias_types(SOURCE, |c, types| {
            let t = types[0];
            let resolved = |c: &Checker| {
                c.ty(t)
                    .object_flags
                    .intersects(ObjectFlags::MEMBERS_RESOLVED)
            };
            let before = resolved(c);
            let own = c
                .get_property_of_type(t, &c.ast.names.intern("own"))
                .is_some();
            (before, own, resolved(c))
        });
        assert_eq!(got, (false, true, true));
    }
}

/// Reusable buffers of `get_named_members` (the `Checker` field
/// `named_members_scratch`), so a call allocates only its result.
#[derive(Default)]
pub(crate) struct NamedMembersScratch {
    /// Candidate members, then the sorted result.
    symbols: Vec<SymbolId>,
    /// Sort keys: contained members first when the container is a class or
    /// interface, else all members.
    keys: Vec<SymbolSortKey>,
    /// Sort keys of the members that are not contained.
    other_keys: Vec<SymbolSortKey>,
    /// Ranges of the container's declarations, read once per call.
    container_ranges: Vec<TextRange>,
}

/// The `get_named_members` order of the member tables that
/// `instantiate_symbol_table` makes from one declared member table, for one
/// container (the `Checker` field `named_members_orders`, see
/// `get_named_members_of_instantiation`).
#[derive(Clone)]
pub(crate) struct NamedMembersOrder {
    /// Entry count of such a table.
    len: u32,
    /// Table positions of the result, in result order.
    positions: Rc<[u32]>,
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:22546 getNamedMembers
    // PORT: returns the final `SharedList` that `set_structured_type_members`
    // stores (Go stores the returned slice), so the result is one exact-size
    // allocation. Go returns nil for an empty table; the empty list is nil.
    pub fn get_named_members(
        &mut self,
        members: SymbolTable,
        container: SymbolId,
    ) -> SharedList<SymbolId> {
        if self.symbols.len(members) == 0 {
            return SharedList::default();
        }
        // For classes and interfaces, we store explicitly declared members ahead of inherited members. This ensures we process
        // explicitly declared members first in type relations, which is beneficial because explicitly declared members are more
        // likely to contain discriminating differences. See for example https://github.com/microsoft/typescript-go/issues/1968.
        //
        // PORT: one pass over the table in table order does all the Go
        // tests. `is_named_member` is `!is_reserved_member_name(id)` and then
        // `symbol_is_value`. The first test only reads the table, so it runs
        // while the snapshot of candidates is built. `symbol_is_value` can
        // resolve aliases, so it runs on the snapshot, in table order as in
        // Go, and the containment test follows it as in the Go first loop.
        // The Go second loop repeats both tests and gets the same answers
        // (alias resolution is cached, containment only reads), so each
        // symbol is tested once and its sort key goes to the contained or
        // the other list. Both lists keep table order and get the stable
        // sort and comparator of `sort_symbols`, so the lazy
        // `get_symbol_id` calls in the comparisons happen in the same order.
        //
        // The buffers are reused across calls. They are taken out of the
        // checker so the loop can call `&mut self` methods; a nested call
        // (through alias resolution) finds them empty and uses its own.
        let mut scratch = std::mem::take(&mut self.named_members_scratch);
        let NamedMembersScratch {
            symbols: candidates,
            keys,
            other_keys,
            container_ranges,
        } = &mut scratch;
        candidates.clear();
        keys.clear();
        other_keys.clear();
        container_ranges.clear();
        candidates.extend(
            self.symbols
                .iter(members)
                .filter(|(id, _)| !is_reserved_member_name_of(self.ast, id))
                .map(|(_, symbol)| symbol),
        );
        let is_class_or_interface_container = container.is_some()
            && self
                .sym(container)
                .flags
                .intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE);
        // `is_declaration_contained_by` reads the container's declaration
        // ranges for each member. They do not change during the loop, so they
        // are read once here and each member range is tested against them.
        if is_class_or_interface_container {
            container_ranges.extend(
                self.sym(container)
                    .declarations
                    .iter()
                    .map(|d| d.loc(self.ast)),
            );
        }
        let mut last_file = (Node::NIL, 0);
        for &symbol in candidates.iter() {
            if !self.symbol_is_value(symbol) {
                continue;
            }
            let key = self.symbol_sort_key(symbol, &mut last_file);
            if is_class_or_interface_container
                && !self.is_declaration_contained_in(symbol, container_ranges)
            {
                other_keys.push(key);
            } else {
                keys.push(key);
            }
        }
        let contained_count = if is_class_or_interface_container {
            keys.len()
        } else {
            0
        };
        keys.append(other_keys);
        self.sort_symbol_sort_keys(&mut keys[..contained_count]);
        self.sort_symbol_sort_keys(&mut keys[contained_count..]);
        candidates.clear();
        candidates.extend(keys.iter().map(|key| key.symbol));
        let result = SharedList::from(candidates.as_slice());
        self.named_members_scratch = scratch;
        result
    }

    /// `get_named_members(members, container)` for a table `members` that
    /// `instantiate_symbol_table` made from the declared member table
    /// `declared` (Go `resolveObjectTypeMembers`).
    // PERF: not in Go. Such a table holds, in the order of `declared`, the
    // named members of `declared` or their instantiations. An instantiation
    // keeps the flags, name, declarations and value declaration of its
    // member, so each position of every such table has the same
    // `get_named_members` inputs, except the symbol id. When no member is an
    // alias (then `symbol_is_value` reads only the flags) and each sorted part
    // is in strictly increasing sort order (`SymbolSortKey::order`: the
    // packed declaration position, or for a member with no declaration the
    // name prefix; then the sort compares only those orders: no name text
    // and no `get_symbol_id`), every such table gives the same result
    // positions. The first table runs `get_named_members` and keeps its
    // positions for `(declared, container)`. Later tables read their result
    // at those positions: the same list, with none of the reads and no sort.
    // Debug builds compare it with `get_named_members`.
    pub(crate) fn get_named_members_of_instantiation(
        &mut self,
        members: SymbolTable,
        declared: SymbolTable,
        container: SymbolId,
    ) -> SharedList<SymbolId> {
        let key = (declared, container);
        match self.named_members_orders.get(&key) {
            Some(Some(order)) if order.len as usize == self.symbols.len(members) => {
                let positions = Rc::clone(&order.positions);
                let values: SmallVec<[SymbolId; 32]> = self
                    .symbols
                    .iter(members)
                    .map(|(_, symbol)| symbol)
                    .collect();
                let mut scratch = std::mem::take(&mut self.named_members_scratch);
                scratch.symbols.clear();
                scratch
                    .symbols
                    .extend(positions.iter().map(|&position| values[position as usize]));
                let result = SharedList::from(scratch.symbols.as_slice());
                self.named_members_scratch = scratch;
                debug_assert_eq!(
                    &result[..],
                    &self.get_named_members(members, container)[..],
                    "named members order of an instantiated table"
                );
                result
            }
            Some(_) => self.get_named_members(members, container),
            None => {
                let result = self.get_named_members(members, container);
                let order = self.named_members_order(members, container, &result);
                self.named_members_orders.insert(key, order);
                result
            }
        }
    }

    /// The table positions of `result`, the `get_named_members(members,
    /// container)` of an instantiated table, when every table instantiated
    /// from the same declared table gives the same positions (see
    /// `get_named_members_of_instantiation`); `None` otherwise.
    fn named_members_order(
        &self,
        members: SymbolTable,
        container: SymbolId,
        result: &[SymbolId],
    ) -> Option<NamedMembersOrder> {
        let len = self.symbols.len(members);
        let mut positions_of: FxHashMap<SymbolId, u32> = FxHashMap::default();
        for (position, (_, symbol)) in self.symbols.iter(members).enumerate() {
            if self.sym(symbol).flags.intersects(SymbolFlags::ALIAS)
                || positions_of
                    .insert(symbol, u32::try_from(position).ok()?)
                    .is_some()
            {
                return None;
            }
        }
        let is_class_or_interface_container = container.is_some()
            && self
                .sym(container)
                .flags
                .intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE);
        let container_ranges: Vec<TextRange> = if is_class_or_interface_container {
            self.sym(container)
                .declarations
                .iter()
                .map(|d| d.loc(self.ast))
                .collect()
        } else {
            Vec::new()
        };
        let mut last_file = (Node::NIL, 0);
        let mut previous: Option<(bool, u64)> = None;
        let mut positions = Vec::with_capacity(result.len());
        for &symbol in result {
            let contained = !is_class_or_interface_container
                || self.is_declaration_contained_in(symbol, &container_ranges);
            let order = self.symbol_sort_key(symbol, &mut last_file).order;
            if order == NO_SORT_ORDER {
                return None;
            }
            match previous {
                // A new part starts where the contained members end.
                Some((was_contained, previous_order)) => {
                    if was_contained == contained {
                        if previous_order >= order {
                            return None;
                        }
                    } else if !(was_contained && !contained) {
                        return None;
                    }
                }
                None => {}
            }
            previous = Some((contained, order));
            positions.push(*positions_of.get(&symbol)?);
        }
        Some(NamedMembersOrder {
            len: u32::try_from(len).ok()?,
            positions: positions.into(),
        })
    }

    // Go: checker/checker.go:22573 isDeclarationContainedBy
    pub fn is_declaration_contained_by(&self, symbol: SymbolId, container: SymbolId) -> bool {
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_some() {
            for &d in &self.sym(container).declarations {
                // PORT: Go `core.TextRange.ContainedBy` is the `TextRange`
                // method `contained_by`.
                if declaration.loc(self.ast).contained_by(d.loc(self.ast)) {
                    return true;
                }
            }
        }
        false
    }

    /// `is_declaration_contained_by` with the container's declaration ranges
    /// already read (`get_named_members`).
    fn is_declaration_contained_in(
        &self,
        symbol: SymbolId,
        container_ranges: &[TextRange],
    ) -> bool {
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_some() {
            let range = declaration.loc(self.ast);
            return container_ranges.iter().any(|&d| range.contained_by(d));
        }
        false
    }

    // Go: checker/checker.go:22584 isNamedMember
    // PORT: takes the table key as a `Name`, so a normal name reads no text
    // (`is_reserved_member_name_of`).
    pub fn is_named_member(&mut self, symbol: SymbolId, id: &Name) -> bool {
        !is_reserved_member_name_of(self.ast, id) && self.symbol_is_value(symbol)
    }

    // Go: checker/checker.go:22588 symbolIsValue
    pub fn symbol_is_value(&mut self, symbol: SymbolId) -> bool {
        self.symbol_is_value_ex(symbol, false /*includeTypeOnlyMembers*/)
    }

    // Go: checker/checker.go:22592 symbolIsValueEx
    pub fn symbol_is_value_ex(
        &mut self,
        symbol: SymbolId,
        include_type_only_members: bool,
    ) -> bool {
        let flags = self.sym(symbol).flags;
        flags.intersects(SymbolFlags::VALUE)
            || flags.intersects(SymbolFlags::ALIAS)
                && self
                    .get_symbol_flags_ex(
                        symbol,
                        !include_type_only_members,
                        false, /*excludeLocalMeanings*/
                    )
                    .intersects(SymbolFlags::VALUE)
    }
}
