//! `keyof`, indexed access types, and the property a key selects.

use crate::checker::work::FAR_STEPS;
use crate::jsnum::Number;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:27285 getIndexType
    pub fn get_index_type(&mut self, t: TypeId) -> TypeId {
        self.get_index_type_ex(t, IndexFlags::NONE)
    }

    // Go: checker/checker.go:27289 getIndexTypeEx
    pub fn get_index_type_ex(&mut self, t: TypeId, index_flags: IndexFlags) -> TypeId {
        let t = self.get_reduced_type(t);
        if self.is_no_infer_type(t) {
            let base_type = self.ty(t).as_substitution_type().base_type;
            let index_type = self.get_index_type_ex(base_type, index_flags);
            return self.get_no_infer_type(index_type);
        }
        if self.should_defer_index_type(t, index_flags) {
            return self.get_index_type_for_generic_type(t, index_flags);
        }
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            let types = self.ty(t).types_list();
            let mapped: Vec<TypeId> = types
                .into_iter()
                .map(|u| self.get_index_type_ex(u, index_flags))
                .collect();
            return self.get_intersection_type(&mapped);
        }
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            let types = self.ty(t).types_list();
            let mapped: Vec<TypeId> = types
                .into_iter()
                .map(|u| self.get_index_type_ex(u, index_flags))
                .collect();
            return self.get_union_type(&mapped);
        }
        if self.ty(t).object_flags.intersects(ObjectFlags::MAPPED) {
            return self.get_index_type_for_mapped_type(t, index_flags);
        }
        if t == self.wildcard_type {
            return self.wildcard_type;
        }
        if self.ty(t).flags.intersects(TypeFlags::UNKNOWN) {
            return self.never_type;
        }
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::ANY | TypeFlags::NEVER)
        {
            return self.string_number_symbol_type;
        }
        let include = (if index_flags.intersects(IndexFlags::NO_INDEX_SIGNATURES) {
            TypeFlags::STRING_LITERAL
        } else {
            TypeFlags::STRING_LIKE
        }) | (if index_flags.intersects(IndexFlags::STRINGS_ONLY) {
            TypeFlags::NONE
        } else {
            TypeFlags::NUMBER_LIKE | TypeFlags::ES_SYMBOL_LIKE
        });
        self.get_literal_type_from_properties(t, include, index_flags == IndexFlags::NONE)
    }

    // Go: checker/checker.go:27314 getExtractStringType
    pub fn get_extract_string_type(&mut self, t: TypeId) -> TypeId {
        let get_global_extract_symbol = self.get_global_extract_symbol.clone();
        let extract_type_alias = get_global_extract_symbol(self);
        if extract_type_alias.is_some() {
            let string_type = self.string_type;
            return self.get_type_alias_instantiation(extract_type_alias, &[t, string_type], None);
        }
        self.string_type
    }

    // Go: checker/checker.go:27322 getLiteralTypeFromProperties
    pub fn get_literal_type_from_properties(
        &mut self,
        t: TypeId,
        include: TypeFlags,
        include_origin: bool,
    ) -> TypeId {
        let key = PropertiesTypesKey {
            type_id: t,
            include,
            include_origin,
        };
        if let Some(&cached) = self.properties_types.get(&key) {
            return cached;
        }
        let mut origin = TypeId::NIL;
        if include_origin
            && self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE)
            || self.ty(t).alias.is_some()
        {
            origin = self.new_index_type(t, IndexFlags::NONE);
        }
        let props = self.get_properties_of_type(t);
        let index_infos = self.get_index_infos_of_type(t);
        let mut types: Vec<TypeId> = Vec::with_capacity(props.len() + index_infos.len());
        for prop in props {
            let prop_type = self.get_literal_type_from_property(prop, include, false);
            types.push(prop_type);
        }
        for info in index_infos {
            let key_type = self.index_info(info).key_type;
            if info != self.enum_number_index_info && self.is_key_type_included(key_type, include) {
                if key_type == self.string_type && include.intersects(TypeFlags::NUMBER) {
                    types.push(self.string_or_number_type);
                } else {
                    types.push(key_type);
                }
            }
        }
        let result = self.get_union_type_ex(&types, UnionReduction::LITERAL, None, origin);
        self.properties_types.insert(key, result);
        result
    }

    // Go: checker/checker.go:27351 getLiteralTypeFromProperty
    pub fn get_literal_type_from_property(
        &mut self,
        prop: SymbolId,
        include: TypeFlags,
        include_non_public: bool,
    ) -> TypeId {
        if include_non_public
            || !self
                .get_declaration_modifier_flags_from_symbol(prop)
                .intersects(ModifierFlags::NON_PUBLIC_ACCESSIBILITY_MODIFIER)
        {
            let late_bound = self.get_late_bound_symbol(prop);
            let mut t = self
                .value_symbol_links
                .get_by_id(&self.symbols, late_bound)
                .name_type;
            if t.is_nil() {
                // PERF: intern1 fix 2. An id compare, with no text read.
                if self.sym(prop).name.is_default_symbol_name() {
                    t = self.get_string_literal_type("default");
                } else {
                    let name = get_name_of_declaration(self.ast, self.sym(prop).value_declaration);
                    if name.is_some() {
                        t = self.get_literal_type_from_property_name(name);
                    }
                    if t.is_nil() && !self.is_known_symbol(prop) {
                        let prop_name = symbol_name(self.ast, &self.symbols, prop);
                        t = self.get_string_literal_type(&prop_name);
                    }
                }
            }
            if t.is_some() && self.ty(t).flags.intersects(include) {
                return t;
            }
        }
        self.never_type
    }

    // Go: checker/checker.go:27374 getLiteralTypeFromPropertyName
    pub fn get_literal_type_from_property_name(&mut self, name: Node) -> TypeId {
        if is_private_identifier(self.ast, name) {
            return self.never_type;
        }
        if is_numeric_literal(self.ast, name) {
            let t = self.check_expression(name);
            return self.get_regular_type_of_literal_type(t);
        }
        if is_computed_property_name(self.ast, name) {
            let t = self.check_computed_property_name(name);
            return self.get_regular_type_of_literal_type(t);
        }
        // Borrowed text: get_string_literal_type makes the String key only
        // when the literal type is new.
        let property_name = property_name_text(self.ast, name);
        if property_name != INTERNAL_SYMBOL_NAME_MISSING {
            return self.get_string_literal_type(&property_name);
        }
        if is_expression(self.ast, name) {
            let t = self.check_expression(name);
            return self.get_regular_type_of_literal_type(t);
        }
        self.never_type
    }

    // Go: checker/checker.go:27394 isKeyTypeIncluded
    pub fn is_key_type_included(&self, key_type: TypeId, include: TypeFlags) -> bool {
        let ty = self.ty(key_type);
        ty.flags.intersects(include)
            || ty.flags.intersects(TypeFlags::INTERSECTION)
                && ty
                    .types()
                    .iter()
                    .any(|&t| self.is_key_type_included(t, include))
    }
}

// Go: checker/checker.go:27401 isInvalidComputedPropertyName
pub fn is_invalid_computed_property_name(ast: &Ast, node: Node) -> bool {
    let grandparent = node.parent(ast).parent(ast);
    (is_type_literal_node(ast, grandparent)
        || is_class_like(ast, grandparent)
        || is_interface_declaration(ast, grandparent))
        && is_binary_expression(ast, node.expression(ast))
        && node.expression(ast).operator_token(ast).kind(ast) == SyntaxKind::InKeyword
        && !is_accessor(ast, node.parent(ast))
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:27407 checkComputedPropertyName
    // PORT: Go holds a pointer to the links; here each access reads
    // `self.type_node_links.get(node)` again.
    pub fn check_computed_property_name(&mut self, node: Node) -> TypeId {
        let expression = node.expression(self.ast);
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let circular_constraint_type = self.circular_constraint_type;
            self.type_node_links.get(node).resolved_type = circular_constraint_type;
            if is_invalid_computed_property_name(self.ast, node) {
                let error_type = self.error_type;
                self.type_node_links.get(node).resolved_type = error_type;
                return error_type;
            }
            let resolved_type = self.check_expression(expression);
            self.type_node_links.get(node).resolved_type = resolved_type;
            // This will allow types number, string, symbol or any. It will also allow enums, the unknown
            // type, and any union of these types (like string | number).
            if self.ty(resolved_type).flags.intersects(TypeFlags::NULLABLE)
                || !self.is_type_assignable_to_kind(
                    resolved_type,
                    TypeFlags::STRING_LIKE | TypeFlags::NUMBER_LIKE | TypeFlags::ES_SYMBOL_LIKE,
                ) && {
                    let string_number_symbol_type = self.string_number_symbol_type;
                    !self.is_type_assignable_to(resolved_type, string_number_symbol_type)
                }
            {
                self.error(
                    node,
                    diag::A_computed_property_name_must_be_of_type_string_number_symbol_or_any,
                    args![],
                );
            }
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:27427 isNoInferType
    pub fn is_no_infer_type(&self, t: TypeId) -> bool {
        // A NoInfer<T> type is represented as a substitution type with a TypeFlags.Unknown constraint.
        self.ty(t).flags.intersects(TypeFlags::SUBSTITUTION)
            && self
                .ty(self.ty(t).as_substitution_type().constraint)
                .flags
                .intersects(TypeFlags::UNKNOWN)
    }

    // Go: checker/checker.go:27432 getSubstitutionIntersection
    pub fn get_substitution_intersection(&mut self, t: TypeId) -> TypeId {
        if self.is_no_infer_type(t) {
            return self.ty(t).as_substitution_type().base_type;
        }
        let constraint = self.ty(t).as_substitution_type().constraint;
        let base_type = self.ty(t).as_substitution_type().base_type;
        self.get_intersection_type(&[constraint, base_type])
    }

    // Go: checker/checker.go:27439 shouldDeferIndexType
    pub fn should_defer_index_type(&mut self, t: TypeId, index_flags: IndexFlags) -> bool {
        let flags = self.ty(t).flags;
        flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
            || self.is_generic_tuple_type(t)
            || self.is_generic_mapped_type(t) && self.get_name_type_from_mapped_type(t).is_some()
            || flags.intersects(TypeFlags::UNION)
                && !index_flags.intersects(IndexFlags::NO_REDUCIBLE_CHECK)
                && self.is_generic_reducible_type(t)
            || flags.intersects(TypeFlags::INTERSECTION)
                && self.maybe_type_of_kind(t, TypeFlags::INSTANTIABLE)
                && {
                    (0..self.ty(t).types().len())
                        .any(|i| self.is_empty_anonymous_object_type(self.type_at(t, i)))
                }
    }

    // Go: checker/checker.go:27447 getMappedTypeNameTypeKind
    pub fn get_mapped_type_name_type_kind(&mut self, t: TypeId) -> MappedTypeNameTypeKind {
        let name_type = self.get_name_type_from_mapped_type(t);
        if name_type.is_nil() {
            return MappedTypeNameTypeKind::NONE;
        }
        let type_parameter = self.get_type_parameter_from_mapped_type(t);
        if self.is_type_assignable_to(name_type, type_parameter) {
            return MappedTypeNameTypeKind::FILTERING;
        }
        MappedTypeNameTypeKind::REMAPPING
    }

    // Go: checker/checker.go:27458 getIndexTypeForGenericType
    pub fn get_index_type_for_generic_type(
        &mut self,
        t: TypeId,
        index_flags: IndexFlags,
    ) -> TypeId {
        let key = CachedTypeKey {
            kind: if index_flags.intersects(IndexFlags::STRINGS_ONLY) {
                CachedTypeKind::STRING_INDEX_TYPE
            } else {
                CachedTypeKind::INDEX_TYPE
            },
            type_id: t,
        };
        if let Some(&index_type) = self.cached_types.get(&key) {
            if index_type.is_some() {
                return index_type;
            }
        }
        let index_type = self.new_index_type(t, index_flags & IndexFlags::STRINGS_ONLY);
        self.cached_types.insert(key, index_type);
        index_type
    }

    // This roughly mirrors `resolveMappedTypeMembers` in the nongeneric case, except only reports a union of the keys calculated,
    // rather than manufacturing the properties. We can't just fetch the `constraintType` since that would ignore mappings
    // and mapping the `constraintType` directly ignores how mapped types map _properties_ and not keys (thus ignoring subtype
    // reduction in the constraintType) when possible.
    // @param noIndexSignatures Indicates if _string_ index signatures should be elided. (other index signatures are always reported)
    // Go: checker/checker.go:27476 getIndexTypeForMappedType
    pub fn get_index_type_for_mapped_type(&mut self, t: TypeId, index_flags: IndexFlags) -> TypeId {
        let type_parameter = self.get_type_parameter_from_mapped_type(t);
        let constraint_type = self.get_constraint_type_from_mapped_type(t);
        let mapped_target = self.ty(t).as_mapped_type().object.target;
        let name_type = self.get_name_type_from_mapped_type(if mapped_target.is_some() {
            mapped_target
        } else {
            t
        });
        if name_type.is_nil() && !index_flags.intersects(IndexFlags::NO_INDEX_SIGNATURES) {
            // no mapping and no filtering required, just quickly bail to returning the constraint in the common case
            return constraint_type;
        }
        let mut key_types: Vec<TypeId> = Vec::new();
        let mut add_member_for_key_type = |c: &mut Checker, key_type: TypeId| {
            let mut prop_name_type = key_type;
            if name_type.is_some() {
                let mapper = c.ty(t).as_mapped_type().object.mapper;
                let mapper = c.append_type_mapping(mapper, type_parameter, key_type);
                prop_name_type = c.instantiate_type(name_type, mapper);
            }
            // `keyof` currently always returns `string | number` for concrete `string` index signatures - the below ternary keeps that behavior for mapped types
            // See `getLiteralTypeFromProperties` where there's a similar ternary to cause the same behavior.
            key_types.push(if prop_name_type == c.string_type {
                c.string_or_number_type
            } else {
                prop_name_type
            });
        };
        // Calling getApparentType on the `T` of a `keyof T` in the constraint type of a generic mapped type can
        // trigger a circularity. For example, `T extends { [P in keyof T & string as Captitalize<P>]: any }` is
        // a circular definition. For this reason, we only eagerly manifest the keys if the constraint is non-generic.
        if self.is_generic_index_type(constraint_type) {
            if self.is_mapped_type_with_keyof_constraint_declaration(t) {
                // We have a generic index and a homomorphic mapping and a key remapping - we need to defer
                // the whole `keyof whatever` for later since it's not safe to resolve the shape of modifier type.
                return self.get_index_type_for_generic_type(t, index_flags);
            }
            // Include the generic component in the resulting type.
            self.for_each_type(constraint_type, &mut add_member_for_key_type);
        } else if self.is_mapped_type_with_keyof_constraint_declaration(t) {
            let modifiers_type = self.get_modifiers_type_from_mapped_type(t);
            let modifiers_type = self.get_apparent_type(modifiers_type);
            // The 'T' in 'keyof T'
            self.for_each_mapped_type_property_key_type_and_index_signature_key_type(
                modifiers_type,
                TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                index_flags.intersects(IndexFlags::STRINGS_ONLY),
                &mut add_member_for_key_type,
            );
        } else {
            let lower_bound = self.get_lower_bound_of_key_type(constraint_type);
            self.for_each_type(lower_bound, &mut add_member_for_key_type);
        }
        // We had to pick apart the constraintType to potentially map/filter it - compare the final resulting list with the
        // original constraintType, so we can return the union that preserves aliases/origin data if possible.
        let result;
        if index_flags.intersects(IndexFlags::NO_INDEX_SIGNATURES) {
            let union = self.get_union_type(&key_types);
            result = self.filter_type(union, &mut |c: &mut Checker, t: TypeId| {
                !c.ty(t).flags.intersects(TypeFlags::ANY | TypeFlags::STRING)
            });
        } else {
            result = self.get_union_type(&key_types);
        }
        if self.ty(result).flags.intersects(TypeFlags::UNION)
            && self.ty(constraint_type).flags.intersects(TypeFlags::UNION)
            && get_type_list_key(self.ty(result).types())
                == get_type_list_key(self.ty(constraint_type).types())
        {
            return constraint_type;
        }
        result
    }

    // Go: checker/checker.go:27528 getIndexedAccessType
    pub fn get_indexed_access_type(&mut self, object_type: TypeId, index_type: TypeId) -> TypeId {
        self.get_indexed_access_type_ex(object_type, index_type, AccessFlags::NONE, Node::NIL, None)
    }

    // Go: checker/checker.go:27532 getIndexedAccessTypeEx
    pub fn get_indexed_access_type_ex(
        &mut self,
        object_type: TypeId,
        index_type: TypeId,
        access_flags: AccessFlags,
        access_node: Node,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let mut result = self.get_indexed_access_type_or_undefined(
            object_type,
            index_type,
            access_flags,
            access_node,
            alias,
        );
        if result.is_nil() {
            result = if access_node.is_some() {
                self.error_type
            } else {
                self.unknown_type
            };
        }
        result
    }

    // SUBMILLI INTERVENTION (O-135): in `submilli` mode a read of a value (an
    // element access, an object pattern's element) of a member that a branded
    // primitive's values have not is `undefined` (`hook_brand_element`, row
    // `brand-member`, D-987); the pin's body is `get_stated_indexed_access_type`;
    // Go: checker/checker.go:getIndexedAccessTypeOrUndefined
    pub fn get_indexed_access_type_or_undefined(
        &mut self,
        object_type: TypeId,
        index_type: TypeId,
        access_flags: AccessFlags,
        access_node: Node,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let stated = self.get_stated_indexed_access_type(
            object_type,
            index_type,
            access_flags,
            access_node,
            alias,
        );
        // SUBMILLI INTERVENTION (O-186): `ns["b"]` and `const { b } = ns` of a
        // module's variable of no written type, as `ns.b`
        // (`hook_undetermined_element`, row `evolving-variable-fallback`,
        // D-986); Go: checker/checker.go:getIndexedAccessTypeOrUndefined
        let stated = self.hook_undetermined_element((object_type, index_type), access_node, stated);
        self.hook_brand_element((object_type, index_type), access_flags, access_node, stated)
    }

    // Go: checker/checker.go:27540 getIndexedAccessTypeOrUndefined
    // Returns `TypeId::NIL` where Go returns nil.
    fn get_stated_indexed_access_type(
        &mut self,
        object_type: TypeId,
        index_type: TypeId,
        access_flags: AccessFlags,
        access_node: Node,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let mut index_type = index_type;
        let mut access_flags = access_flags;
        if object_type == self.wildcard_type || index_type == self.wildcard_type {
            return self.wildcard_type;
        }
        let object_type = self.get_reduced_type(object_type);
        // If the object type has a string index signature and no other members we know that the result will
        // always be the type of that index signature and we can simplify accordingly.
        let is_string_index_signature_only_type = self.is_string_index_signature_only_type.clone();
        if is_string_index_signature_only_type(self, object_type)
            && !self.ty(index_type).flags.intersects(TypeFlags::NULLABLE)
            && self.is_type_assignable_to_kind(index_type, TypeFlags::STRING | TypeFlags::NUMBER)
        {
            index_type = self.string_type;
        }
        // In noUncheckedIndexedAccess mode, indexed access operations that occur in an expression in a read position and resolve to
        // an index signature have 'undefined' included in their type.
        if self.compiler_options.no_unchecked_indexed_access == Tristate::True
            && access_flags.intersects(AccessFlags::EXPRESSION_POSITION)
        {
            access_flags |= AccessFlags::INCLUDE_UNDEFINED;
        }
        // If the index type is generic, or if the object type is generic and doesn't originate in an expression and
        // the operation isn't exclusively indexing the fixed (non-variadic) portion of a tuple type, we are performing
        // a higher-order index access where we cannot meaningfully access the properties of the object type. Note that
        // for a generic T and a non-generic K, we eagerly resolve T[K] if it originates in an expression. This is to
        // preserve backwards compatibility. For example, an element access 'this["foo"]' has always been resolved
        // eagerly using the constraint type of 'this' at the given location.
        if self.should_defer_indexed_access_type(object_type, index_type, access_node) {
            if self
                .ty(object_type)
                .flags
                .intersects(TypeFlags::ANY_OR_UNKNOWN)
            {
                return object_type;
            }
            // Defer the operation by creating an indexed access type.
            let persistent_access_flags = access_flags & AccessFlags::PERSISTENT;
            let key = self.get_indexed_access_key(
                object_type,
                index_type,
                access_flags,
                alias.as_deref(),
            );
            // PORT: it is found in a table of them all (D-2112).
            self.spend(FAR_STEPS);
            let mut t = self
                .indexed_access_types
                .get(&key)
                .copied()
                .unwrap_or(TypeId::NIL);
            if t.is_nil() {
                t = self.new_indexed_access_type(object_type, index_type, persistent_access_flags);
                self.ty_mut(t).alias = alias;
                self.indexed_access_types.insert(key, t);
            }
            return t;
        }
        // In the following we resolve T[K] to the type of the property in T selected by K.
        // We treat boolean as different from other unions to improve errors;
        // skipping straight to getPropertyTypeForIndexType gives errors with 'boolean' instead of 'true'.
        let apparent_object_type = self.get_reduced_apparent_type(object_type);
        if self.ty(index_type).flags.intersects(TypeFlags::UNION)
            && !self.ty(index_type).flags.intersects(TypeFlags::BOOLEAN)
        {
            let mut prop_types: Vec<TypeId> = Vec::new();
            let mut was_missing_prop = false;
            for i in 0..self.ty(index_type).types().len() {
                let t = self.type_at(index_type, i);
                let extra = if was_missing_prop {
                    AccessFlags::SUPPRESS_NO_IMPLICIT_ANY_ERROR
                } else {
                    AccessFlags::NONE
                };
                let prop_type = self.get_property_type_for_index_type(
                    object_type,
                    apparent_object_type,
                    t,
                    index_type,
                    access_node,
                    access_flags | extra,
                );
                if prop_type.is_some() {
                    prop_types.push(prop_type);
                } else if access_node.is_nil() {
                    // If there's no error node, we can immediately stop, since error reporting is off
                    return TypeId::NIL;
                } else {
                    // Otherwise we set a flag and return at the end of the loop so we still mark all errors
                    was_missing_prop = true;
                }
            }
            if was_missing_prop {
                return TypeId::NIL;
            }
            if access_flags.intersects(AccessFlags::WRITING) {
                return self.get_intersection_type_ex(&prop_types, IntersectionFlags::NONE, alias);
            }
            return self.get_union_type_ex(
                &prop_types,
                UnionReduction::LITERAL,
                alias,
                TypeId::NIL,
            );
        }
        self.get_property_type_for_index_type(
            object_type,
            apparent_object_type,
            index_type,
            index_type,
            access_node,
            access_flags | AccessFlags::CACHE_SYMBOL | AccessFlags::REPORT_DEPRECATED,
        )
    }
    // Go: checker/checker.go:27606 getPropertyTypeForIndexType
    pub fn get_property_type_for_index_type(
        &mut self,
        original_object_type: TypeId,
        object_type: TypeId,
        index_type: TypeId,
        full_index_type: TypeId,
        access_node: Node,
        access_flags: AccessFlags,
    ) -> TypeId {
        let mut access_expression = Node::NIL;
        if access_node.is_some() && is_element_access_expression(self.ast, access_node) {
            access_expression = access_node;
        }
        // PERF: `prop_name` is an interned `Name`, so the property lookup
        // below compares ids; messages print its text.
        let mut prop_name = Name::default();
        let mut has_prop_name = false;
        if !(access_node.is_some() && is_private_identifier(self.ast, access_node)) {
            prop_name = self.get_property_name_from_index_as_name(index_type, access_node);
            has_prop_name = prop_name != Name::INTERNAL_MISSING;
        }
        if has_prop_name {
            if access_flags.intersects(AccessFlags::CONTEXTUAL) {
                let mut t = self.get_type_of_property_of_contextual_type(object_type, &prop_name);
                if t.is_nil() {
                    t = self.any_type;
                }
                return t;
            }
            let prop = self.get_property_of_type(object_type, &prop_name);
            if prop.is_some() {
                if access_flags.intersects(AccessFlags::REPORT_DEPRECATED)
                    && access_node.is_some()
                    && !self.sym(prop).declarations.is_empty()
                    && self.is_deprecated_symbol(prop)
                    && self.is_uncalled_function_reference(access_node, prop)
                {
                    let deprecated_node = if access_expression.is_some() {
                        access_expression.argument_expression(self.ast)
                    } else if is_indexed_access_type_node(self.ast, access_node) {
                        access_node.index_type(self.ast)
                    } else {
                        access_node
                    };
                    let declarations = self.sym(prop).declarations.clone();
                    self.add_deprecated_suggestion(
                        deprecated_node,
                        &declarations,
                        self.ast.names.text(&prop_name),
                    );
                }
                if access_expression.is_some() {
                    let object_symbol = self.ty(object_type).symbol;
                    let is_self_type_access = self
                        .is_self_type_access(access_expression.expression(self.ast), object_symbol);
                    self.mark_property_as_referenced(prop, access_expression, is_self_type_access);
                    if self.is_assignment_to_readonly_entity(
                        access_expression,
                        prop,
                        get_assignment_target_kind(self.ast, access_expression),
                    ) {
                        let prop_string = self.symbol_to_string(prop);
                        self.error(
                            access_expression.argument_expression(self.ast),
                            diag::Cannot_assign_to_0_because_it_is_a_read_only_property,
                            args![prop_string],
                        );
                        return TypeId::NIL;
                    }
                    if access_flags.intersects(AccessFlags::CACHE_SYMBOL) {
                        self.symbol_node_links.get(access_node).resolved_symbol = prop;
                    }
                    if self.is_this_property_access_in_constructor(access_expression, prop) {
                        return self.auto_type;
                    }
                }
                // SUBMILLI INTERVENTION (D-1525): the read by a key, in a
                // generic function, of the value of `Object.assign` leaves
                // out at an instance the member whose type is inferred from
                // the read (`hook_member_of_a_read`, row
                // `object-assign-record-source`, O-596); Go:
                // checker/checker.go:getPropertyTypeForIndexType
                if access_node.is_nil()
                    && let Some(read) = self.hook_member_of_a_read(object_type, prop)
                {
                    return read;
                }
                let prop_type = if access_flags.intersects(AccessFlags::WRITING) {
                    self.get_write_type_of_symbol(prop)
                } else {
                    self.get_type_of_symbol(prop)
                };
                if access_expression.is_some()
                    && get_assignment_target_kind(self.ast, access_expression)
                        != AssignmentKind::DEFINITE
                {
                    let flow_type = self.get_flow_type_of_reference(access_expression, prop_type);
                    // SUBMILLI INTERVENTION (D-243): the record of the access
                    // says the walk narrowed the property its key names; the
                    // type is unchanged; nothing in `pin` mode; Go:
                    // checker/checker.go:getPropertyTypeForIndexType
                    if flow_type != prop_type {
                        self.note_access_narrowed(access_expression);
                    }
                    return flow_type;
                } else if access_node.is_some()
                    && is_indexed_access_type_node(self.ast, access_node)
                    && self.contains_missing_type(prop_type)
                {
                    let undefined_type = self.undefined_type;
                    return self.get_union_type(&[prop_type, undefined_type]);
                } else {
                    return prop_type;
                }
            }
            if self.every_type(object_type, &mut |c: &mut Checker, t: TypeId| {
                c.is_tuple_type(t)
            }) && is_numeric_literal_name(self.ast.names.text(&prop_name))
            {
                let index = Number::from_string(self.ast.names.text(&prop_name));
                if access_node.is_some()
                    && self.every_type(object_type, &mut |c: &mut Checker, t: TypeId| {
                        !c.target_tuple_type(t)
                            .combined_flags
                            .intersects(ElementFlags::VARIABLE)
                    })
                    && !access_flags.intersects(AccessFlags::ALLOW_MISSING)
                {
                    let index_node = get_index_node_for_access_expression(self.ast, access_node);
                    if self.is_tuple_type(object_type) {
                        if index < Number(0.0) {
                            self.error(
                                index_node,
                                diag::A_tuple_type_cannot_be_indexed_with_a_negative_value,
                                args![],
                            );
                            return self.undefined_type;
                        }
                        let type_string = self.type_to_string_exported(object_type);
                        let arity = self.get_type_reference_arity(object_type);
                        self.error(
                            index_node,
                            diag::Tuple_type_0_of_length_1_has_no_element_at_index_2,
                            args![type_string, arity, self.ast.names.text(&prop_name)],
                        );
                    } else {
                        let type_string = self.type_to_string_exported(object_type);
                        self.error(
                            index_node,
                            diag::Property_0_does_not_exist_on_type_1,
                            args![self.ast.names.text(&prop_name), type_string],
                        );
                    }
                }
                if index >= Number(0.0) {
                    let number_type = self.number_type;
                    let index_info = self.get_index_info_of_type(object_type, number_type);
                    self.error_if_writing_to_readonly_index(
                        index_info,
                        object_type,
                        access_expression,
                    );
                    let undefined_like_type =
                        if access_flags.intersects(AccessFlags::INCLUDE_UNDEFINED) {
                            self.missing_type
                        } else {
                            TypeId::NIL
                        };
                    return self.get_tuple_element_type_out_of_start_count(
                        object_type,
                        index,
                        undefined_like_type,
                    );
                }
            }
        }
        if !self.ty(index_type).flags.intersects(TypeFlags::NULLABLE)
            && self.is_type_assignable_to_kind(
                index_type,
                TypeFlags::STRING_LIKE | TypeFlags::NUMBER_LIKE | TypeFlags::ES_SYMBOL_LIKE,
            )
        {
            if self
                .ty(object_type)
                .flags
                .intersects(TypeFlags::ANY | TypeFlags::NEVER)
            {
                return object_type;
            }
            // If no index signature is applicable, we default to the string index signature. In effect, this means the string
            // index signature applies even when accessing with a symbol-like type.
            let mut index_info = self.get_applicable_index_info(object_type, index_type);
            if index_info.is_nil() {
                let string_type = self.string_type;
                index_info = self.get_index_info_of_type(object_type, string_type);
            }
            if index_info.is_some() {
                let info_key_type = self.index_info(index_info).key_type;
                let info_value_type = self.index_info(index_info).value_type;
                // SUBMILLI INTERVENTION (D-1486): a key read off the value of
                // `Object.assign` is of the members it may name too
                // (`hook_read_by_key`, row `object-assign-record-source`,
                // O-596); Go: checker/checker.go:getPropertyTypeForIndexType
                let info_value_type = self.hook_read_by_key(
                    (original_object_type, object_type),
                    index_type,
                    info_value_type,
                    (access_flags, access_node),
                );
                if access_flags.intersects(AccessFlags::NO_INDEX_SIGNATURES)
                    && info_key_type != self.number_type
                {
                    if access_expression.is_some() {
                        if access_flags.intersects(AccessFlags::WRITING) {
                            let type_string = self.type_to_string_exported(original_object_type);
                            self.error(
                                access_expression,
                                diag::Type_0_is_generic_and_can_only_be_indexed_for_reading,
                                args![type_string],
                            );
                        } else {
                            let index_string = self.type_to_string_exported(index_type);
                            let object_string = self.type_to_string_exported(original_object_type);
                            self.error(
                                access_expression,
                                diag::Type_0_cannot_be_used_to_index_type_1,
                                args![index_string, object_string],
                            );
                        }
                    }
                    return TypeId::NIL;
                }
                if access_node.is_some()
                    && info_key_type == self.string_type
                    && !self.is_type_assignable_to_kind(
                        index_type,
                        TypeFlags::STRING | TypeFlags::NUMBER,
                    )
                {
                    let index_node = get_index_node_for_access_expression(self.ast, access_node);
                    let index_string = self.type_to_string_exported(index_type);
                    self.error(
                        index_node,
                        diag::Type_0_cannot_be_used_as_an_index_type,
                        args![index_string],
                    );
                    if access_flags.intersects(AccessFlags::INCLUDE_UNDEFINED) {
                        let missing_type = self.missing_type;
                        return self.get_union_type(&[info_value_type, missing_type]);
                    } else {
                        return info_value_type;
                    }
                }
                self.error_if_writing_to_readonly_index(index_info, object_type, access_expression);
                // When accessing an enum object with its own type,
                // e.g. E[E.A] for enum E { A }, undefined shouldn't
                // be included in the result type
                if access_flags.intersects(AccessFlags::INCLUDE_UNDEFINED) {
                    let object_symbol = self.ty(object_type).symbol;
                    let index_symbol = self.ty(index_type).symbol;
                    let is_own_enum_access = object_symbol.is_some()
                        && self
                            .sym(object_symbol)
                            .flags
                            .intersects(SymbolFlags::REGULAR_ENUM | SymbolFlags::CONST_ENUM)
                        && (index_symbol.is_some()
                            && self
                                .ty(index_type)
                                .flags
                                .intersects(TypeFlags::ENUM_LITERAL)
                            && self.get_parent_of_symbol(index_symbol) == object_symbol);
                    if !is_own_enum_access {
                        let missing_type = self.missing_type;
                        return self.get_union_type(&[info_value_type, missing_type]);
                    }
                }
                return info_value_type;
            }
            if self.ty(index_type).flags.intersects(TypeFlags::NEVER) {
                return self.never_type;
            }
            if access_expression.is_some() && !self.is_const_enum_object_type(object_type) {
                if self.is_object_literal_type(object_type) {
                    let index_flags = self.ty(index_type).flags;
                    if self.no_implicit_any
                        && index_flags
                            .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL)
                    {
                        let value_string = self.ty(index_type).as_literal_type().value_arg();
                        let type_string = self.type_to_string_exported(object_type);
                        self.add_diagnostic(create_diagnostic_for_node(
                            self.ast,
                            access_expression,
                            diag::Property_0_does_not_exist_on_type_1,
                            args![value_string, type_string],
                        ));
                        return self.undefined_type;
                    } else if index_flags.intersects(TypeFlags::NUMBER | TypeFlags::STRING) {
                        let properties =
                            self.ty(object_type).as_structured_type().properties.clone();
                        let mut types: Vec<TypeId> = Vec::with_capacity(properties.len() + 1);
                        for prop in properties {
                            types.push(self.get_type_of_symbol(prop));
                        }
                        types.push(self.undefined_type);
                        return self.get_union_type(&types);
                    }
                }
                let global_this_symbol = self.global_this_symbol;
                let is_block_scoped_global_this_property =
                    self.ty(object_type).symbol == global_this_symbol && has_prop_name && {
                        let exports = self.sym(global_this_symbol).exports;
                        let export = self.symbols.get(exports, &prop_name);
                        export.is_some()
                            && self.sym(export).flags.intersects(SymbolFlags::BLOCK_SCOPED)
                    };
                if is_block_scoped_global_this_property {
                    let type_string = self.type_to_string_exported(object_type);
                    self.error(
                        access_expression,
                        diag::Property_0_does_not_exist_on_type_1,
                        args![self.ast.names.text(&prop_name), type_string],
                    );
                } else if self.no_implicit_any
                    && !access_flags.intersects(AccessFlags::SUPPRESS_NO_IMPLICIT_ANY_ERROR)
                {
                    if has_prop_name
                        && self
                            .type_has_static_property(self.ast.names.text(&prop_name), object_type)
                    {
                        let type_name = self.type_to_string_exported(object_type);
                        let suggestion = format!(
                            "{}[{}]",
                            type_name,
                            get_text_of_node(
                                self.ast,
                                access_expression.argument_expression(self.ast)
                            )
                        );
                        self.error(
                            access_expression,
                            diag::Property_0_does_not_exist_on_type_1_Did_you_mean_to_access_the_static_member_2_instead,
                            args![self.ast.names.text(&prop_name) /* as string */, type_name, suggestion],
                        );
                    } else if {
                        let number_type = self.number_type;
                        self.get_index_type_of_type(object_type, number_type)
                            .is_some()
                    } {
                        self.error(
                            access_expression.argument_expression(self.ast),
                            diag::Element_implicitly_has_an_any_type_because_index_expression_is_not_of_type_number,
                            args![],
                        );
                    } else {
                        let mut suggestion = String::new();
                        if has_prop_name {
                            suggestion = self.get_suggestion_for_nonexistent_property(
                                self.ast.names.text(&prop_name),
                                object_type,
                            );
                        }
                        if !suggestion.is_empty() {
                            let type_string = self.type_to_string_exported(object_type);
                            self.error(
                                access_expression.argument_expression(self.ast),
                                diag::Property_0_does_not_exist_on_type_1_Did_you_mean_2,
                                args![
                                    self.ast.names.text(&prop_name), /* as string */
                                    type_string,
                                    suggestion
                                ],
                            );
                        } else {
                            suggestion = self.get_suggestion_for_nonexistent_index_signature(
                                object_type,
                                access_expression,
                                index_type,
                            );
                            if !suggestion.is_empty() {
                                let type_string = self.type_to_string_exported(object_type);
                                self.error(
                                    access_expression,
                                    diag::Element_implicitly_has_an_any_type_because_type_0_has_no_index_signature_Did_you_mean_to_call_1,
                                    args![type_string, suggestion],
                                );
                            } else {
                                let index_flags = self.ty(index_type).flags;
                                let mut diagnostic: Option<Diagnostic> = None;
                                if index_flags.intersects(TypeFlags::ENUM_LITERAL) {
                                    let index_string = self.type_to_string_exported(index_type);
                                    let type_string = self.type_to_string_exported(object_type);
                                    diagnostic = Some(new_diagnostic_for_node(
                                        self.ast,
                                        access_expression,
                                        diag::Property_0_does_not_exist_on_type_1,
                                        args![format!("[{}]", index_string), type_string],
                                    ));
                                } else if index_flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL) {
                                    let index_symbol = self.ty(index_type).symbol;
                                    let symbol_name = self
                                        .get_fully_qualified_name(index_symbol, access_expression);
                                    let type_string = self.type_to_string_exported(object_type);
                                    diagnostic = Some(new_diagnostic_for_node(
                                        self.ast,
                                        access_expression,
                                        diag::Property_0_does_not_exist_on_type_1,
                                        args![format!("[{}]", symbol_name), type_string],
                                    ));
                                } else if index_flags.intersects(TypeFlags::STRING_LITERAL) {
                                    let value_string =
                                        self.ty(index_type).as_literal_type().value_arg();
                                    let type_string = self.type_to_string_exported(object_type);
                                    diagnostic = Some(new_diagnostic_for_node(
                                        self.ast,
                                        access_expression,
                                        diag::Property_0_does_not_exist_on_type_1,
                                        args![value_string, type_string],
                                    ));
                                } else if index_flags.intersects(TypeFlags::NUMBER_LITERAL) {
                                    let value_string =
                                        self.ty(index_type).as_literal_type().value_arg();
                                    let type_string = self.type_to_string_exported(object_type);
                                    diagnostic = Some(new_diagnostic_for_node(
                                        self.ast,
                                        access_expression,
                                        diag::Property_0_does_not_exist_on_type_1,
                                        args![value_string, type_string],
                                    ));
                                } else if index_flags
                                    .intersects(TypeFlags::NUMBER | TypeFlags::STRING)
                                {
                                    let index_string = self.type_to_string_exported(index_type);
                                    let type_string = self.type_to_string_exported(object_type);
                                    diagnostic = Some(new_diagnostic_for_node(self.ast,
                                        access_expression,
                                        diag::No_index_signature_with_a_parameter_of_type_0_was_found_on_type_1,
                                        args![index_string, type_string],
                                    ));
                                }
                                let full_index_string =
                                    self.type_to_string_exported(full_index_type);
                                let type_string = self.type_to_string_exported(object_type);
                                self.add_diagnostic(new_diagnostic_chain_for_node(self.ast,
                                    diagnostic,
                                    access_expression,
                                    diag::Element_implicitly_has_an_any_type_because_expression_of_type_0_can_t_be_used_to_index_type_1,
                                    args![full_index_string, type_string],
                                ));
                            }
                        }
                    }
                }
                return TypeId::NIL;
            }
        }
        if access_flags.intersects(AccessFlags::ALLOW_MISSING)
            && self.is_object_literal_type(object_type)
        {
            return self.undefined_type;
        }
        if access_node.is_some() {
            let index_node = get_index_node_for_access_expression(self.ast, access_node);
            let index_flags = self.ty(index_type).flags;
            if index_node.kind(self.ast) != SyntaxKind::BigIntLiteral
                && index_flags.intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL)
            {
                let value_string = self.ty(index_type).as_literal_type().value_arg();
                let type_string = self.type_to_string_exported(object_type);
                self.error(
                    index_node,
                    diag::Property_0_does_not_exist_on_type_1,
                    args![value_string, type_string],
                );
            } else if index_flags.intersects(TypeFlags::STRING | TypeFlags::NUMBER) {
                let type_string = self.type_to_string_exported(object_type);
                let index_string = self.type_to_string_exported(index_type);
                self.error(
                    index_node,
                    diag::Type_0_has_no_matching_index_signature_for_type_1,
                    args![type_string, index_string],
                );
            } else {
                let type_string = if index_node.kind(self.ast) == SyntaxKind::BigIntLiteral {
                    "bigint".to_string()
                } else {
                    self.type_to_string_exported(index_type)
                };
                self.error(
                    index_node,
                    diag::Type_0_cannot_be_used_as_an_index_type,
                    args![type_string],
                );
            }
        }
        if self.is_type_any(index_type) {
            return index_type;
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:27820 typeHasStaticProperty
    pub fn type_has_static_property(&mut self, prop_name: &str, containing_type: TypeId) -> bool {
        let containing_symbol = self.ty(containing_type).symbol;
        if containing_symbol.is_some() {
            let symbol_type = self.get_type_of_symbol(containing_symbol);
            let prop = self.get_property_of_type(symbol_type, &self.ast.names.intern(prop_name));
            return prop.is_some()
                && self.sym(prop).value_declaration.is_some()
                && is_static(self.ast, self.sym(prop).value_declaration);
        }
        false
    }

    // Go: checker/checker.go:27828 getSuggestionForNonexistentProperty
    pub fn get_suggestion_for_nonexistent_property(
        &mut self,
        name: &str,
        containing_type: TypeId,
    ) -> String {
        let properties = self.get_properties_of_type(containing_type);
        let symbol = self.get_spelling_suggestion_for_name(name, &properties, SymbolFlags::VALUE);
        if symbol.is_some() {
            return self.ast.names.text(&self.sym(symbol).name).to_string();
        }
        String::new()
    }

    // Go: checker/checker.go:27836 getSuggestionForNonexistentIndexSignature
    pub fn get_suggestion_for_nonexistent_index_signature(
        &mut self,
        object_type: TypeId,
        expr: Node,
        keyed_type: TypeId,
    ) -> String {
        // check if object type has setter or getter
        let has_prop = |c: &mut Checker, name: &str| -> bool {
            let prop = c.get_property_of_object_type(object_type, &c.ast.names.intern(name));
            if prop.is_some() {
                let prop_type = c.get_type_of_symbol(prop);
                let s = c.get_single_call_signature(prop_type);
                return s.is_some() && c.get_min_argument_count(s) >= 1 && {
                    let param_type = c.get_type_at_position(s, 0);
                    c.is_type_assignable_to(keyed_type, param_type)
                };
            }
            false
        };
        let suggested_method = if is_assignment_target(self.ast, expr) {
            "set"
        } else {
            "get"
        };
        if !has_prop(self, suggested_method) {
            return String::new();
        }
        let suggestion =
            try_get_property_access_or_identifier_to_string(self.ast, expr.expression(self.ast));
        if suggestion.is_empty() {
            return suggested_method.to_string();
        }
        suggestion + "." + suggested_method
    }

    // Go: checker/checker.go:27857 getSuggestedTypeForNonexistentStringLiteralType
    pub fn get_suggested_type_for_nonexistent_string_literal_type(
        &mut self,
        source: TypeId,
        target: TypeId,
    ) -> TypeId {
        // PORT: Go `getStringLiteralValue(t)` is `t.AsLiteralType().value.(string)`; it is read
        // inline here so the name callback only needs `&self`.
        let string_literal_value = |c: &Checker, t: TypeId| -> String {
            match c.ty(t).as_literal_type().value() {
                Some(LiteralValue::String(s)) => s.clone(),
                _ => panic!("interface conversion: value is not a string"),
            }
        };
        let candidates: Vec<TypeId> = self
            .ty(target)
            .types()
            .iter()
            .copied()
            .filter(|&t| self.ty(t).flags.intersects(TypeFlags::STRING_LITERAL))
            .collect();
        let source_value = string_literal_value(self, source);
        let this: &Checker = self;
        get_spelling_suggestion_with_max_candidate_count(
            &source_value,
            candidates,
            |t: &TypeId| string_literal_value(this, *t),
            |a: &TypeId, b: &TypeId| this.compare_types(*a, *b),
            1000,
            |steps| {
                this.spend(steps);
                !this.out_of_work()
            },
        )
    }
}

// Go: checker/checker.go:27862 getIndexNodeForAccessExpression
pub fn get_index_node_for_access_expression(ast: &Ast, access_node: Node) -> Node {
    match access_node.kind(ast) {
        SyntaxKind::ElementAccessExpression => return access_node.argument_expression(ast),
        SyntaxKind::IndexedAccessType => return access_node.index_type(ast),
        SyntaxKind::ComputedPropertyName => return access_node.expression(ast),
        _ => {}
    }
    access_node
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:27874 errorIfWritingToReadonlyIndex
    pub fn error_if_writing_to_readonly_index(
        &mut self,
        index_info: IndexInfoId,
        object_type: TypeId,
        access_expression: Node,
    ) {
        if index_info.is_some()
            && self.index_info(index_info).is_readonly
            && access_expression.is_some()
            && (is_assignment_target(self.ast, access_expression)
                || is_delete_target(self.ast, access_expression))
        {
            let type_string = self.type_to_string_exported(object_type);
            self.error(
                access_expression,
                diag::Index_signature_in_type_0_only_permits_reading,
                args![type_string],
            );
        }
    }

    // Go: checker/checker.go:27880 isSelfTypeAccess
    pub fn is_self_type_access(&mut self, name: Node, parent: SymbolId) -> bool {
        name.kind(self.ast) == SyntaxKind::ThisKeyword
            || parent.is_some()
                && is_entity_name_expression(self.ast, name)
                && parent == self.get_resolved_symbol(get_first_identifier(self.ast, name))
    }

    // Go: checker/checker.go:27884 isAssignmentToReadonlyEntity
    pub fn is_assignment_to_readonly_entity(
        &mut self,
        expr: Node,
        symbol: SymbolId,
        assignment_kind: AssignmentKind,
    ) -> bool {
        if assignment_kind == AssignmentKind::NONE {
            // no assignment means it doesn't matter whether the entity is readonly
            return false;
        }
        if is_access_expression(self.ast, expr) {
            let node = skip_parentheses(self.ast, expr.expression(self.ast));
            if is_identifier(self.ast, node) {
                self.get_resolved_symbol(node);
            }
        }
        if self.is_readonly_symbol(symbol) {
            // Allow assignments to readonly properties within constructors of the same class declaration.
            if self.sym(symbol).flags.intersects(SymbolFlags::PROPERTY)
                && is_access_expression(self.ast, expr)
                && expr.expression(self.ast).kind(self.ast) == SyntaxKind::ThisKeyword
            {
                // Look for if this is the constructor for the class that `symbol` is a property of.
                let ctor = self.get_control_flow_container(expr);
                if ctor.is_nil() || !is_constructor_declaration(self.ast, ctor) {
                    return true;
                }
                let value_declaration = self.sym(symbol).value_declaration;
                if value_declaration.is_some() {
                    let is_assignment_declaration =
                        is_binary_expression(self.ast, value_declaration);
                    let is_local_property_declaration =
                        ctor.parent(self.ast) == value_declaration.parent(self.ast);
                    let is_local_parameter_property = ctor == value_declaration.parent(self.ast);
                    let is_local_this_property_assignment = is_assignment_declaration && {
                        let parent = self.sym(symbol).parent;
                        self.sym(parent).value_declaration == ctor.parent(self.ast)
                    };
                    let is_local_this_property_assignment_constructor_function =
                        is_assignment_declaration && {
                            let parent = self.sym(symbol).parent;
                            self.sym(parent).value_declaration == ctor
                        };
                    let is_writeable_symbol = is_local_property_declaration
                        || is_local_parameter_property
                        || is_local_this_property_assignment
                        || is_local_this_property_assignment_constructor_function;
                    return !is_writeable_symbol;
                }
            }
            return true;
        }
        if is_access_expression(self.ast, expr) {
            // references through namespace import should be readonly
            let node = skip_parentheses(self.ast, expr.expression(self.ast));
            if is_identifier(self.ast, node) {
                let expression_symbol = self.get_resolved_symbol(node);
                if self
                    .sym(expression_symbol)
                    .flags
                    .intersects(SymbolFlags::ALIAS)
                {
                    let declaration = self.get_declaration_of_alias_symbol(expression_symbol);
                    return declaration.is_some() && is_namespace_import(self.ast, declaration);
                }
            }
        }
        false
    }

    // Go: checker/checker.go:27933 isThisPropertyAccessInConstructor
    // PERF: chkA. Go compares `GetThisContainer(node)`, which is never nil,
    // with the constructor. With no constructor the answer is false, so the
    // walk (it only reads the tree) is not made.
    pub fn is_this_property_access_in_constructor(&mut self, node: Node, prop: SymbolId) -> bool {
        let mut constructor = Node::NIL;
        if is_this_property(self.ast, node) && self.is_auto_typed_property(prop) {
            constructor = self.get_declaring_constructor(prop);
        }
        constructor.is_some()
            && get_this_container(
                self.ast, node, true,  /*includeArrowFunctions*/
                false, /*includeClassComputedPropertyName*/
            ) == constructor
    }

    // Go: checker/checker.go:27943 isAutoTypedProperty
    pub fn is_auto_typed_property(&mut self, symbol: SymbolId) -> bool {
        // A property is auto-typed when its declaration has no type annotation or initializer and we're in
        // noImplicitAny mode or a .js file.
        let declaration = self.sym(symbol).value_declaration;
        declaration.is_some()
            && is_property_declaration(self.ast, declaration)
            && declaration.type_(self.ast).is_nil()
            && declaration.initializer(self.ast).is_nil()
            && self.no_implicit_any
    }

    // Go: checker/checker.go:27950 getDeclaringConstructor
    pub fn get_declaring_constructor(&mut self, symbol: SymbolId) -> Node {
        let declarations = self.sym(symbol).declarations.clone();
        for &declaration in declarations.iter() {
            let container = get_this_container(
                self.ast,
                declaration,
                false, /*includeArrowFunctions*/
                false, /*includeClassComputedPropertyName*/
            );
            if container.is_some() && is_constructor_declaration(self.ast, container) {
                return container;
            }
        }
        Node::NIL
    }

    // Go: checker/checker.go:27960 getPropertyNameFromIndex
    pub fn get_property_name_from_index(
        &mut self,
        index_type: TypeId,
        access_node: Node,
    ) -> String {
        if self.is_type_usable_as_property_name(index_type) {
            return self.get_property_name_from_type(index_type);
        }
        if access_node.is_some() && is_property_name(self.ast, access_node) {
            return get_property_name_for_property_name_node(self.ast, access_node);
        }
        INTERNAL_SYMBOL_NAME_MISSING.to_string()
    }

    /// `get_property_name_from_index` as an interned `Name`. String literal
    /// and unique symbol names are interned from the type with no `String`.
    pub fn get_property_name_from_index_as_name(
        &mut self,
        index_type: TypeId,
        access_node: Node,
    ) -> Name {
        if self.is_type_usable_as_property_name(index_type) {
            return self.get_property_name_from_type_as_name(index_type);
        }
        if access_node.is_some() && is_property_name(self.ast, access_node) {
            return self
                .ast
                .names
                .intern(&get_property_name_for_property_name_node(
                    self.ast,
                    access_node,
                ));
        }
        Name::INTERNAL_MISSING
    }

    // Go: checker/checker.go:27970 isStringIndexSignatureOnlyTypeWorker
    pub fn is_string_index_signature_only_type_worker(&mut self, t: TypeId) -> bool {
        let flags = self.ty(t).flags;
        (flags.intersects(TypeFlags::OBJECT)
            && !self.is_generic_mapped_type(t)
            && self.get_properties_of_type_count(t) == 0
            && self.get_index_infos_of_type(t).len() == 1
            && {
                let string_type = self.string_type;
                self.get_index_info_of_type(t, string_type).is_some()
            })
            || (flags.intersects(TypeFlags::UNION_OR_INTERSECTION)
                && (0..self.ty(t).types().len())
                    .all(|i| self.is_string_index_signature_only_type(self.type_at(t, i))))
    }

    // Go: checker/checker.go:27975 shouldDeferIndexedAccessType
    pub fn should_defer_indexed_access_type(
        &mut self,
        object_type: TypeId,
        index_type: TypeId,
        access_node: Node,
    ) -> bool {
        if self.is_generic_index_type(index_type) {
            return true;
        }
        if access_node.is_some() && !is_indexed_access_type_node(self.ast, access_node) {
            return self.is_generic_tuple_type(object_type) && {
                let limit = get_total_fixed_element_count(self.target_tuple_type(object_type));
                !self.index_type_less_than(index_type, limit)
            };
        }
        (self.is_generic_object_type(object_type)
            && !(self.is_tuple_type(object_type) && {
                let limit = get_total_fixed_element_count(self.target_tuple_type(object_type));
                self.index_type_less_than(index_type, limit)
            }))
            || self.is_generic_reducible_type(object_type)
    }

    // Go: checker/checker.go:27986 indexTypeLessThan
    pub fn index_type_less_than(&mut self, index_type: TypeId, limit: i32) -> bool {
        self.every_type(index_type, &mut |c: &mut Checker, t: TypeId| {
            if c.ty(t)
                .flags
                .intersects(TypeFlags::STRING_OR_NUMBER_LITERAL)
            {
                let prop_name = c.get_property_name_from_type(t);
                if is_numeric_literal_name(&prop_name) {
                    let index = Number::from_string(&prop_name);
                    return index >= Number(0.0) && index < Number(limit as f64);
                }
            }
            false
        })
    }

    // Go: checker/checker.go:29950 couldAccessOptionalProperty
    // Return true if an indexed access with the given object and index types could access an optional property.
    pub fn could_access_optional_property(
        &mut self,
        object_type: TypeId,
        index_type: TypeId,
    ) -> bool {
        let index_constraint = self.get_base_constraint_of_type(index_type);
        if index_constraint.is_nil() {
            return false;
        }
        let props = self.get_properties_of_type(object_type);
        for p in props {
            if self.sym(p).flags.intersects(SymbolFlags::OPTIONAL) {
                let literal = self.get_literal_type_from_property(
                    p,
                    TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                    false,
                );
                if self.is_type_assignable_to(literal, index_constraint) {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/checker.go:29957 getTypeOfPropertyOrIndexSignatureOfType
    pub fn get_type_of_property_or_index_signature_of_type(
        &mut self,
        t: TypeId,
        name: &Name,
    ) -> TypeId {
        let prop_type = self.get_type_of_property_of_type(t, name);
        if prop_type.is_some() {
            return prop_type;
        }
        let index_info = self.get_applicable_index_info_for_name(t, self.ast.names.text(name));
        if index_info.is_some() {
            let value_type = self.index_info(index_info).value_type;
            return self.add_optionality_ex(
                value_type, true, /*isProperty*/
                true, /*isOptional*/
            );
        }
        TypeId::NIL
    }
}
