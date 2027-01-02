//! Reverse mapped types: inference through a homomorphic mapped type.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Infer a suitable input type for a homomorphic mapped type { [P in keyof T]: X }. We construct
    // an object type with the same set of properties as the source type, where the type of each
    // property is computed by inferring from the source property type to X for the type
    // variable T[P] (i.e. we treat the type T[P] as the type variable we're inferring for).
    // Go: checker/inference.go:1015 inferTypeForHomomorphicMappedType
    pub fn infer_type_for_homomorphic_mapped_type(
        &mut self,
        source: TypeId,
        target: TypeId,
        constraint: TypeId,
    ) -> TypeId {
        let key = ReverseMappedTypeKey {
            source_id: source,
            target_id: target,
            constraint_id: constraint,
        };
        if let Some(&cached) = self.reverse_homomorphic_mapped_cache.get(&key) {
            if cached.is_some() {
                return cached;
            }
        }
        let t = self.create_reverse_mapped_type(source, target, constraint);
        self.reverse_homomorphic_mapped_cache.insert(key, t);
        t
    }

    // Go: checker/inference.go:1025 createReverseMappedType
    pub fn create_reverse_mapped_type(
        &mut self,
        source: TypeId,
        target: TypeId,
        constraint: TypeId,
    ) -> TypeId {
        // We consider a source type reverse mappable if it has a string index signature or if
        // it has one or more properties and is of a partially inferable type.
        let string_type = self.string_type;
        if !(self.get_index_info_of_type(source, string_type).is_some()
            || self.get_properties_of_type_count(source) != 0
                && self.is_partially_inferable_type(source))
        {
            return TypeId::NIL;
        }
        // For arrays and tuples we infer new arrays and tuples where the reverse mapping has been
        // applied to the element type(s).
        if self.is_array_type(source) {
            let element = self.type_arguments_of(source)[0];
            let element_type = self.infer_reverse_mapped_type(element, target, constraint);
            if element_type.is_nil() {
                return TypeId::NIL;
            }
            let readonly = self.is_readonly_array_type(source);
            return self.create_array_type_ex(element_type, readonly);
        }
        if self.is_tuple_type(source) {
            let source_element_types = self.get_element_types(source);
            let mut element_types = Vec::with_capacity(source_element_types.len());
            for t in source_element_types {
                element_types.push(self.infer_reverse_mapped_type(t, target, constraint));
            }
            if !element_types.iter().all(|t| t.is_some()) {
                return TypeId::NIL;
            }
            let mut element_infos = self.target_tuple_type(source).element_infos.clone();
            if self
                .get_mapped_type_modifiers(target)
                .intersects(MappedTypeModifiers::INCLUDE_OPTIONAL)
            {
                element_infos = element_infos
                    .into_iter()
                    .map(|info| {
                        if info.flags.intersects(ElementFlags::OPTIONAL) {
                            return TupleElementInfo {
                                flags: ElementFlags::REQUIRED,
                                labeled_declaration: info.labeled_declaration,
                            };
                        }
                        info
                    })
                    .collect();
            }
            let readonly = self.target_tuple_type(source).readonly;
            return self.create_tuple_type_ex(&element_types, &element_infos, readonly);
        }
        // For all other object types we infer a new object type where the reverse mapping has been
        // applied to the type of each property.
        let reversed = self.new_object_type(
            ObjectFlags::REVERSE_MAPPED | ObjectFlags::ANONYMOUS,
            SymbolId::NIL, /*symbol*/
        );
        {
            let r = self.ty_mut(reversed).as_reverse_mapped_type_mut();
            r.source = source;
            r.mapped_type = target;
            r.constraint_type = constraint;
        }
        reversed
    }

    // We consider a type to be partially inferable if it isn't marked non-inferable or if it is
    // an object literal type with at least one property of an inferable type. For example, an object
    // literal { a: 123, b: x => true } is marked non-inferable because it contains a context sensitive
    // arrow function, but is considered partially inferable because property 'a' has an inferable type.
    // Go: checker/inference.go:1071 isPartiallyInferableType
    pub fn is_partially_inferable_type(&mut self, t: TypeId) -> bool {
        if !self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::NON_INFERRABLE_TYPE)
        {
            return true;
        }
        if self.is_object_literal_type(t) {
            for prop in self.get_properties_of_type(t) {
                let prop_type = self.get_type_of_symbol(prop);
                if self.is_partially_inferable_type(prop_type) {
                    return true;
                }
            }
        }
        if self.is_tuple_type(t) {
            for e in self.get_element_types(t) {
                if self.is_partially_inferable_type(e) {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/inference.go:1077 inferReverseMappedType
    pub fn infer_reverse_mapped_type(
        &mut self,
        source: TypeId,
        target: TypeId,
        constraint: TypeId,
    ) -> TypeId {
        if source.is_nil() || target.is_nil() || constraint.is_nil() {
            // Go reads `source.id`, `target.id` and `constraint.id`: a
            // reverse mapped symbol of another checker has no links here.
            // Go loads `id` (offset 8) of each: addr=0x8 (inference.go:1078).
            crate::core::go_nil_dereference_at(0x8);
        }
        let key = ReverseMappedTypeKey {
            source_id: source,
            target_id: target,
            constraint_id: constraint,
        };
        if let Some(&cached) = self.reverse_mapped_cache.get(&key) {
            return if cached.is_some() {
                cached
            } else {
                self.unknown_type
            };
        }
        self.reverse_mapped_source_stack.push(source);
        self.reverse_mapped_target_stack.push(target);
        let save_expanding_flags = self.reverse_expanding_flags;
        let source_stack = self.reverse_mapped_source_stack.clone();
        if self.is_deeply_nested_type(source, &source_stack, 2) {
            self.reverse_expanding_flags |= ExpandingFlags::SOURCE;
        }
        let target_stack = self.reverse_mapped_target_stack.clone();
        if self.is_deeply_nested_type(target, &target_stack, 2) {
            self.reverse_expanding_flags |= ExpandingFlags::TARGET;
        }
        let mut t = TypeId::NIL;
        if self.reverse_expanding_flags != ExpandingFlags::BOTH {
            t = self.infer_reverse_mapped_type_worker(source, target, constraint);
        }
        self.reverse_mapped_source_stack.pop();
        self.reverse_mapped_target_stack.pop();
        self.reverse_expanding_flags = save_expanding_flags;
        self.reverse_mapped_cache.insert(key, t);
        t
    }

    // Go: checker/inference.go:1102 inferReverseMappedTypeWorker
    pub fn infer_reverse_mapped_type_worker(
        &mut self,
        source: TypeId,
        target: TypeId,
        constraint: TypeId,
    ) -> TypeId {
        // PORT: what an instantiation gave may be no mapped type and no `keyof`
        // once the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return self.error_type;
        }
        let constraint_target = self.ty(constraint).as_index_type().target;
        let type_parameter_from_mapped = self.get_type_parameter_from_mapped_type(target);
        let type_parameter =
            self.get_indexed_access_type(constraint_target, type_parameter_from_mapped);
        let template_type = self.get_template_type_from_mapped_type(target);
        let inference = new_inference_info(type_parameter);
        // PORT: Go passes the one-element `[]*InferenceInfo{inference}` to
        // `inferTypes`. Rust `infer_types` infers into the inference list of
        // an inference context, so the lone inference lives in a scratch
        // context. `inferTypes` reads only the inference list.
        let inferences = InferenceContextId(self.inference_contexts.len() as u32);
        self.inference_contexts.push(InferenceContext {
            inferences: Box::new([inference]),
            ..InferenceContext::default()
        });
        self.infer_types(
            inferences,
            source,
            template_type,
            InferencePriority::NONE,
            false,
        );
        let inferred = self.get_type_from_inference(inferences, 0);
        let t = if inferred.is_some() {
            inferred
        } else {
            self.unknown_type
        };
        self.get_widened_type(t)
    }

    // Go: checker/inference.go:1110 resolveReverseMappedTypeMembers
    pub fn resolve_reverse_mapped_type_members(&mut self, t: TypeId) {
        let (r_source, r_mapped_type, r_constraint_type) = {
            let r = self.ty(t).as_reverse_mapped_type();
            (r.source, r.mapped_type, r.constraint_type)
        };
        let string_type = self.string_type;
        let index_info = self.get_index_info_of_type(r_source, string_type);
        let modifiers = self.get_mapped_type_modifiers(r_mapped_type);
        let readonly_mask = !modifiers.intersects(MappedTypeModifiers::INCLUDE_READONLY);
        let optional_mask = if modifiers.intersects(MappedTypeModifiers::INCLUDE_OPTIONAL) {
            SymbolFlags::NONE
        } else {
            SymbolFlags::OPTIONAL
        };
        let mut index_infos: Vec<IndexInfoId> = Vec::new();
        if index_info.is_some() {
            let (value_type, is_readonly) = {
                let info = self.index_info(index_info);
                (info.value_type, info.is_readonly)
            };
            let inferred =
                self.infer_reverse_mapped_type(value_type, r_mapped_type, r_constraint_type);
            let inferred = if inferred.is_some() {
                inferred
            } else {
                self.unknown_type
            };
            index_infos = vec![self.new_index_info(
                string_type,
                inferred,
                readonly_mask && is_readonly,
                Node::NIL,
                &[],
            )];
        }
        let members = self.symbols.new_table();
        let limited_constraint = self.get_limited_constraint(t);
        for prop in self.get_properties_of_type(r_source) {
            // In case of a reverse mapped type with an intersection constraint, if we were able to
            // extract the filtering type literals we skip those properties that are not assignable to them,
            // because the extra properties wouldn't get through the application of the mapped type anyway
            if limited_constraint.is_some() {
                let property_name_type = self.get_literal_type_from_property(
                    prop,
                    TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                    false,
                );
                if !self.is_type_assignable_to(property_name_type, limited_constraint) {
                    continue;
                }
            }
            let check_flags = CheckFlags::REVERSE_MAPPED
                | if readonly_mask && self.is_readonly_symbol(prop) {
                    CheckFlags::READONLY
                } else {
                    CheckFlags::NONE
                };
            let (prop_flags, prop_name, prop_declarations) = {
                let p = self.sym(prop);
                (p.flags, p.name.clone(), p.declarations.clone())
            };
            let inferred_prop = self.new_symbol_ex(
                SymbolFlags::PROPERTY | (prop_flags & optional_mask),
                prop_name,
                check_flags,
            );
            self.sym_mut(inferred_prop).declarations = prop_declarations;
            // Go reads the links of `inferredProp` (the left side) first.
            self.value_symbol_links
                .get_by_id(&self.symbols, inferred_prop);
            let name_type = self
                .value_symbol_links
                .get_by_id(&self.symbols, prop)
                .name_type;
            self.value_symbol_links
                .get_by_id(&self.symbols, inferred_prop)
                .name_type = name_type;
            let property_type = self.get_type_of_symbol(prop);
            self.reverse_mapped_symbol_links
                .get(inferred_prop)
                .property_type = property_type;
            let constraint_target = self.ty(r_constraint_type).as_index_type().target;
            let is_simplifiable = self
                .ty(constraint_target)
                .flags
                .intersects(TypeFlags::INDEXED_ACCESS)
                && {
                    let ia = self.ty(constraint_target).as_indexed_access_type();
                    let (object_type, index_type) = (ia.object_type, ia.index_type);
                    self.ty(object_type)
                        .flags
                        .intersects(TypeFlags::TYPE_PARAMETER)
                        && self
                            .ty(index_type)
                            .flags
                            .intersects(TypeFlags::TYPE_PARAMETER)
                };
            if is_simplifiable {
                // A reverse mapping of `{[K in keyof T[K_1]]: T[K_1]}` is the same as that of `{[K in keyof T]: T}`, since all we care about is
                // inferring to the "type parameter" (or indexed access) shared by the constraint and template. So, to reduce the number of
                // type identities produced, we simplify such indexed access occurrences
                let new_type_param = self
                    .ty(constraint_target)
                    .as_indexed_access_type()
                    .object_type;
                let new_mapped_type =
                    self.replace_indexed_access(r_mapped_type, constraint_target, new_type_param);
                self.reverse_mapped_symbol_links
                    .get(inferred_prop)
                    .mapped_type = new_mapped_type;
                let constraint_type = self.get_index_type(new_type_param);
                self.reverse_mapped_symbol_links
                    .get(inferred_prop)
                    .constraint_type = constraint_type;
            } else {
                let links = self.reverse_mapped_symbol_links.get(inferred_prop);
                links.mapped_type = r_mapped_type;
                links.constraint_type = r_constraint_type;
            }
            self.symbols.set(members, &prop_name, inferred_prop);
        }
        self.set_structured_type_members(t, members, &[], &[], &index_infos);
    }

    // Go: checker/inference.go:1156 getTypeOfReverseMappedSymbol
    pub fn get_type_of_reverse_mapped_symbol(&mut self, symbol: SymbolId) -> TypeId {
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
            .is_nil()
        {
            let (property_type, mapped_type, constraint_type) = {
                let reverse_links = self.reverse_mapped_symbol_links.get(symbol);
                (
                    reverse_links.property_type,
                    reverse_links.mapped_type,
                    reverse_links.constraint_type,
                )
            };
            let inferred =
                self.infer_reverse_mapped_type(property_type, mapped_type, constraint_type);
            let resolved = if inferred.is_some() {
                inferred
            } else {
                self.unknown_type
            };
            self.value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type = resolved;
        }
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
    }

    // If the original mapped type had an intersection constraint we extract its components,
    // and we make an attempt to do so even if the intersection has been reduced to a union.
    // This entire process allows us to possibly retrieve the filtering type literals.
    // e.g. { [K in keyof U & ("a" | "b") ] } -> "a" | "b"
    // Go: checker/inference.go:1169 getLimitedConstraint
    pub fn get_limited_constraint(&mut self, t: TypeId) -> TypeId {
        let mapped_type = self.ty(t).as_reverse_mapped_type().mapped_type;
        let constraint = self.get_constraint_type_from_mapped_type(mapped_type);
        let constraint_flags = self.ty(constraint).flags;
        if !(constraint_flags.intersects(TypeFlags::UNION)
            || constraint_flags.intersects(TypeFlags::INTERSECTION))
        {
            return TypeId::NIL;
        }
        let mut origin = constraint;
        if constraint_flags.intersects(TypeFlags::UNION) {
            origin = self.ty(constraint).as_union_type().origin;
        }
        if origin.is_nil() || !self.ty(origin).flags.intersects(TypeFlags::INTERSECTION) {
            return TypeId::NIL;
        }
        let constraint_type = self.ty(t).as_reverse_mapped_type().constraint_type;
        let filtered: Vec<TypeId> = self
            .ty(origin)
            .types()
            .iter()
            .copied()
            .filter(|&t| t != constraint_type)
            .collect();
        let limited_constraint = self.get_intersection_type(&filtered);
        if limited_constraint != self.never_type {
            return limited_constraint;
        }
        TypeId::NIL
    }

    // Go: checker/inference.go:1189 replaceIndexedAccess
    pub fn replace_indexed_access(
        &mut self,
        instantiable: TypeId,
        t: TypeId,
        replacement: TypeId,
    ) -> TypeId {
        // map type.indexType to 0
        // map type.objectType to `[TReplacement]`
        // thus making the indexed access `[TReplacement][0]` or `TReplacement`
        let (index_type, object_type) = {
            let ia = self.ty(t).as_indexed_access_type();
            (ia.index_type, ia.object_type)
        };
        let zero = self.get_number_literal_type(crate::jsnum::Number::new(0.0));
        let tuple = self.create_tuple_type(&[replacement]);
        let mapper = self.new_type_mapper(&[index_type, object_type], &[zero, tuple]);
        self.instantiate_type(instantiable, mapper)
    }
}
