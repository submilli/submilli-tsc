//! Mapped types: their parts, keys and modifiers.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:23050 getHomomorphicTypeVariable
    pub fn get_homomorphic_type_variable(&mut self, t: TypeId) -> TypeId {
        let constraint_type = self.get_constraint_type_from_mapped_type(t);
        if self.ty(constraint_type).flags.intersects(TypeFlags::INDEX) {
            let index_target = self.ty(constraint_type).as_index_type().target;
            let type_variable = self.get_actual_type_variable(index_target);
            if self
                .ty(type_variable)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
            {
                return type_variable;
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:23061 instantiateMappedType
    pub fn instantiate_mapped_type(
        &mut self,
        t: TypeId,
        m: MapperId,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        // For a homomorphic mapped type { [P in keyof T]: X }, where T is some type variable, the mapping
        // operation depends on T as follows:
        // * If T is a primitive type no mapping is performed and the result is simply T.
        // * If T is a union type we distribute the mapped type over the union.
        // * If T is an array we map to an array where the element type has been transformed.
        // * If T is a tuple we map to a tuple where the element types have been transformed.
        // * If T is an intersection of array or tuple types we map to an intersection of transformed array or tuple types.
        // * Otherwise we map to an object type where the type of each property has been transformed.
        // For example, when T is instantiated to a union type A | B, we produce { [P in keyof A]: X } |
        // { [P in keyof B]: X }, and when when T is instantiated to a union type A | undefined, we produce
        // { [P in keyof A]: X } | undefined.
        let type_variable = self.get_homomorphic_type_variable(t);
        if type_variable.is_some() {
            let mapped_type_variable = self.instantiate_type(type_variable, m);
            if type_variable != mapped_type_variable {
                let reduced = self.get_reduced_type(mapped_type_variable);
                return self.map_type_with_alias(
                    reduced,
                    &mut |c: &mut Checker, s: TypeId| -> TypeId {
                        c.instantiate_mapped_type_constituent(s, t, type_variable, m)
                    },
                    alias,
                );
            }
        }
        // If the constraint type of the instantiation is the wildcard type, return the wildcard type.
        let constraint_type = self.get_constraint_type_from_mapped_type(t);
        if self.instantiate_type(constraint_type, m) == self.wildcard_type {
            return self.wildcard_type;
        }
        self.instantiate_anonymous_type(t, m, alias)
    }

    // PORT: Go `instantiateConstituent`, the recursive closure inside
    // `instantiateMappedType`. It captures `t` (with `d := t.AsMappedType()`),
    // `typeVariable` and `m`.
    fn instantiate_mapped_type_constituent(
        &mut self,
        s: TypeId,
        t: TypeId,
        type_variable: TypeId,
        m: MapperId,
    ) -> TypeId {
        let s_flags = self.ty(s).flags;
        if !s_flags.intersects(
            TypeFlags::ANY_OR_UNKNOWN
                | TypeFlags::INSTANTIABLE_NON_PRIMITIVE
                | TypeFlags::OBJECT
                | TypeFlags::INTERSECTION,
        ) || s == self.wildcard_type
            || self.is_error_type(s)
        {
            return s;
        }
        if self.ty(t).as_mapped_type().declaration_name_type().is_nil() {
            if self.is_array_type(s)
                || s_flags.intersects(TypeFlags::ANY)
                    && self.find_resolution_cycle_start_index(
                        TypeSystemEntity::Type(type_variable),
                        TypeSystemPropertyName::RESOLVED_BASE_CONSTRAINT,
                    ) < 0
                    && self.has_array_or_type_type_constraint(type_variable)
            {
                let prepended = self.prepend_type_mapping(type_variable, s, m);
                return self.instantiate_mapped_array_type(s, t, prepended);
            }
            if self.is_tuple_type(s) {
                return self.instantiate_mapped_tuple_type(s, t, type_variable, m);
            }
            if self.is_array_or_tuple_or_intersection(s) {
                let mapped = self.map_constituents(s, &mut |c, constituent| {
                    c.instantiate_mapped_type_constituent(constituent, t, type_variable, m)
                });
                return self.get_intersection_type(&mapped);
            }
        }
        let prepended = self.prepend_type_mapping(type_variable, s, m);
        self.instantiate_anonymous_type(t, prepended, None)
    }

    // Go: checker/checker.go:23106 hasArrayOrTypeTypeConstraint
    pub fn has_array_or_type_type_constraint(&mut self, type_variable: TypeId) -> bool {
        let constraint = self.get_constraint_of_type_parameter(type_variable);
        constraint.is_some()
            && self.every_type(constraint, &mut |c: &mut Checker, t: TypeId| {
                c.is_array_or_tuple_type(t)
            })
    }

    // Go: checker/checker.go:23111 instantiateMappedArrayType
    pub fn instantiate_mapped_array_type(
        &mut self,
        array_type: TypeId,
        mapped_type: TypeId,
        m: MapperId,
    ) -> TypeId {
        let number_type = self.number_type;
        let element_type = self.instantiate_mapped_type_template(
            mapped_type,
            number_type,
            true, /*isOptional*/
            m,
        );
        if self.is_error_type(element_type) {
            return self.error_type;
        }
        let is_readonly = self.is_readonly_array_type(array_type);
        let modifiers = self.get_mapped_type_modifiers(mapped_type);
        self.create_array_type_ex(
            element_type,
            get_modified_readonly_state(is_readonly, modifiers),
        )
    }

    // Go: checker/checker.go:23119 instantiateMappedTupleType
    pub fn instantiate_mapped_tuple_type(
        &mut self,
        tuple_type: TypeId,
        mapped_type: TypeId,
        type_variable: TypeId,
        m: MapperId,
    ) -> TypeId {
        // We apply the mapped type's template type to each of the fixed part elements. For variadic elements, we
        // apply the mapped type itself to the variadic element type. For other elements in the variable part of the
        // tuple, we surround the element type with an array type and apply the mapped type to that. This ensures
        // that we get sequential property key types for the fixed part of the tuple, and property key type number
        // for the remaining elements. For example
        //
        //   type Keys<T> = { [K in keyof T]: K };
        //   type Foo<T extends any[]> = Keys<[string, string, ...T, string]>; // ["0", "1", ...Keys<T>, number]
        //
        let element_infos = self.target_tuple_type(tuple_type).element_infos.clone();
        let fixed_length = self.target_tuple_type(tuple_type).fixed_length;
        let mut fixed_mapper = m;
        if fixed_length != 0 {
            fixed_mapper = self.prepend_type_mapping(type_variable, tuple_type, m);
        }
        let modifiers = self.get_mapped_type_modifiers(mapped_type);
        let element_types = self.get_element_types(tuple_type);
        let mut new_element_types: Vec<TypeId> = vec![TypeId::NIL; element_types.len()];
        let mut new_element_infos = element_infos.clone();
        for (i, &e) in element_types.iter().enumerate() {
            let flags = element_infos[i].flags;
            let mapped: TypeId;
            if (i as i32) < fixed_length {
                let key = self.get_string_literal_type(&i.to_string());
                mapped = self.instantiate_mapped_type_template(
                    mapped_type,
                    key,
                    flags.intersects(ElementFlags::OPTIONAL),
                    fixed_mapper,
                );
            } else if flags.intersects(ElementFlags::VARIADIC) {
                let prepended = self.prepend_type_mapping(type_variable, e, m);
                mapped = self.instantiate_type(mapped_type, prepended);
            } else {
                let array_type = self.create_array_type(e);
                let prepended = self.prepend_type_mapping(type_variable, array_type, m);
                let instantiated = self.instantiate_type(mapped_type, prepended);
                let element = self.get_element_type_of_array_type(instantiated);
                mapped = if element.is_nil() {
                    self.unknown_type
                } else {
                    element
                };
            }
            if modifiers.intersects(MappedTypeModifiers::INCLUDE_OPTIONAL) {
                if flags.intersects(ElementFlags::REQUIRED) {
                    new_element_infos[i].flags = ElementFlags::OPTIONAL;
                }
            } else if modifiers.intersects(MappedTypeModifiers::EXCLUDE_OPTIONAL) {
                if flags.intersects(ElementFlags::OPTIONAL) {
                    new_element_infos[i].flags = ElementFlags::REQUIRED;
                }
            }
            new_element_types[i] = mapped;
        }
        let tuple_readonly = self.target_tuple_type(tuple_type).readonly;
        let mapped_modifiers = self.get_mapped_type_modifiers(mapped_type);
        let new_readonly = get_modified_readonly_state(tuple_readonly, mapped_modifiers);
        if new_element_types.contains(&self.error_type) {
            return self.error_type;
        }
        self.create_tuple_type_ex(&new_element_types, &new_element_infos, new_readonly)
    }

    // Go: checker/checker.go:23172 instantiateMappedTypeTemplate
    pub fn instantiate_mapped_type_template(
        &mut self,
        t: TypeId,
        key: TypeId,
        is_optional: bool,
        m: MapperId,
    ) -> TypeId {
        let type_parameter = self.get_type_parameter_from_mapped_type(t);
        let template_mapper = self.append_type_mapping(m, type_parameter, key);
        let mapped_target = self.ty(t).as_mapped_type().object.target;
        let template_source = if mapped_target.is_some() {
            mapped_target
        } else {
            t
        };
        let template_type = self.get_template_type_from_mapped_type(template_source);
        let prop_type = self.instantiate_type(template_type, template_mapper);
        let modifiers = self.get_mapped_type_modifiers(t);
        if self.strict_null_checks
            && modifiers.intersects(MappedTypeModifiers::INCLUDE_OPTIONAL)
            && !self.maybe_type_of_kind(prop_type, TypeFlags::UNDEFINED | TypeFlags::VOID)
        {
            self.get_optional_type(prop_type, true /*isProperty*/)
        } else if self.strict_null_checks
            && modifiers.intersects(MappedTypeModifiers::EXCLUDE_OPTIONAL)
            && is_optional
        {
            self.remove_missing_or_undefined_type(prop_type)
        } else {
            prop_type
        }
    }
}

// Go: checker/checker.go:23186 getModifiedReadonlyState
pub fn get_modified_readonly_state(state: bool, modifiers: MappedTypeModifiers) -> bool {
    if modifiers.intersects(MappedTypeModifiers::INCLUDE_READONLY) {
        return true;
    } else if modifiers.intersects(MappedTypeModifiers::EXCLUDE_READONLY) {
        return false;
    }
    state
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:23196 getTypeParameterFromMappedType
    pub fn get_type_parameter_from_mapped_type(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).as_mapped_type().type_parameter.is_nil() {
            let declaration = self.ty(t).as_mapped_type().declaration();
            let symbol = self.get_symbol_of_declaration(declaration.type_parameter(self.ast));
            let type_parameter = self.get_declared_type_of_type_parameter(symbol);
            self.ty_mut(t).as_mapped_type_mut().type_parameter = type_parameter;
        }
        self.ty(t).as_mapped_type().type_parameter
    }

    // Go: checker/checker.go:23204 getConstraintTypeFromMappedType
    // PERF: the cached path reads the mapped data once.
    pub fn get_constraint_type_from_mapped_type(&mut self, t: TypeId) -> TypeId {
        let constraint_type = self.ty(t).as_mapped_type().constraint_type;
        if constraint_type.is_some() {
            return constraint_type;
        }
        let type_parameter = self.get_type_parameter_from_mapped_type(t);
        let constraint = self.get_constraint_of_type_parameter(type_parameter);
        let constraint_type = if constraint.is_some() {
            constraint
        } else {
            self.error_type
        };
        // constvar1: the constraint can write the field first.
        let old = self.ty(t).as_mapped_type().constraint_type;
        self.const_type_variable_memo
            .overwrite(old.is_some() && old != constraint_type);
        self.ty_mut(t).as_mapped_type_mut().constraint_type = constraint_type;
        constraint_type
    }

    // Go: checker/checker.go:23212 getNameTypeFromMappedType
    // PERF: reads `declaration_name_type` (Go `m.declaration.NameType`), and
    // the mapped data once on the cached path.
    pub fn get_name_type_from_mapped_type(&mut self, t: TypeId) -> TypeId {
        let (name_type_node, name_type, mapper) = {
            let m = self.ty(t).as_mapped_type();
            (m.declaration_name_type(), m.name_type, m.object.mapper)
        };
        if name_type_node.is_nil() {
            return TypeId::NIL;
        }
        if name_type.is_some() {
            return name_type;
        }
        let type_from_node = self.get_type_from_type_node(name_type_node);
        let name_type = self.instantiate_type(type_from_node, mapper);
        self.ty_mut(t).as_mapped_type_mut().name_type = name_type;
        name_type
    }

    // Go: checker/checker.go:23223 getTemplateTypeFromMappedType
    pub fn get_template_type_from_mapped_type(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).as_mapped_type().template_type.is_nil() {
            let declaration = self.ty(t).as_mapped_type().declaration();
            let template_type = if declaration.type_(self.ast).is_some() {
                let type_from_node = self.get_type_from_type_node(declaration.type_(self.ast));
                let is_optional = self
                    .get_mapped_type_modifiers(t)
                    .intersects(MappedTypeModifiers::INCLUDE_OPTIONAL);
                let with_optionality =
                    self.add_optionality_ex(type_from_node /*isProperty*/, true, is_optional);
                let mapper = self.ty(t).as_mapped_type().object.mapper;
                self.instantiate_type(with_optionality, mapper)
            } else {
                self.error_type
            };
            self.ty_mut(t).as_mapped_type_mut().template_type = template_type;
        }
        self.ty(t).as_mapped_type().template_type
    }

    // Go: checker/checker.go:23235 isMappedTypeWithKeyofConstraintDeclaration
    pub fn is_mapped_type_with_keyof_constraint_declaration(&self, t: TypeId) -> bool {
        let constraint_declaration = self.get_constraint_declaration_for_mapped_type(t);
        is_type_operator_node(self.ast, constraint_declaration)
            && constraint_declaration.operator(self.ast) == SyntaxKind::KeyOfKeyword
    }

    // Go: checker/checker.go:23240 getConstraintDeclarationForMappedType
    pub fn get_constraint_declaration_for_mapped_type(&self, t: TypeId) -> Node {
        self.ty(t)
            .as_mapped_type()
            .declaration()
            .type_parameter(self.ast)
            .constraint(self.ast)
    }

    // Go: checker/checker.go:23244 getApparentMappedTypeKeys
    pub fn get_apparent_mapped_type_keys(
        &mut self,
        name_type: TypeId,
        target_type: TypeId,
    ) -> TypeId {
        let modifiers_type_of_target = self.get_modifiers_type_from_mapped_type(target_type);
        let modifiers_type = self.get_apparent_type(modifiers_type_of_target);
        let mut mapped_keys: Vec<TypeId> = Vec::new();
        self.for_each_mapped_type_property_key_type_and_index_signature_key_type(
            modifiers_type,
            TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
            false,
            &mut |c: &mut Checker, t: TypeId| {
                let target_mapper = c.ty(target_type).mapper();
                let type_parameter = c.get_type_parameter_from_mapped_type(target_type);
                let mapper = c.append_type_mapping(target_mapper, type_parameter, t);
                mapped_keys.push(c.instantiate_type(name_type, mapper));
            },
        );
        self.get_union_type(&mapped_keys)
    }

    // Go: checker/checker.go:23253 forEachMappedTypePropertyKeyTypeAndIndexSignatureKeyType
    pub fn for_each_mapped_type_property_key_type_and_index_signature_key_type(
        &mut self,
        t: TypeId,
        include: TypeFlags,
        strings_only: bool,
        cb: &mut dyn FnMut(&mut Checker, TypeId),
    ) {
        for prop in self.get_properties_of_type(t) {
            let key_type = self.get_literal_type_from_property(prop, include, false);
            cb(self, key_type);
        }
        if self.ty(t).flags.intersects(TypeFlags::ANY) {
            let string_type = self.string_type;
            cb(self, string_type);
        } else {
            for info in self.get_index_infos_of_type(t) {
                let key_type = self.index_info(info).key_type;
                if !strings_only
                    || self
                        .ty(key_type)
                        .flags
                        .intersects(TypeFlags::STRING | TypeFlags::TEMPLATE_LITERAL)
                {
                    cb(self, key_type);
                }
            }
        }
    }

    // Go: checker/checker.go:28752 getModifiersTypeFromMappedType
    pub fn get_modifiers_type_from_mapped_type(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).as_mapped_type().modifiers_type.is_nil() {
            let modifiers_type: TypeId;
            if self.is_mapped_type_with_keyof_constraint_declaration(t) {
                // If the constraint declaration is a 'keyof T' node, the modifiers type is T. We check
                // AST nodes here because, when T is a non-generic type, the logic below eagerly resolves
                // 'keyof T' to a literal union type and we can't recover T from that type.
                let constraint_declaration = self.get_constraint_declaration_for_mapped_type(t);
                let from_node =
                    self.get_type_from_type_node(constraint_declaration.type_(self.ast));
                let mapper = self.ty(t).as_object_type().mapper;
                modifiers_type = self.instantiate_type(from_node, mapper);
            } else {
                // Otherwise, get the declared constraint type, and if the constraint type is a type parameter,
                // get the constraint of that type parameter. If the resulting type is an indexed type 'keyof T',
                // the modifiers type is T. Otherwise, the modifiers type is unknown.
                let declaration = self.ty(t).as_mapped_type().declaration();
                let declared_type = self.get_type_from_mapped_type_node(declaration);
                let constraint = self.get_constraint_type_from_mapped_type(declared_type);
                let mut extended_constraint = constraint;
                if constraint.is_some()
                    && self
                        .ty(constraint)
                        .flags
                        .intersects(TypeFlags::TYPE_PARAMETER)
                {
                    let constraint = self.get_non_distributed_type_parameter(constraint);
                    extended_constraint = self.get_constraint_of_type_parameter(constraint);
                }
                if extended_constraint.is_some()
                    && self
                        .ty(extended_constraint)
                        .flags
                        .intersects(TypeFlags::INDEX)
                {
                    let index_target = self.ty(extended_constraint).as_index_type().target;
                    let mapper = self.ty(t).as_object_type().mapper;
                    modifiers_type = self.instantiate_type(index_target, mapper);
                } else {
                    modifiers_type = self.unknown_type;
                }
            }
            self.ty_mut(t).as_mapped_type_mut().modifiers_type = modifiers_type;
        }
        self.ty(t).as_mapped_type().modifiers_type
    }

    // Go: checker/checker.go:29636 getMappedTypeModifiers
    // PORT: Go package function; it reads type data, so it is a `Checker` method.
    pub fn get_mapped_type_modifiers(&self, t: TypeId) -> MappedTypeModifiers {
        let declaration = self.ty(t).as_mapped_type().declaration();
        let mut modifiers = MappedTypeModifiers::default();
        let readonly_token = declaration.readonly_token(self.ast);
        if readonly_token.is_some() {
            modifiers = modifiers
                | if readonly_token.kind(self.ast) == SyntaxKind::MinusToken {
                    MappedTypeModifiers::EXCLUDE_READONLY
                } else {
                    MappedTypeModifiers::INCLUDE_READONLY
                };
        }
        let question_token = declaration.question_token(self.ast);
        if question_token.is_some() {
            modifiers = modifiers
                | if question_token.kind(self.ast) == SyntaxKind::MinusToken {
                    MappedTypeModifiers::EXCLUDE_OPTIONAL
                } else {
                    MappedTypeModifiers::INCLUDE_OPTIONAL
                };
        }
        modifiers
    }

    // Go: checker/checker.go:29650 getMappedTypeOptionality
    // Return -1, 0, or 1, where -1 means optionality is stripped (i.e. -?), 0 means optionality is unchanged, and 1 means
    // optionality is added (i.e. +?).
    pub fn get_mapped_type_optionality(&self, t: TypeId) -> i32 {
        let modifiers = self.get_mapped_type_modifiers(t);
        if modifiers.intersects(MappedTypeModifiers::EXCLUDE_OPTIONAL) {
            return -1;
        }
        if modifiers.intersects(MappedTypeModifiers::INCLUDE_OPTIONAL) {
            return 1;
        }
        0
    }

    // Go: checker/checker.go:29664 getCombinedMappedTypeOptionality
    // Return -1, 0, or 1, for stripped, unchanged, or added optionality respectively. When a homomorphic mapped type doesn't
    // modify optionality, recursively consult the optionality of the type being mapped over to see if it strips or adds optionality.
    // For intersections, return -1 or 1 when all constituents strip or add optionality, otherwise return 0.
    pub fn get_combined_mapped_type_optionality(&mut self, t: TypeId) -> i32 {
        if self.ty(t).object_flags.intersects(ObjectFlags::MAPPED) {
            let optionality = self.get_mapped_type_optionality(t);
            if optionality != 0 {
                return optionality;
            }
            let modifiers_type = self.get_modifiers_type_from_mapped_type(t);
            return self.get_combined_mapped_type_optionality(modifiers_type);
        }
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            let types = self.ty(t).types_list();
            let optionality = self.get_combined_mapped_type_optionality(types[0]);
            for &t in &types[1..] {
                if self.get_combined_mapped_type_optionality(t) != optionality {
                    return 0;
                }
            }
            return optionality;
        }
        0
    }

    // Go: checker/checker.go:29684 isPartialMappedType
    pub fn is_partial_mapped_type(&self, t: TypeId) -> bool {
        self.ty(t).object_flags.intersects(ObjectFlags::MAPPED)
            && self
                .get_mapped_type_modifiers(t)
                .intersects(MappedTypeModifiers::INCLUDE_OPTIONAL)
    }

    // Go: checker/checker.go:29934 substituteIndexedMappedType
    // Given an indexed access on a mapped type of the form { [P in K]: E }[X], return an instantiation of E where P is
    // replaced with X. Since this simplification doesn't account for mapped type modifiers, add 'undefined' to the
    // resulting type if the mapped type includes a '?' modifier or if the modifiers type indicates that some properties
    // are optional. If the modifiers type is generic, conservatively estimate optionality by recursively looking for
    // mapped types that include '?' modifiers.
    pub fn substitute_indexed_mapped_type(&mut self, object_type: TypeId, index: TypeId) -> TypeId {
        let type_parameter = self.get_type_parameter_from_mapped_type(object_type);
        let mapper = self.new_simple_type_mapper(type_parameter, index);
        let object_mapper = self.ty(object_type).as_object_type().mapper;
        let template_mapper = self.combine_type_mappers(object_mapper, mapper);
        let mut target = self.ty(object_type).as_object_type().target;
        if target.is_nil() {
            target = object_type;
        }
        let template_type = self.get_template_type_from_mapped_type(target);
        let instantiated_template_type = self.instantiate_type(template_type, template_mapper);
        let mut is_optional = self.get_mapped_type_optionality(object_type) > 0;
        if !is_optional {
            if self.is_generic_type(object_type) {
                let modifiers_type = self.get_modifiers_type_from_mapped_type(object_type);
                is_optional = self.get_combined_mapped_type_optionality(modifiers_type) > 0;
            } else {
                is_optional = self.could_access_optional_property(object_type, index);
            }
        }
        self.add_optionality_ex(
            instantiated_template_type,
            true, /*isProperty*/
            is_optional,
        )
    }
}
