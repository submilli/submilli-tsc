//! Array and tuple types: targets, normalization and element reads.

use crate::jsnum::Number;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:23858 createNormalizedTypeReference
    pub fn create_normalized_type_reference(
        &mut self,
        target: TypeId,
        type_arguments: &[TypeId],
    ) -> TypeId {
        if self.ty(target).object_flags.intersects(ObjectFlags::TUPLE) {
            return self.create_normalized_tuple_type(target, type_arguments);
        }
        self.create_type_reference(target, type_arguments)
    }

    // Go: checker/checker.go:23865 createNormalizedTupleTypeEx
    pub fn create_normalized_tuple_type_ex(
        &mut self,
        target: TypeId,
        element_types: &[TypeId],
        object_flags: ObjectFlags,
    ) -> TypeId {
        let (combined_flags, element_infos, readonly) = {
            let d = self.ty(target).as_tuple_type();
            (d.combined_flags, d.element_infos.clone(), d.readonly)
        };
        if !combined_flags.intersects(ElementFlags::NON_REQUIRED) {
            // No need to normalize when we only have regular required elements
            return self.create_type_reference_ex(target, element_types, object_flags);
        }
        if combined_flags.intersects(ElementFlags::VARIADIC) {
            for (i, &e) in element_types.iter().enumerate() {
                if i < element_infos.len()
                    && element_infos[i].flags.intersects(ElementFlags::VARIADIC)
                    && self
                        .ty(e)
                        .flags
                        .intersects(TypeFlags::NEVER | TypeFlags::UNION)
                {
                    // Transform [A, ...(X | Y | Z)] into [A, ...X] | [A, ...Y] | [A, ...Z]
                    let check_types: Vec<TypeId> = element_types
                        .iter()
                        .enumerate()
                        .map(|(i, &t)| {
                            if i < element_infos.len()
                                && element_infos[i].flags.intersects(ElementFlags::VARIADIC)
                            {
                                t
                            } else {
                                self.unknown_type
                            }
                        })
                        .collect();
                    if self.check_cross_product_union(&check_types) {
                        let element_types_copy = element_types.to_vec();
                        return self.map_type(e, &mut |c: &mut Checker, t: TypeId| {
                            // Go: core.ReplaceElement(elementTypes, i, t)
                            let mut replaced = element_types_copy.clone();
                            replaced[i] = t;
                            c.create_normalized_tuple_type_ex(target, &replaced, object_flags)
                        });
                    }
                }
            }
        }
        // We have optional, rest, or variadic elements that may need normalizing. Normalization ensures that all variadic
        // elements are generic and that the tuple type has one of the following layouts, disregarding variadic elements:
        // (1) Zero or more required elements, followed by zero or more optional elements, followed by zero or one rest element.
        // (2) Zero or more required elements, followed by a rest element, followed by zero or more required elements.
        // In either layout, zero or more generic variadic elements may be present at any location.
        // Note that the element types may contain an extra 'this' type argument that we want to ignore during normalization
        // and then just append to the normalized element types.
        let mut n = TupleNormalizer::default();
        if !n.normalize(
            self.ast,
            self,
            &element_types[..element_infos.len()],
            &element_infos,
        ) {
            return self.error_type;
        }
        if element_types.len() > element_infos.len() {
            n.types.push(element_types[element_infos.len()]);
        }
        let tuple_target = self.get_tuple_target_type(&n.infos, readonly);
        if tuple_target == self.empty_generic_type {
            return self.empty_object_type;
        } else if n.types.len() != 0 {
            return self.create_type_reference_ex(tuple_target, &n.types, object_flags);
        }
        tuple_target
    }

    // Go: checker/checker.go:23913 createNormalizedTupleType
    pub fn create_normalized_tuple_type(
        &mut self,
        target: TypeId,
        element_types: &[TypeId],
    ) -> TypeId {
        self.create_normalized_tuple_type_ex(target, element_types, ObjectFlags::NONE)
    }
}

// PORT: Go `TupleNormalizer` stores the checker in field `c`. Here the
// checker is passed to `normalize` and `add` instead, because the normalizer
// lives on the stack while the checker is mutably borrowed.
// Go: checker/checker.go:23917 TupleNormalizer
#[derive(Clone, Debug, Default)]
pub struct TupleNormalizer {
    pub types: Vec<TypeId>,
    pub infos: Vec<TupleElementInfo>,
    pub last_required_index: i32,
    pub first_rest_index: i32,
    pub last_optional_or_rest_index: i32,
}

impl TupleNormalizer {
    // Go: checker/checker.go:23926 TupleNormalizer.normalize
    pub fn normalize(
        &mut self,
        ast: &Ast,
        c: &mut Checker,
        element_types: &[TypeId],
        element_infos: &[TupleElementInfo],
    ) -> bool {
        self.last_required_index = -1;
        self.first_rest_index = -1;
        self.last_optional_or_rest_index = -1;
        for (i, &t) in element_types.iter().enumerate() {
            let info = element_infos[i];
            if info.flags.intersects(ElementFlags::VARIADIC) {
                if c.ty(t).flags.intersects(TypeFlags::ANY) {
                    self.add(
                        c,
                        t,
                        TupleElementInfo {
                            flags: ElementFlags::REST,
                            labeled_declaration: info.labeled_declaration,
                        },
                    );
                } else if c
                    .ty(t)
                    .flags
                    .intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
                    || c.is_generic_mapped_type(t)
                {
                    // Generic variadic elements stay as they are.
                    self.add(c, t, info);
                } else if c.is_tuple_type(t) {
                    let spread_types = c.get_element_types(t);
                    if spread_types.len() + self.types.len() >= 10_000 {
                        // PORT: Go reads the nil node of a question that is asked while
                        // nothing is checked (a rule's, after the check: I-2607); here
                        // the type is an error's, with no place for an error.
                        if c.current_node.is_nil() {
                            return false;
                        }
                        let message = if is_part_of_type_node(ast, c.current_node) {
                            diag::Type_produces_a_tuple_type_that_is_too_large_to_represent
                        } else {
                            diag::Expression_produces_a_tuple_type_that_is_too_large_to_represent
                        };
                        let current_node = c.current_node;
                        c.error(current_node, message, vec![]);
                        return false;
                    }
                    // Spread variadic elements with tuple types into the resulting tuple.
                    let spread_infos = c.target_tuple_type(t).element_infos.clone();
                    for (j, &s) in spread_types.iter().enumerate() {
                        self.add(c, s, spread_infos[j]);
                    }
                } else {
                    // Treat everything else as an array type and create a rest element.
                    let mut s = TypeId::NIL;
                    if c.is_array_like_type(t) {
                        let number_type = c.number_type;
                        s = c.get_index_type_of_type(t, number_type);
                    }
                    if s.is_nil() {
                        s = c.error_type;
                    }
                    self.add(
                        c,
                        s,
                        TupleElementInfo {
                            flags: ElementFlags::REST,
                            labeled_declaration: info.labeled_declaration,
                        },
                    );
                }
            } else {
                // Copy other element kinds with no change.
                self.add(c, t, info);
            }
        }
        // Turn optional elements preceding the last required element into required elements
        for i in 0..self.last_required_index.max(0) as usize {
            if self.infos[i].flags.intersects(ElementFlags::OPTIONAL) {
                self.infos[i].flags = ElementFlags::REQUIRED;
            }
        }
        if self.first_rest_index >= 0 && self.first_rest_index < self.last_optional_or_rest_index {
            // Turn elements between first rest and last optional/rest into a single rest element
            let mut types = Vec::new();
            let first = self.first_rest_index as usize;
            let last = self.last_optional_or_rest_index as usize;
            for i in first..=last {
                let mut t = self.types[i];
                if self.infos[i].flags.intersects(ElementFlags::VARIADIC) {
                    let number_type = c.number_type;
                    t = c.get_indexed_access_type(t, number_type);
                }
                types.push(t);
            }
            self.types[first] = c.get_union_type(&types);
            self.types.drain(first + 1..last + 1);
            self.infos.drain(first + 1..last + 1);
        }
        true
    }

    // Go: checker/checker.go:23992 TupleNormalizer.add
    pub fn add(&mut self, c: &mut Checker, t: TypeId, info: TupleElementInfo) {
        if info.flags.intersects(ElementFlags::REQUIRED) {
            self.last_required_index = self.types.len() as i32;
        }
        if info.flags.intersects(ElementFlags::REST) && self.first_rest_index < 0 {
            self.first_rest_index = self.types.len() as i32;
        }
        if info
            .flags
            .intersects(ElementFlags::OPTIONAL | ElementFlags::REST)
        {
            self.last_optional_or_rest_index = self.types.len() as i32;
        }
        let t = c.add_optionality_ex(
            t,
            true, /*isProperty*/
            info.flags.intersects(ElementFlags::OPTIONAL),
        );
        self.types.push(t);
        self.infos.push(info);
    }
}

// Return count of starting consecutive tuple elements of the given kind(s)
// Go: checker/checker.go:24007 getStartElementCount
pub fn get_start_element_count(t: &TupleType, flags: ElementFlags) -> i32 {
    for (i, info) in t.element_infos.iter().enumerate() {
        if !info.flags.intersects(flags) {
            return i as i32;
        }
    }
    t.element_infos.len() as i32
}

// Return count of ending consecutive tuple elements of the given kind(s)
// Go: checker/checker.go:24017 getEndElementCount
pub fn get_end_element_count(t: &TupleType, flags: ElementFlags) -> i32 {
    let mut i = t.element_infos.len();
    while i > 0 {
        if !t.element_infos[i - 1].flags.intersects(flags) {
            return (t.element_infos.len() - i) as i32;
        }
        i -= 1;
    }
    t.element_infos.len() as i32
}

// Go: checker/checker.go:24026 getTotalFixedElementCount
pub fn get_total_fixed_element_count(t: &TupleType) -> i32 {
    t.fixed_length + get_end_element_count(t, ElementFlags::FIXED)
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:24030 getElementTypes
    pub fn get_element_types(&mut self, t: TypeId) -> SharedList<TypeId> {
        let type_arguments = self.get_type_arguments(t);
        let arity = self.get_type_reference_arity(t) as usize;
        if type_arguments.len() == arity {
            return type_arguments;
        }
        type_arguments.slice(0..arity)
    }

    // Go: checker/checker.go:24039 getTypeReferenceArity
    pub fn get_type_reference_arity(&self, t: TypeId) -> i32 {
        self.target_interface_type(t).type_parameters().len() as i32
    }

    // Go: checker/checker.go:24043 isArrayType
    pub fn is_array_type(&self, t: TypeId) -> bool {
        let ty = self.ty(t);
        ty.object_flags.intersects(ObjectFlags::REFERENCE)
            && (ty.target() == self.global_array_type
                || ty.target() == self.global_readonly_array_type)
    }

    // Go: checker/checker.go:24047 isReadonlyArrayType
    pub fn is_readonly_array_type(&self, t: TypeId) -> bool {
        let ty = self.ty(t);
        ty.object_flags.intersects(ObjectFlags::REFERENCE)
            && ty.target() == self.global_readonly_array_type
    }

    // PORT: Go package function `isTupleType` reads type data, so it is a
    // `Checker` method (see the PORT note in `checker/types/model.rs`).
    // Go: checker/checker.go:24051 isTupleType
    // PERF: most types with REFERENCE are `TypeReference` data (instances
    // such as `T[]` and `[A, B]`), so the target is read from that variant
    // directly. `Type::target` (a jump table over the object kinds) takes
    // the rest: generic interface and tuple targets. The value is the same:
    // TypeReference data always has `TypeFlags::OBJECT`.
    #[inline]
    pub fn is_tuple_type(&self, t: TypeId) -> bool {
        let ty = self.ty(t);
        if !ty.object_flags.intersects(ObjectFlags::REFERENCE) {
            return false;
        }
        let target = match &ty.data {
            TypeData::TypeReference(r) => r.object.target,
            _ => ty.target(),
        };
        self.ty(target).object_flags.intersects(ObjectFlags::TUPLE)
    }

    // Go: checker/checker.go:24055 isMutableTupleType
    pub fn is_mutable_tuple_type(&self, t: TypeId) -> bool {
        self.is_tuple_type(t) && !self.target_tuple_type(t).readonly
    }

    // Go: checker/checker.go:24063 isSingleElementGenericTupleType
    pub fn is_single_element_generic_tuple_type(&self, t: TypeId) -> bool {
        self.is_generic_tuple_type(t) && self.target_tuple_type(t).element_infos.len() == 1
    }

    // Go: checker/checker.go:24067 isArrayOrTupleType
    pub fn is_array_or_tuple_type(&self, t: TypeId) -> bool {
        self.is_array_type(t) || self.is_tuple_type(t)
    }

    // Go: checker/checker.go:24071 isMutableArrayOrTuple
    pub fn is_mutable_array_or_tuple(&self, t: TypeId) -> bool {
        self.is_array_type(t) && !self.is_readonly_array_type(t)
            || self.is_tuple_type(t) && !self.target_tuple_type(t).readonly
    }

    // Go: checker/checker.go:24075 getElementTypeOfArrayType
    pub fn get_element_type_of_array_type(&mut self, t: TypeId) -> TypeId {
        if self.is_array_type(t) {
            return self.type_arguments_of(t)[0];
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:24082 isArrayLikeType
    pub fn is_array_like_type(&mut self, t: TypeId) -> bool {
        // A type is array-like if it is a reference to the global Array or global ReadonlyArray type,
        // or if it is not the undefined or null type and if it is assignable to ReadonlyArray<any>
        if self.is_array_type(t) {
            return true;
        }
        if self.ty(t).flags.intersects(TypeFlags::NULLABLE) {
            return false;
        }
        let any_readonly_array_type = self.any_readonly_array_type;
        self.is_type_assignable_to(t, any_readonly_array_type)
    }

    // Go: checker/checker.go:24088 isMutableArrayLikeType
    pub fn is_mutable_array_like_type(&mut self, t: TypeId) -> bool {
        // A type is mutable-array-like if it is a reference to the global Array type, or if it is not the
        // any, undefined, null or never type and if it is assignable to Array<any>
        if self.is_mutable_array_or_tuple(t) {
            return true;
        }
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::ANY | TypeFlags::NULLABLE | TypeFlags::NEVER)
        {
            return false;
        }
        let any_array_type = self.any_array_type;
        self.is_type_assignable_to(t, any_array_type)
    }

    // Go: checker/checker.go:24094 isEmptyArrayLiteralType
    pub fn is_empty_array_literal_type(&mut self, t: TypeId) -> bool {
        let element_type = self.get_element_type_of_array_type(t);
        element_type.is_some() && self.is_empty_literal_type(element_type)
    }

    // Go: checker/checker.go:24099 isEmptyLiteralType
    pub fn is_empty_literal_type(&self, t: TypeId) -> bool {
        if self.strict_null_checks {
            return t == self.implicit_never_type;
        }
        t == self.undefined_widening_type
    }

    // Go: checker/checker.go:24106 isTupleLikeType
    pub fn is_tuple_like_type(&mut self, t: TypeId) -> bool {
        if self.is_tuple_type(t) || self.get_property_of_type(t, &Name::ZERO).is_some() {
            return true;
        }
        if self.is_array_like_type(t) {
            let length_type = self.get_type_of_property_of_type(t, &Name::LENGTH);
            if length_type.is_some() {
                return self.every_type(length_type, &mut |c: &mut Checker, t: TypeId| {
                    c.ty(t).flags.intersects(TypeFlags::NUMBER_LITERAL)
                });
            }
        }
        false
    }

    // Go: checker/checker.go:24122 isArrayOrTupleOrIntersection
    pub fn is_array_or_tuple_or_intersection(&self, t: TypeId) -> bool {
        let ty = self.ty(t);
        ty.flags.intersects(TypeFlags::INTERSECTION)
            && ty.types().iter().all(|&t| self.is_array_or_tuple_type(t))
    }

    // Go: checker/checker.go:24126 getTupleElementType
    pub fn get_tuple_element_type(&mut self, t: TypeId, index: i32) -> TypeId {
        let prop_type =
            self.get_type_of_property_of_type(t, &self.ast.names.intern(&index.to_string()));
        if prop_type.is_some() {
            return prop_type;
        }
        if self.every_type(t, &mut |c: &mut Checker, t: TypeId| c.is_tuple_type(t)) {
            let undefined_like_type =
                if self.compiler_options.no_unchecked_indexed_access == Tristate::True {
                    self.undefined_type
                } else {
                    TypeId::NIL
                };
            return self.get_tuple_element_type_out_of_start_count(
                t,
                Number::new(index as f64),
                undefined_like_type,
            );
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:25269 createIterableType
    pub fn create_iterable_type(&mut self, iterated_type: TypeId) -> TypeId {
        let iterable = (self.get_global_iterable_type_checked.clone())(self);
        let void_type = self.void_type;
        let undefined_type = self.undefined_type;
        self.create_type_from_generic_global_type(
            iterable,
            &[iterated_type, void_type, undefined_type],
        )
    }

    // Go: checker/checker.go:25273 createArrayType
    pub fn create_array_type(&mut self, element_type: TypeId) -> TypeId {
        self.create_array_type_ex(element_type, false /*readonly*/)
    }

    // Go: checker/checker.go:25277 createArrayTypeEx
    pub fn create_array_type_ex(&mut self, element_type: TypeId, readonly: bool) -> TypeId {
        let target = if readonly {
            self.global_readonly_array_type
        } else {
            self.global_array_type
        };
        self.create_type_from_generic_global_type(target, &[element_type])
    }

    // Go: checker/checker.go:25281 getTupleElementFlags
    pub fn get_tuple_element_flags(&self, node: Node) -> ElementFlags {
        match node.kind(self.ast) {
            SyntaxKind::OptionalType => {
                return ElementFlags::OPTIONAL;
            }
            SyntaxKind::RestType => {
                return if self
                    .get_array_element_type_node(node.type_(self.ast))
                    .is_some()
                {
                    ElementFlags::REST
                } else {
                    ElementFlags::VARIADIC
                };
            }
            SyntaxKind::NamedTupleMember => {
                if node.question_token(self.ast).is_some() {
                    return ElementFlags::OPTIONAL;
                } else if node.dot_dot_dot_token(self.ast).is_some() {
                    return if self
                        .get_array_element_type_node(node.type_(self.ast))
                        .is_some()
                    {
                        ElementFlags::REST
                    } else {
                        ElementFlags::VARIADIC
                    };
                }
                return ElementFlags::REQUIRED;
            }
            _ => {}
        }
        ElementFlags::REQUIRED
    }

    // Go: checker/checker.go:25300 getTupleElementInfo
    pub fn get_tuple_element_info(&self, node: Node) -> TupleElementInfo {
        TupleElementInfo {
            flags: self.get_tuple_element_flags(node),
            labeled_declaration: if is_named_tuple_member(self.ast, node)
                || is_parameter_declaration(self.ast, node)
            {
                node
            } else {
                Node::NIL
            },
        }
    }

    // Go: checker/checker.go:25307 createTupleType
    pub fn create_tuple_type(&mut self, element_types: &[TypeId]) -> TypeId {
        let element_infos: Vec<TupleElementInfo> = element_types
            .iter()
            .map(|_| TupleElementInfo {
                flags: ElementFlags::REQUIRED,
                labeled_declaration: Node::NIL,
            })
            .collect();
        self.create_tuple_type_ex(element_types, &element_infos, false /*readonly*/)
    }

    // Go: checker/checker.go:25312 createTupleTypeEx
    pub fn create_tuple_type_ex(
        &mut self,
        element_types: &[TypeId],
        element_infos: &[TupleElementInfo],
        readonly: bool,
    ) -> TypeId {
        let tuple_target = self.get_tuple_target_type(element_infos, readonly);
        if tuple_target == self.empty_generic_type {
            return self.empty_object_type;
        } else if !element_types.is_empty() {
            return self.create_normalized_type_reference(tuple_target, element_types);
        }
        tuple_target
    }

    // Go: checker/checker.go:25323 getTupleTargetType
    pub fn get_tuple_target_type(
        &mut self,
        element_infos: &[TupleElementInfo],
        readonly: bool,
    ) -> TypeId {
        if element_infos.len() == 1 && element_infos[0].flags.intersects(ElementFlags::REST) {
            // [...X[]] is equivalent to just X[]
            if readonly {
                return self.global_readonly_array_type;
            }
            return self.global_array_type;
        }
        let key = get_tuple_key(self.ast, element_infos, readonly);
        let mut t = self.tuple_types.get(&key).copied().unwrap_or_default();
        if t.is_nil() {
            t = self.create_tuple_target_type(element_infos, readonly);
            self.tuple_types.insert(key, t);
        }
        t
    }

    // We represent tuple types as type references to synthesized generic interface types created by
    // this function. The types are of the form:
    //
    //	interface Tuple<T0, T1, T2, ...> extends Array<T0 | T1 | T2 | ...> { 0: T0, 1: T1, 2: T2, ... }
    //
    // Note that the generic type created by this function has no symbol associated with it. The same
    // is true for each of the synthesized type parameters.
    // Go: checker/checker.go:25347 createTupleTargetType
    pub fn create_tuple_target_type(
        &mut self,
        element_infos: &[TupleElementInfo],
        readonly: bool,
    ) -> TypeId {
        let arity = element_infos.len();
        let min_length = element_infos
            .iter()
            .filter(|e| {
                e.flags
                    .intersects(ElementFlags::REQUIRED | ElementFlags::VARIADIC)
            })
            .count() as i32;
        let mut type_parameters: Vec<TypeId> = Vec::new();
        let members = self.symbols.new_table();
        let mut combined_flags = ElementFlags::NONE;
        if arity != 0 {
            type_parameters = Vec::with_capacity(arity);
            for i in 0..arity {
                let type_parameter = self.new_type_parameter(SymbolId::NIL);
                type_parameters.push(type_parameter);
                let flags = element_infos[i].flags;
                combined_flags |= flags;
                if !combined_flags.intersects(ElementFlags::VARIABLE) {
                    let symbol_flags = SymbolFlags::PROPERTY
                        | if flags.intersects(ElementFlags::OPTIONAL) {
                            SymbolFlags::OPTIONAL
                        } else {
                            SymbolFlags::NONE
                        };
                    let check_flags = if readonly {
                        CheckFlags::READONLY
                    } else {
                        CheckFlags::NONE
                    };
                    let property = self.new_symbol_ex(
                        symbol_flags,
                        self.ast.names.intern(&i.to_string()),
                        check_flags,
                    );
                    self.value_symbol_links
                        .get_by_id(&self.symbols, property)
                        .resolved_type = type_parameter;
                    // c.valueSymbolLinks.get(property).tupleLabelDeclaration = elementInfos[i].labeledDeclaration
                    let name = self.sym(property).name.clone();
                    self.symbols.set(members, &name, property);
                }
            }
        }
        let fixed_length = self.symbols.len(members) as i32;
        let length_symbol = self.new_symbol_ex(
            SymbolFlags::PROPERTY,
            Name::LENGTH,
            if readonly {
                CheckFlags::READONLY
            } else {
                CheckFlags::NONE
            },
        );
        if combined_flags.intersects(ElementFlags::VARIABLE) {
            let number_type = self.number_type;
            self.value_symbol_links
                .get_by_id(&self.symbols, length_symbol)
                .resolved_type = number_type;
        } else {
            let mut literal_types: Vec<TypeId> = Vec::new();
            for i in min_length..=(arity as i32) {
                literal_types.push(self.get_number_literal_type(Number(i as f64)));
            }
            let union = self.get_union_type(&literal_types);
            self.value_symbol_links
                .get_by_id(&self.symbols, length_symbol)
                .resolved_type = union;
        }
        let length_name = self.sym(length_symbol).name.clone();
        self.symbols.set(members, &length_name, length_symbol);
        let t = self.new_object_type(ObjectFlags::TUPLE | ObjectFlags::REFERENCE, SymbolId::NIL);
        let this_type = self.new_type_parameter(SymbolId::NIL);
        {
            let tp = self.ty_mut(this_type).as_type_parameter_mut();
            tp.is_this_type = true;
            tp.constraint = t;
        }
        let mut all_type_parameters = type_parameters;
        all_type_parameters.push(this_type);
        // TypeParameters() is allTypeParameters without the trailing this type.
        let tps: Vec<TypeId> = all_type_parameters[..all_type_parameters.len() - 1].to_vec();
        let key = get_type_list_key(&tps);
        let d = self.ty_mut(t).as_tuple_type_mut();
        d.interface.this_type = this_type;
        d.interface.all_type_parameters = all_type_parameters;
        let mut instantiations = InstantiationMap::default();
        instantiations.insert(key, t);
        d.interface.instantiations = Some(instantiations);
        d.interface.reference.object.target = t;
        d.interface.reference.resolved_type_arguments = tps.into();
        d.interface.declared_members_resolved = true;
        d.interface.declared_members = members;
        d.element_infos = element_infos.to_vec();
        d.min_length = min_length;
        d.fixed_length = fixed_length;
        d.combined_flags = combined_flags;
        d.readonly = readonly;
        t
    }

    // PORT: Go returns nil when `index >= length`; here `TypeId::NIL`.
    // Go: checker/checker.go:25402 getElementTypeOfSliceOfTupleType
    pub fn get_element_type_of_slice_of_tuple_type(
        &mut self,
        t: TypeId,
        index: i32,
        end_skip_count: i32,
        writing: bool,
        no_reductions: bool,
    ) -> TypeId {
        let length = self.get_type_reference_arity(t) - end_skip_count;
        let element_infos: Vec<TupleElementInfo> = self.target_tuple_type(t).element_infos.clone();
        if index < length {
            let type_arguments = self.get_type_arguments(t);
            let mut element_types: Vec<TypeId> = Vec::new();
            for i in index..length {
                let mut e = type_arguments[i as usize];
                if element_infos[i as usize]
                    .flags
                    .intersects(ElementFlags::VARIADIC)
                {
                    let number_type = self.number_type;
                    e = self.get_indexed_access_type(e, number_type);
                }
                element_types.push(e);
            }
            if writing {
                return self.get_intersection_type(&element_types);
            }
            let reduction = if no_reductions {
                UnionReduction::NONE
            } else {
                UnionReduction::LITERAL
            };
            return self.get_union_type_ex(&element_types, reduction, None, TypeId::NIL);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:25423 getRestTypeOfTupleType
    pub fn get_rest_type_of_tuple_type(&mut self, t: TypeId) -> TypeId {
        let fixed_length = self.target_tuple_type(t).fixed_length;
        self.get_element_type_of_slice_of_tuple_type(t, fixed_length, 0, false, false)
    }

    // Go: checker/checker.go:25427 getTupleElementTypeOutOfStartCount
    pub fn get_tuple_element_type_out_of_start_count(
        &mut self,
        t: TypeId,
        index: Number,
        undefined_like_type: TypeId,
    ) -> TypeId {
        self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
            let rest_type = c.get_rest_type_of_tuple_type(t);
            if rest_type.is_nil() {
                return c.undefined_type;
            }
            if undefined_like_type.is_some()
                && index >= Number(get_total_fixed_element_count(c.target_tuple_type(t)) as f64)
            {
                return c.get_union_type(&[rest_type, undefined_like_type]);
            }
            rest_type
        })
    }
}
