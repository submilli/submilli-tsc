//! Discriminant properties, key properties of unions, and the best matching type
//! that an error names.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/relater.go:872 getBestMatchingType
    pub fn get_best_matching_type(
        &mut self,
        source: TypeId,
        target: TypeId,
        is_related_to: &mut dyn FnMut(&mut Checker, TypeId, TypeId) -> Ternary,
    ) -> TypeId {
        let t = self.find_matching_discriminant_type(source, target, is_related_to);
        if t.is_some() {
            return t;
        }
        let t = self.find_matching_type_reference_or_type_alias_reference(source, target);
        if t.is_some() {
            return t;
        }
        let t = self.find_best_type_for_object_literal(source, target);
        if t.is_some() {
            return t;
        }
        let t = self.find_best_type_for_invokable(source, target, SignatureKind::CALL);
        if t.is_some() {
            return t;
        }
        let t = self.find_best_type_for_invokable(source, target, SignatureKind::CONSTRUCT);
        if t.is_some() {
            return t;
        }
        self.find_most_overlappy_type(source, target)
    }

    // Go: checker/relater.go:891 findMatchingTypeReferenceOrTypeAliasReference
    pub fn find_matching_type_reference_or_type_alias_reference(
        &self,
        source: TypeId,
        union_target: TypeId,
    ) -> TypeId {
        let source_object_flags = self.ty(source).object_flags;
        if source_object_flags.intersects(ObjectFlags::REFERENCE | ObjectFlags::ANONYMOUS)
            && self.ty(union_target).flags.intersects(TypeFlags::UNION)
        {
            for &target in self.ty(union_target).types() {
                if self.ty(target).flags.intersects(TypeFlags::OBJECT) {
                    let overlap_obj_flags = source_object_flags & self.ty(target).object_flags;
                    if overlap_obj_flags.intersects(ObjectFlags::REFERENCE)
                        && self.ty(source).target() == self.ty(target).target()
                    {
                        return target;
                    }
                    if overlap_obj_flags.intersects(ObjectFlags::ANONYMOUS) {
                        if let (Some(source_alias), Some(target_alias)) =
                            (&self.ty(source).alias, &self.ty(target).alias)
                        {
                            if source_alias.symbol == target_alias.symbol {
                                return target;
                            }
                        }
                    }
                }
            }
        }
        TypeId::NIL
    }
    // Go: checker/relater.go:909 findBestTypeForInvokable
    pub fn find_best_type_for_invokable(
        &mut self,
        source: TypeId,
        union_target: TypeId,
        kind: SignatureKind,
    ) -> TypeId {
        if !self.get_signatures_of_type(source, kind).is_empty() {
            for i in 0..self.ty(union_target).types().len() {
                let t = self.type_at(union_target, i);
                if !self.get_signatures_of_type(t, kind).is_empty() {
                    return t;
                }
            }
            return TypeId::NIL;
        }
        TypeId::NIL
    }

    // Go: checker/relater.go:916 findMostOverlappyType
    pub fn find_most_overlappy_type(&mut self, source: TypeId, union_target: TypeId) -> TypeId {
        let mut best_match = TypeId::NIL;
        if !self
            .ty(source)
            .flags
            .intersects(TypeFlags::PRIMITIVE | TypeFlags::INSTANTIABLE_PRIMITIVE)
        {
            let mut matching_count: i32 = 0;
            let types = self.ty(union_target).types_list();
            for target in types {
                if !self
                    .ty(target)
                    .flags
                    .intersects(TypeFlags::PRIMITIVE | TypeFlags::INSTANTIABLE_PRIMITIVE)
                {
                    let source_index = self.get_index_type(source);
                    let target_index = self.get_index_type(target);
                    let overlap = self.get_intersection_type(&[source_index, target_index]);
                    if self.ty(overlap).flags.intersects(TypeFlags::INDEX) {
                        // perfect overlap of keys
                        return target;
                    } else if self.is_unit_type(overlap)
                        || self.ty(overlap).flags.intersects(TypeFlags::UNION)
                    {
                        // We only want to account for literal types otherwise.
                        // If we have a union of index types, it seems likely that we
                        // needed to elaborate between two generic mapped types anyway.
                        let mut length: i32 = 1;
                        if self.ty(overlap).flags.intersects(TypeFlags::UNION) {
                            length = self
                                .ty(overlap)
                                .types()
                                .iter()
                                .filter(|&&t| self.is_unit_type(t))
                                .count() as i32;
                        }
                        if length >= matching_count {
                            best_match = target;
                            matching_count = length;
                        }
                    }
                }
            }
        }
        best_match
    }

    // Go: checker/relater.go:945 findBestTypeForObjectLiteral
    pub fn find_best_type_for_object_literal(
        &mut self,
        source: TypeId,
        union_target: TypeId,
    ) -> TypeId {
        if self
            .ty(source)
            .object_flags
            .intersects(ObjectFlags::OBJECT_LITERAL)
            && self.some_type(union_target, &mut |c: &mut Checker, t: TypeId| {
                c.is_array_like_type(t)
            })
        {
            for i in 0..self.ty(union_target).types().len() {
                let t = self.type_at(union_target, i);
                if !self.is_array_like_type(t) {
                    return t;
                }
            }
            return TypeId::NIL;
        }
        TypeId::NIL
    }

    // Go: checker/relater.go:952 shouldReportUnmatchedPropertyError
    pub fn should_report_unmatched_property_error(
        &mut self,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        let type_call_signatures =
            self.get_signatures_of_structured_type(source, SignatureKind::CALL);
        let type_construct_signatures =
            self.get_signatures_of_structured_type(source, SignatureKind::CONSTRUCT);
        let type_properties = self.get_properties_of_object_type(source);
        if (!type_call_signatures.is_empty() || !type_construct_signatures.is_empty())
            && type_properties.is_empty()
        {
            if (!self
                .get_signatures_of_type(target, SignatureKind::CALL)
                .is_empty()
                && !type_call_signatures.is_empty())
                || !self
                    .get_signatures_of_type(target, SignatureKind::CONSTRUCT)
                    .is_empty()
                    && !type_construct_signatures.is_empty()
            {
                // target has similar signature kinds to source, still focus on the unmatched property
                return true;
            }
            return false;
        }
        true
    }

    // Go: checker/relater.go:967 getUnmatchedProperty
    pub fn get_unmatched_property(
        &mut self,
        source: TypeId,
        target: TypeId,
        require_optional_properties: bool,
        match_discriminant_properties: bool,
    ) -> SymbolId {
        self.get_unmatched_properties_worker(
            source,
            target,
            require_optional_properties,
            match_discriminant_properties,
            None,
        )
    }

    // Go: checker/relater.go:971 getUnmatchedProperties
    pub fn get_unmatched_properties(
        &mut self,
        source: TypeId,
        target: TypeId,
        require_optional_properties: bool,
        match_discriminant_properties: bool,
    ) -> Vec<SymbolId> {
        let mut props: Vec<SymbolId> = Vec::new();
        self.get_unmatched_properties_worker(
            source,
            target,
            require_optional_properties,
            match_discriminant_properties,
            Some(&mut props),
        );
        props
    }

    // PORT: Go `propsOut *[]*ast.Symbol` (nil or not) is `Option<&mut Vec<SymbolId>>`.
    // Go: checker/relater.go:977 getUnmatchedPropertiesWorker
    pub fn get_unmatched_properties_worker(
        &mut self,
        source: TypeId,
        target: TypeId,
        require_optional_properties: bool,
        match_discriminant_properties: bool,
        mut props_out: Option<&mut Vec<SymbolId>>,
    ) -> SymbolId {
        let properties = self.get_properties_of_type(target);
        for target_prop in properties {
            // TODO: remove this when we support static private identifier fields and find other solutions to get privateNamesAndStaticFields test to pass
            if self.is_static_private_identifier_property(target_prop) {
                continue;
            }
            let (target_prop_flags, target_prop_check_flags, target_prop_name) = {
                let s = self.sym(target_prop);
                (s.flags, s.check_flags, s.name.clone())
            };
            if require_optional_properties
                || !target_prop_flags.intersects(SymbolFlags::OPTIONAL)
                    && !target_prop_check_flags.intersects(CheckFlags::PARTIAL)
            {
                let source_prop = self.get_property_of_type(source, &target_prop_name);
                // SUBMILLI INTERVENTION (O-95): an array and an iterator lack
                // no member of the prelude's `Iterable` (`hook_iterable_member`,
                // D-1288); Go: checker/relater.go:getUnmatchedPropertiesWorker.
                let source_prop = self.hook_iterable_member(source, source_prop, target_prop);
                if source_prop.is_nil() {
                    match props_out.as_deref_mut() {
                        None => return target_prop,
                        Some(out) => out.push(target_prop),
                    }
                } else if match_discriminant_properties {
                    let target_type = self.get_type_of_symbol(target_prop);
                    if self.ty(target_type).flags.intersects(TypeFlags::UNIT) {
                        let source_type = self.get_type_of_symbol(source_prop);
                        if !(self.ty(source_type).flags.intersects(TypeFlags::ANY) || {
                            let a = self.get_regular_type_of_literal_type(source_type);
                            let b = self.get_regular_type_of_literal_type(target_type);
                            a == b
                        }) {
                            match props_out.as_deref_mut() {
                                None => return target_prop,
                                Some(out) => out.push(target_prop),
                            }
                        }
                    }
                }
            }
        }
        SymbolId::NIL
    }

    // PORT: Go package function `excludeProperties` reads symbol names, so it
    // is a `Checker` method. Go `collections.Set[string]` is `FxHashSet<String>`.
    // Go: checker/relater.go:1008 excludeProperties
    // PORT: takes the list by value and returns it unchanged when nothing is
    // excluded, instead of copying it.
    pub fn exclude_properties(
        &self,
        properties: SharedList<SymbolId>,
        excluded_properties: &FxHashSet<String>,
    ) -> SharedList<SymbolId> {
        if excluded_properties.is_empty() || properties.is_empty() {
            return properties;
        }
        let mut reduced: Vec<SymbolId> = Vec::new();
        let mut excluded = false;
        for (i, &prop) in properties.iter().enumerate() {
            if !excluded_properties.contains(self.ast.names.text(&self.sym(prop).name)) {
                if excluded {
                    reduced.push(prop);
                }
            } else if !excluded {
                reduced = properties[..i].to_vec();
                excluded = true;
            }
        }
        if excluded {
            return reduced.into();
        }
        properties
    }
}

// PORT: Go interface `Discriminator`. The Go implementations hold a
// `*Checker`; here the checker is passed to `matches` instead. Go `int`
// indexes are `i32`.
// Go: checker/relater.go:1199 Discriminator
pub trait Discriminator {
    /// Number of discriminant properties
    fn len(&self) -> i32;
    /// Property name of index-th discriminator
    // PERF (jsxname1): a `Name`, not a `String` copy of its text, so the
    // property lookups compare name ids.
    fn name(&self, ast: &Ast, c: &Checker, index: i32) -> Name;
    /// True if index-th discriminator matches the given type
    fn matches(&mut self, ast: &Ast, c: &mut Checker, index: i32, t: TypeId) -> bool;
}

// PORT: Go `TypeDiscriminator{c, props, isRelatedTo}`. The `c` field is
// dropped (the checker is passed to each method). `isRelatedTo` is the
// borrowed Go func param.
// Go: checker/relater.go:1030 TypeDiscriminator
pub struct TypeDiscriminator<'a> {
    pub props: Vec<SymbolId>,
    pub is_related_to: &'a mut dyn FnMut(&mut Checker, TypeId, TypeId) -> Ternary,
}

impl<'a> Discriminator for TypeDiscriminator<'a> {
    // Go: checker/relater.go:1036 TypeDiscriminator.len
    fn len(&self) -> i32 {
        self.props.len() as i32
    }

    // Go: checker/relater.go:1040 TypeDiscriminator.name
    fn name(&self, _ast: &Ast, c: &Checker, index: i32) -> Name {
        c.sym(self.props[index as usize]).name.clone()
    }

    // Go: checker/relater.go:1044 TypeDiscriminator.matches
    fn matches(&mut self, _ast: &Ast, c: &mut Checker, index: i32, t: TypeId) -> bool {
        let prop_type = c.get_type_of_symbol(self.props[index as usize]);
        for &s in c.ty(prop_type).distributed().iter() {
            if (self.is_related_to)(c, s, t) != Ternary::FALSE {
                return true;
            }
        }
        false
    }
}

impl<'a> Checker<'a> {
    // Keep this up-to-date with the same logic within `getApparentTypeOfContextualType`, since they should behave similarly
    // Go: checker/relater.go:1055 findMatchingDiscriminantType
    pub fn find_matching_discriminant_type(
        &mut self,
        source: TypeId,
        target: TypeId,
        is_related_to: &mut dyn FnMut(&mut Checker, TypeId, TypeId) -> Ternary,
    ) -> TypeId {
        if self.ty(target).flags.intersects(TypeFlags::UNION)
            && self
                .ty(source)
                .flags
                .intersects(TypeFlags::INTERSECTION | TypeFlags::OBJECT)
        {
            let m = self.get_matching_union_constituent_for_type(target, source);
            if m.is_some() {
                return m;
            }
            let source_properties = self.get_properties_of_type(source);
            let discriminant_properties =
                self.find_discriminant_properties(&source_properties, target);
            if !discriminant_properties.is_empty() {
                let mut discriminator = TypeDiscriminator {
                    props: discriminant_properties,
                    is_related_to,
                };
                let discriminated =
                    self.discriminate_type_by_discriminable_items(target, &mut discriminator);
                if discriminated != target {
                    return discriminated;
                }
            }
        }
        TypeId::NIL
    }

    // Go: checker/relater.go:1070 findDiscriminantProperties
    pub fn find_discriminant_properties(
        &mut self,
        source_properties: &[SymbolId],
        target: TypeId,
    ) -> Vec<SymbolId> {
        let mut result: Vec<SymbolId> = Vec::new();
        for &source_property in source_properties {
            let name = self.sym(source_property).name.clone();
            if self.is_discriminant_property(target, &name) {
                result.push(source_property);
            }
        }
        result
    }

    // Go: checker/relater.go:1080 isDiscriminantProperty
    pub fn is_discriminant_property(&mut self, t: TypeId, name: &Name) -> bool {
        if t.is_some() && self.ty(t).flags.intersects(TypeFlags::UNION) {
            let prop = self.get_union_or_intersection_property(
                t, name, false, /*skipObjectFunctionPropertyAugment*/
            );
            if prop.is_some()
                && self
                    .sym(prop)
                    .check_flags
                    .intersects(CheckFlags::SYNTHETIC_PROPERTY)
            {
                if !self
                    .sym(prop)
                    .check_flags
                    .intersects(CheckFlags::IS_DISCRIMINANT_COMPUTED)
                {
                    self.sym_mut(prop).check_flags |= CheckFlags::IS_DISCRIMINANT_COMPUTED;
                    if self
                        .sym(prop)
                        .check_flags
                        .contains(CheckFlags::NON_UNIFORM_AND_LITERAL)
                        && {
                            let prop_type = self.get_type_of_symbol(prop);
                            !self.is_generic_type(prop_type)
                        }
                    {
                        self.sym_mut(prop).check_flags |= CheckFlags::IS_DISCRIMINANT;
                    }
                }
                return self
                    .sym(prop)
                    .check_flags
                    .intersects(CheckFlags::IS_DISCRIMINANT);
            }
        }
        false
    }

    // Go: checker/relater.go:1096 getMatchingUnionConstituentForType
    pub fn get_matching_union_constituent_for_type(
        &mut self,
        union_type: TypeId,
        t: TypeId,
    ) -> TypeId {
        let key_property_name = self.get_key_property_name(union_type);
        if key_property_name.is_empty() {
            return TypeId::NIL;
        }
        let prop_type =
            self.get_type_of_property_of_type(t, &self.ast.names.intern(&key_property_name));
        if prop_type.is_nil() {
            return TypeId::NIL;
        }
        self.get_constituent_type_for_key_type(union_type, prop_type)
    }

    // Return the name of a discriminant property for which it was possible and feasible to construct a map of
    // constituent types keyed by the literal types of the property by that name in each constituent type. Return
    // an empty string if no such discriminant property exists.
    // Go: checker/relater.go:1111 getKeyPropertyName
    pub fn get_key_property_name(&mut self, t: TypeId) -> String {
        if self.ty(t).as_union_type().key_property_name.is_empty() {
            let (key_property_name, constituent_map) = self.compute_key_property_name_and_map(t);
            let u = self.ty_mut(t).as_union_type_mut();
            u.key_property_name = key_property_name;
            u.constituent_map = constituent_map;
        }
        let u = self.ty(t).as_union_type();
        if u.key_property_name == INTERNAL_SYMBOL_NAME_MISSING {
            return String::new();
        }
        u.key_property_name.clone()
    }

    // Given a union type for which getKeyPropertyName returned a non-empty string, return the constituent
    // that corresponds to the given key type for that property name.
    // Go: checker/relater.go:1124 getConstituentTypeForKeyType
    pub fn get_constituent_type_for_key_type(&mut self, t: TypeId, key_type: TypeId) -> TypeId {
        let key = self.get_regular_type_of_literal_type(key_type);
        let result = self
            .ty(t)
            .as_union_type()
            .constituent_map
            .as_ref()
            .and_then(|m| m.get(&key).copied())
            .unwrap_or(TypeId::NIL);
        if result != self.unknown_type {
            return result;
        }
        TypeId::NIL
    }

    // Go: checker/relater.go:1132 computeKeyPropertyNameAndMap
    pub fn compute_key_property_name_and_map(
        &mut self,
        t: TypeId,
    ) -> (String, Option<FxHashMap<TypeId, TypeId>>) {
        let types = self.ty(t).types_list();
        if types.len() < 10
            || self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::PRIMITIVE_UNION)
            || types
                .iter()
                .filter(|&&t| self.is_object_or_instantiable_non_primitive(t))
                .count()
                < 10
        {
            return (INTERNAL_SYMBOL_NAME_MISSING.to_string(), None);
        }
        let key_property_name = self.get_key_property_candidate_name(&types);
        if key_property_name.is_empty() {
            return (INTERNAL_SYMBOL_NAME_MISSING.to_string(), None);
        }
        let map_by_key_property = self.map_types_by_key_property(&types, &key_property_name);
        if map_by_key_property.is_none() {
            return (INTERNAL_SYMBOL_NAME_MISSING.to_string(), None);
        }
        (key_property_name, map_by_key_property)
    }

    // PORT: Go package function; reads type data, so it is a `Checker` method.
    // Go: checker/relater.go:1148 isObjectOrInstantiableNonPrimitive
    pub fn is_object_or_instantiable_non_primitive(&self, t: TypeId) -> bool {
        self.ty(t)
            .flags
            .intersects(TypeFlags::OBJECT | TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
    }

    // Go: checker/relater.go:1152 getKeyPropertyCandidateName
    pub fn get_key_property_candidate_name(&mut self, types: &[TypeId]) -> String {
        for &t in types {
            if self
                .ty(t)
                .flags
                .intersects(TypeFlags::OBJECT | TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
            {
                for p in self.get_properties_of_type(t) {
                    let p_type = self.get_type_of_symbol(p);
                    if self.is_unit_type(p_type) {
                        return self.ast.names.text(&self.sym(p).name).to_string();
                    }
                }
            }
        }
        String::new()
    }

    // Given a set of constituent types and a property name, create and return a map keyed by the literal
    // types of the property by that name in each constituent type. No map is returned if some key property
    // has a non-literal type or if less than 10 or less than 50% of the constituents have a unique key.
    // Entries with duplicate keys have unknownType as the value.
    // Go: checker/relater.go:1169 mapTypesByKeyProperty
    pub fn map_types_by_key_property(
        &mut self,
        types: &[TypeId],
        key_property_name: &str,
    ) -> Option<FxHashMap<TypeId, TypeId>> {
        let mut types_by_key: FxHashMap<TypeId, TypeId> = FxHashMap::default();
        let mut count: usize = 0;
        for &t in types {
            if self.ty(t).flags.intersects(
                TypeFlags::OBJECT | TypeFlags::INTERSECTION | TypeFlags::INSTANTIABLE_NON_PRIMITIVE,
            ) {
                let discriminant =
                    self.get_type_of_property_of_type(t, &self.ast.names.intern(key_property_name));
                if discriminant.is_nil() || !self.is_literal_type(discriminant) {
                    return None;
                }
                let mut duplicate = false;
                for &d in self.ty(discriminant).distributed().iter() {
                    let key = self.get_regular_type_of_literal_type(d);
                    let existing = types_by_key.get(&key).copied().unwrap_or(TypeId::NIL);
                    if existing.is_nil() {
                        types_by_key.insert(key, t);
                    } else if existing != self.unknown_type {
                        types_by_key.insert(key, self.unknown_type);
                        duplicate = true;
                    }
                }
                if !duplicate {
                    count += 1;
                }
            }
        }
        if count >= 10 && count * 2 >= types.len() {
            return Some(types_by_key);
        }
        None
    }

    // Go: checker/relater.go:1205 discriminateTypeByDiscriminableItems
    pub fn discriminate_type_by_discriminable_items(
        &mut self,
        target: TypeId,
        discriminator: &mut dyn Discriminator,
    ) -> TypeId {
        let types = self.ty(target).types_list();
        let mut include: Vec<Ternary> = vec![Ternary::FALSE; types.len()];
        for (i, &t) in types.iter().enumerate() {
            if !self.ty(t).flags.intersects(TypeFlags::PRIMITIVE) && {
                let reduced = self.get_reduced_type(t);
                !self.ty(reduced).flags.intersects(TypeFlags::NEVER)
            } {
                include[i] = Ternary::TRUE;
            }
        }
        for n in 0..discriminator.len() {
            // If the remaining target types include at least one with a matching discriminant, eliminate those that
            // have non-matching discriminants. This ensures that we ignore erroneous discriminators and gradually
            // refine the target set without eliminating every constituent (which would lead to `never`).
            let mut matched = false;
            // PERF (jsxname1): Go reads `discriminator.name(n)` for each
            // constituent. The name does not change in this loop, so it is
            // read once.
            let name = discriminator.name(self.ast, self, n);
            for i in 0..types.len() {
                if include[i] != Ternary::FALSE {
                    let target_type =
                        self.get_type_of_property_or_index_signature_of_type(types[i], &name);
                    if target_type.is_some() {
                        if discriminator.matches(self.ast, self, n, target_type) {
                            matched = true;
                        } else {
                            include[i] = Ternary::MAYBE;
                        }
                    }
                }
            }
            // Turn each Ternary.Maybe into Ternary.False if there was a match. Otherwise, revert to Ternary.True.
            for i in 0..types.len() {
                if include[i] == Ternary::MAYBE {
                    if matched {
                        include[i] = Ternary::FALSE;
                    } else {
                        include[i] = Ternary::TRUE;
                    }
                }
            }
        }
        if include.contains(&Ternary::FALSE) {
            let mut filtered_types: Vec<TypeId> = Vec::new();
            for (i, &t) in types.iter().enumerate() {
                if include[i] == Ternary::TRUE {
                    filtered_types.push(t);
                }
            }
            let filtered =
                self.get_union_type_ex(&filtered_types, UnionReduction::NONE, None, TypeId::NIL);
            if !self.ty(filtered).flags.intersects(TypeFlags::NEVER) {
                return filtered;
            }
        }
        target
    }

    // Go: checker/relater.go:1256 filterPrimitivesIfContainsNonPrimitive
    pub fn filter_primitives_if_contains_non_primitive(&mut self, union_type: TypeId) -> TypeId {
        if self.maybe_type_of_kind(union_type, TypeFlags::NON_PRIMITIVE) {
            let result = self.filter_type(union_type, &mut |c: &mut Checker, t: TypeId| {
                c.is_non_primitive_type(t)
            });
            if !self.ty(result).flags.intersects(TypeFlags::NEVER) {
                return result;
            }
        }
        union_type
    }

    // PORT: Go package function; reads type data, so it is a `Checker` method.
    // Go: checker/relater.go:1266 isNonPrimitiveType
    pub fn is_non_primitive_type(&self, t: TypeId) -> bool {
        !self.ty(t).flags.intersects(TypeFlags::PRIMITIVE)
    }

    // Go: checker/relater.go:1294 symbolValueDeclarationIsContextSensitive
    pub fn symbol_value_declaration_is_context_sensitive(&mut self, symbol: SymbolId) -> bool {
        if symbol.is_nil() {
            return false;
        }
        let value_declaration = self.sym(symbol).value_declaration;
        value_declaration.is_some()
            && is_expression(self.ast, value_declaration)
            && !self.is_context_sensitive(value_declaration)
    }

    // Go: checker/relater.go:1298 typeCouldHaveTopLevelSingletonTypes
    pub fn type_could_have_top_level_singleton_types(&mut self, t: TypeId) -> bool {
        // Okay, yes, 'boolean' is a union of 'true | false', but that's not useful
        // in error reporting scenarios. If you need to use this function but that detail matters,
        // feel free to add a flag.
        if self.ty(t).flags.intersects(TypeFlags::BOOLEAN) {
            return false;
        }
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            for i in 0..self.ty(t).types().len() {
                let s = self.type_at(t, i);
                if self.type_could_have_top_level_singleton_types(s) {
                    return true;
                }
            }
            return false;
        }
        if self.ty(t).flags.intersects(TypeFlags::INSTANTIABLE) {
            let constraint = self.get_constraint_of_type(t);
            if constraint.is_some() && constraint != t {
                return self.type_could_have_top_level_singleton_types(constraint);
            }
        }
        self.is_unit_type(t)
            || self.ty(t).flags.intersects(TypeFlags::TEMPLATE_LITERAL)
            || self.ty(t).flags.intersects(TypeFlags::STRING_MAPPING)
    }
}
