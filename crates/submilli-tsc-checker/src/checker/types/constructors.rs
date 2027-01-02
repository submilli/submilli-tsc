//! Creates types, signatures, index infos and type references. Type ids follow
//! creation order, which decides union order, so a call here is never moved or
//! dropped (`docs/architecture.md`).

use crate::prelude::*;

impl<'a> Checker<'a> {
    // PERF: always inlined. A `data` built before the call is still copied
    // into the slot with a 168-byte `memcpy`, so the hot constructors call
    // `new_type_with` and build their data in its closure.
    // Go: checker/checker.go:25575 newType
    #[inline(always)]
    pub fn new_type(
        &mut self,
        flags: TypeFlags,
        object_flags: ObjectFlags,
        data: TypeData,
    ) -> TypeId {
        self.new_type_with(flags, object_flags, move || data)
    }

    /// `new_type` with the data that `make_data` returns. `make_data` runs
    /// after the arena slot is ready (`ChunkedArena::push_with`), so a caller
    /// that builds a large `TypeData` in it has no stack copy.
    ///
    /// PERF: `make_data` must not call out of line (no allocation). A call
    /// keeps the grow path of `Vec::push`, and the whole `Type` is then built
    /// on the stack and copied with `memcpy`. Callers allocate boxed or
    /// arena data first and only move it in the closure.
    // PORT: Go sets `t.checker = c` and records the type with the tracer; the
    // checker back pointer is out of scope and the tracer went with tracing
    // (DEL-004). Go `t.id = TypeId(c.TypeCount)`
    // equals the arena index, so the new entry is pushed at that index.
    #[inline(always)]
    pub fn new_type_with(
        &mut self,
        flags: TypeFlags,
        object_flags: ObjectFlags,
        make_data: impl FnOnce() -> TypeData,
    ) -> TypeId {
        self.type_count += 1;
        let id = TypeId(self.types.len() as u32);
        debug_assert_eq!(id.0, self.type_count);
        let object_flags = object_flags.without(
            ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES_COMPUTED
                | ObjectFlags::COULD_CONTAIN_TYPE_VARIABLES
                | ObjectFlags::MEMBERS_RESOLVED,
        );
        self.types.push_with(move || Type {
            flags,
            object_flags,
            id,
            symbol: SymbolId::NIL,
            alias: None,
            data: make_data(),
        });
        id
    }

    // Go: checker/checker.go:25588 newIntrinsicType
    pub fn new_intrinsic_type(&mut self, flags: TypeFlags, intrinsic_name: &str) -> TypeId {
        self.new_intrinsic_type_ex(flags, intrinsic_name, ObjectFlags::NONE)
    }

    // Go: checker/checker.go:25592 newIntrinsicTypeEx
    pub fn new_intrinsic_type_ex(
        &mut self,
        flags: TypeFlags,
        intrinsic_name: &str,
        object_flags: ObjectFlags,
    ) -> TypeId {
        let intrinsic_name = intrinsic_name.to_string();
        self.new_type_with(flags, object_flags, move || {
            TypeData::Intrinsic(IntrinsicType { intrinsic_name })
        })
    }

    // Go: checker/checker.go:25598 createWideningType
    pub fn create_widening_type(&mut self, non_widening_type: TypeId) -> TypeId {
        if self.strict_null_checks {
            return non_widening_type;
        }
        let flags = self.ty(non_widening_type).flags;
        let intrinsic_name = self
            .ty(non_widening_type)
            .as_intrinsic_type()
            .intrinsic_name
            .clone();
        let t = self.new_intrinsic_type(flags, &intrinsic_name);
        self.ty_mut(t).object_flags |= ObjectFlags::CONTAINS_WIDENING_TYPE;
        t
    }

    // Go: checker/checker.go:25607 createUnknownUnionType
    pub fn create_unknown_union_type(&mut self) -> TypeId {
        if self.strict_null_checks {
            let undefined_type = self.undefined_type;
            let null_type = self.null_type;
            let unknown_empty_object_type = self.unknown_empty_object_type;
            return self.get_union_type(&[undefined_type, null_type, unknown_empty_object_type]);
        }
        self.unknown_type
    }

    // Go: checker/checker.go:25614 newLiteralType
    pub fn new_literal_type(
        &mut self,
        flags: TypeFlags,
        value: Option<LiteralValue>,
        regular_type: TypeId,
    ) -> TypeId {
        self.spend_value(value.as_ref());
        let t = self.new_type_with(flags, ObjectFlags::NONE, move || {
            TypeData::Literal(LiteralType {
                value,
                fresh_type: TypeId::NIL,
                regular_type: TypeId::NIL,
                property_name: std::cell::OnceCell::new(),
                go_plain: std::cell::OnceCell::new(),
            })
        });
        let regular = if regular_type.is_some() {
            regular_type
        } else {
            t
        };
        self.ty_mut(t).as_literal_type_mut().regular_type = regular;
        t
    }
    // Go: checker/checker.go:25626 newUniqueESSymbolType
    pub fn new_unique_es_symbol_type(&mut self, symbol: SymbolId, name: &str) -> TypeId {
        let name = name.to_string();
        let t = self.new_type_with(TypeFlags::UNIQUE_ES_SYMBOL, ObjectFlags::NONE, move || {
            TypeData::UniqueESSymbol(UniqueESSymbolType { name })
        });
        self.ty_mut(t).symbol = symbol;
        t
    }

    // Go: checker/checker.go:25634 newObjectType
    pub fn new_object_type(&mut self, object_flags: ObjectFlags, symbol: SymbolId) -> TypeId {
        // PERF: the boxed kinds are allocated here, before `new_type_with`,
        // so its closure makes no call and the `Type` (with the large inline
        // `TypeReference` or `ObjectType`) is written straight into its arena
        // slot. An allocation in the closure kept a 192-byte `memcpy`.
        // `Kind` keeps the Go test order.
        enum Kind {
            Interface(Box<InterfaceType>),
            Tuple(Box<TupleType>),
            Reference,
            Mapped(Box<MappedType>),
            ReverseMapped(Box<ReverseMappedType>),
            EvolvingArray(Box<EvolvingArrayType>),
            InstantiationExpression(Box<InstantiationExpressionType>),
            Anonymous,
        }
        let kind = if object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE) {
            Kind::Interface(Box::default())
        } else if object_flags.intersects(ObjectFlags::TUPLE) {
            Kind::Tuple(Box::default())
        } else if object_flags.intersects(ObjectFlags::REFERENCE) {
            Kind::Reference
        } else if object_flags.intersects(ObjectFlags::MAPPED) {
            Kind::Mapped(Box::default())
        } else if object_flags.intersects(ObjectFlags::REVERSE_MAPPED) {
            Kind::ReverseMapped(Box::default())
        } else if object_flags.intersects(ObjectFlags::EVOLVING_ARRAY) {
            Kind::EvolvingArray(Box::default())
        } else if object_flags.intersects(ObjectFlags::INSTANTIATION_EXPRESSION_TYPE) {
            Kind::InstantiationExpression(Box::default())
        } else if object_flags.intersects(ObjectFlags::ANONYMOUS) {
            Kind::Anonymous
        } else {
            panic!("Unhandled case in newObjectType")
        };
        let t = self.new_type_with(TypeFlags::OBJECT, object_flags, move || match kind {
            Kind::Interface(d) => TypeData::Interface(d),
            Kind::Tuple(d) => TypeData::Tuple(d),
            Kind::Reference => TypeData::TypeReference(TypeReference::default()),
            Kind::Mapped(d) => TypeData::Mapped(d),
            Kind::ReverseMapped(d) => TypeData::ReverseMapped(d),
            Kind::EvolvingArray(d) => TypeData::EvolvingArray(d),
            Kind::InstantiationExpression(d) => TypeData::InstantiationExpression(d),
            Kind::Anonymous => TypeData::Object(ObjectType::default()),
        });
        self.ty_mut(t).symbol = symbol;
        t
    }

    // Go: checker/checker.go:25670 newAnonymousType
    pub fn new_anonymous_type(
        &mut self,
        symbol: SymbolId,
        members: SymbolTable,
        call_signatures: &[SignatureId],
        construct_signatures: &[SignatureId],
        index_infos: &[IndexInfoId],
    ) -> TypeId {
        let t = self.new_object_type(ObjectFlags::ANONYMOUS, symbol);
        self.set_structured_type_members(
            t,
            members,
            call_signatures,
            construct_signatures,
            index_infos,
        );
        t
    }

    // Go: checker/checker.go:25683 createTypeReference
    pub fn create_type_reference(&mut self, target: TypeId, type_arguments: &[TypeId]) -> TypeId {
        self.create_type_reference_ex(target, type_arguments, ObjectFlags::NONE)
    }

    // Go: checker/checker.go:25687 createTypeReferenceEx
    pub fn create_type_reference_ex(
        &mut self,
        target: TypeId,
        type_arguments: &[TypeId],
        object_flags: ObjectFlags,
    ) -> TypeId {
        let id = self.get_type_list_key(type_arguments);
        if let Some(instantiations) = &self.ty(target).as_interface_type().instantiations {
            if let Some(&t) = instantiations.get(&id) {
                return t;
            }
        }
        let propagating = self.get_propagating_flags_of_types(type_arguments, TypeFlags::NONE);
        let target_symbol = self.ty(target).symbol;
        let t = self.new_object_type(
            ObjectFlags::REFERENCE | object_flags | propagating,
            target_symbol,
        );
        {
            let d = self.ty_mut(t).as_type_reference_mut();
            d.object.target = target;
            d.resolved_type_arguments = type_arguments.into();
        }
        // PORT: Go writes into the interface's instantiations map, which
        // panics when the map is nil. The same happens here.
        self.ty_mut(target)
            .as_interface_type_mut()
            .instantiations
            .as_mut()
            .expect("assignment to entry in nil map")
            .insert(id, t);
        t
    }

    // Go: checker/checker.go:25701 createDeferredTypeReference
    pub fn create_deferred_type_reference(
        &mut self,
        target: TypeId,
        node: Node,
        mapper: MapperId,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let mut alias = alias;
        if alias.is_none() {
            alias = self.get_alias_for_type_node(node);
            if let Some(a) = &alias {
                if mapper.is_some() {
                    // PORT: Go mutates the freshly created alias in place. The
                    // `Rc` is not shared yet, so a rebuilt alias is equivalent.
                    let symbol = a.symbol;
                    let type_arguments = a.type_arguments.clone();
                    let instantiated = self.instantiate_types(&type_arguments, mapper);
                    alias = Some(Rc::new(TypeAlias {
                        symbol,
                        type_arguments: instantiated,
                    }));
                }
            }
        }
        let target_symbol = self.ty(target).symbol;
        let t = self.new_object_type(ObjectFlags::REFERENCE, target_symbol);
        self.ty_mut(t).alias = alias;
        let d = self.ty_mut(t).as_type_reference_mut();
        d.object.target = target;
        d.object.mapper = mapper;
        d.node = node;
        t
    }

    // Go: checker/checker.go:25717 cloneTypeReference
    pub fn clone_type_reference(&mut self, source: TypeId) -> TypeId {
        let source_symbol = self.ty(source).symbol;
        let t = self.new_object_type(ObjectFlags::REFERENCE, source_symbol);
        let source_object_flags = self.ty(source).object_flags;
        let source_target = self.ty(source).as_type_reference().object.target;
        let source_args = self
            .ty(source)
            .as_type_reference()
            .resolved_type_arguments
            .clone();
        self.ty_mut(t).object_flags = source_object_flags.without(ObjectFlags::MEMBERS_RESOLVED);
        self.ty_mut(t).as_type_reference_mut().object.target = source_target;
        self.ty_mut(t)
            .as_type_reference_mut()
            .resolved_type_arguments = source_args;
        t
    }

    // Go: checker/checker.go:25725 setStructuredTypeMembers
    pub fn set_structured_type_members(
        &mut self,
        t: TypeId,
        members: SymbolTable,
        call_signatures: &[SignatureId],
        construct_signatures: &[SignatureId],
        index_infos: &[IndexInfoId],
    ) {
        let signatures = if construct_signatures.is_empty() {
            call_signatures.into()
        } else if call_signatures.is_empty() {
            construct_signatures.into()
        } else {
            let mut signatures = call_signatures.to_vec();
            signatures.extend_from_slice(construct_signatures);
            signatures.into()
        };
        self.set_structured_type_members_ex(
            t,
            members,
            SymbolTable::NIL,
            signatures,
            call_signatures.len(),
            index_infos.into(),
        );
    }

    /// `set_structured_type_members` with the final lists: `signatures` is
    /// the call signatures and then the construct signatures, and the first
    /// `call_signature_count` of them are the call signatures. The lists are
    /// stored without a copy. When `declared` is not nil, `members` is
    /// `instantiate_symbol_table(declared, ..)` and its properties come from
    /// `get_named_members_of_instantiation` (the same list).
    ///
    /// PERF: `resolve_object_type_members` passes the declared lists of a
    /// type without instantiation, so the type shares them, as Go shares
    /// its slices.
    pub(crate) fn set_structured_type_members_ex(
        &mut self,
        t: TypeId,
        members: SymbolTable,
        declared: SymbolTable,
        signatures: SharedList<SignatureId>,
        call_signature_count: usize,
        index_infos: SharedList<IndexInfoId>,
    ) {
        self.ty_mut(t).object_flags |= ObjectFlags::MEMBERS_RESOLVED;
        self.ty_mut(t).as_structured_type_mut().members = members;
        let t_symbol = self.ty(t).symbol;
        // `get_named_members` returns the final list (one exact-size
        // allocation), so it is stored without a copy.
        let properties = if declared.is_some() {
            self.get_named_members_of_instantiation(members, declared, t_symbol)
        } else {
            self.get_named_members(members, t_symbol)
        };
        let data = self.ty_mut(t).as_structured_type_mut();
        data.properties = properties;
        data.set_signatures(signatures, call_signature_count as i32, index_infos);
    }

    // Go: checker/checker.go:25756 newTypeParameter
    pub fn new_type_parameter(&mut self, symbol: SymbolId) -> TypeId {
        let t = self.new_type_with(TypeFlags::TYPE_PARAMETER, ObjectFlags::NONE, || {
            TypeData::TypeParameter(TypeParameter::default())
        });
        self.ty_mut(t).symbol = symbol;
        t
    }

    // This function is used to propagate certain flags when creating new object type references and union types.
    // It is only necessary to do so if a constituent type might be the undefined type, the null type, the type
    // of an object literal or a non-inferrable type. This is because there are operations in the type checker
    // that care about the presence of such types at arbitrary depth in a containing type.
    // Go: checker/checker.go:25766 getPropagatingFlagsOfTypes
    pub fn get_propagating_flags_of_types(
        &self,
        types: &[TypeId],
        exclude_kinds: TypeFlags,
    ) -> ObjectFlags {
        let mut result = ObjectFlags::NONE;
        for &t in types {
            let ty = self.ty(t);
            if !ty.flags.intersects(exclude_kinds) {
                result |= ty.object_flags;
            }
        }
        result & ObjectFlags::PROPAGATING_FLAGS
    }

    // PERF: the data is made in its arena or heap slot (`new_with`) and
    // `types` is written there, so the 216-byte `UnionType` is not copied.
    // The `new_type_with` closure only moves the `TypeBox` and makes no call.
    // Go: checker/checker.go:25776 newUnionType
    pub fn new_union_type(&mut self, object_flags: ObjectFlags, types: &[TypeId]) -> TypeId {
        let types = SharedList::from(types);
        let mut data = TypeBox::new_with(UnionType::default);
        data.union_or_intersection.types = types;
        self.new_type_with(TypeFlags::UNION, object_flags, move || {
            TypeData::Union(data)
        })
    }

    // PERF: built in place, as in `new_union_type`.
    // Go: checker/checker.go:25782 newIntersectionType
    pub fn new_intersection_type(&mut self, object_flags: ObjectFlags, types: &[TypeId]) -> TypeId {
        let types = SharedList::from(types);
        let mut data = TypeBox::new_with(IntersectionType::default);
        data.union_or_intersection.types = types;
        self.new_type_with(TypeFlags::INTERSECTION, object_flags, move || {
            TypeData::Intersection(data)
        })
    }

    // Go: checker/checker.go:25788 newIndexedAccessType
    pub fn new_indexed_access_type(
        &mut self,
        object_type: TypeId,
        index_type: TypeId,
        access_flags: AccessFlags,
    ) -> TypeId {
        self.new_type_with(TypeFlags::INDEXED_ACCESS, ObjectFlags::NONE, || {
            let mut data = IndexedAccessType::default();
            data.object_type = object_type;
            data.index_type = index_type;
            data.access_flags = access_flags;
            TypeData::IndexedAccess(data)
        })
    }

    // Go: checker/checker.go:25796 newIndexType
    pub fn new_index_type(&mut self, target: TypeId, index_flags: IndexFlags) -> TypeId {
        self.new_type_with(TypeFlags::INDEX, ObjectFlags::NONE, || {
            let mut data = IndexType::default();
            data.target = target;
            data.index_flags = index_flags;
            TypeData::Index(data)
        })
    }

    // Go: checker/checker.go:25803 newTemplateLiteralType
    pub fn new_template_literal_type(&mut self, texts: &[String], types: &[TypeId]) -> TypeId {
        // PERF: the lists are made first, so the `new_type_with` closure
        // makes no call.
        let bytes = texts.iter().map(String::len);
        self.spend_memory(bytes.fold(std::mem::size_of_val(texts), usize::saturating_add));
        let texts: Rc<[String]> = texts.into();
        let types = SharedList::from(types);
        let go_plain = !texts
            .iter()
            .any(|text| crate::scanner_util::contains_unit_marker(text));
        self.new_type_with(TypeFlags::TEMPLATE_LITERAL, ObjectFlags::NONE, move || {
            TypeData::TemplateLiteral(TemplateLiteralType {
                constrained: ConstrainedType::default(),
                texts,
                types,
                go_plain,
            })
        })
    }

    // Go: checker/checker.go:25810 newStringMappingType
    pub fn new_string_mapping_type(&mut self, symbol: SymbolId, target: TypeId) -> TypeId {
        let t = self.new_type_with(TypeFlags::STRING_MAPPING, ObjectFlags::NONE, || {
            let mut data = StringMappingType::default();
            data.target = target;
            TypeData::StringMapping(data)
        });
        self.ty_mut(t).symbol = symbol;
        t
    }

    // Go: checker/checker.go:25818 newConditionalType
    pub fn new_conditional_type(
        &mut self,
        root: Rc<RefCell<ConditionalRoot>>,
        mapper: MapperId,
        combined_mapper: MapperId,
    ) -> TypeId {
        let (root_check_type, root_extends_type) = {
            let r = root.borrow();
            (r.check_type, r.extends_type)
        };
        let check_type = self.instantiate_type(root_check_type, mapper);
        let extends_type = self.instantiate_type(root_extends_type, mapper);
        // PERF: every field is written here. `ConditionalType::default()`
        // made a default `root` (an `Rc` allocation) only to drop it, and the
        // data was copied into the slot.
        self.new_type_with(TypeFlags::CONDITIONAL, ObjectFlags::NONE, move || {
            TypeData::Conditional(ConditionalType {
                constrained: ConstrainedType::default(),
                root,
                check_type,
                extends_type,
                resolved_true_type: TypeId::NIL,
                resolved_false_type: TypeId::NIL,
                resolved_inferred_true_type: TypeId::NIL,
                resolved_default_constraint: TypeId::NIL,
                resolved_constraint_of_distributive: TypeId::NIL,
                mapper,
                combined_mapper,
            })
        })
    }

    // Go: checker/checker.go:25828 newSubstitutionType
    pub fn new_substitution_type(&mut self, base_type: TypeId, constraint: TypeId) -> TypeId {
        self.new_type_with(TypeFlags::SUBSTITUTION, ObjectFlags::NONE, || {
            let mut data = SubstitutionType::default();
            data.base_type = base_type;
            data.constraint = constraint;
            TypeData::Substitution(data)
        })
    }

    // Go: checker/checker.go:25835 newSignature
    // PORT: Go allocates from `signatureArena` and numbers signatures with
    // `SignatureCount`. Here the arena index is the id; both counters stay equal
    // because the arena has a dummy entry at index 0.
    pub fn new_signature(
        &mut self,
        flags: SignatureFlags,
        declaration: Node,
        type_parameters: &[TypeId],
        this_parameter: SymbolId,
        parameters: &[SymbolId],
        resolved_return_type: TypeId,
        resolved_type_predicate: TypePredicateId,
        min_argument_count: i32,
    ) -> SignatureId {
        self.new_signature_owned(
            flags,
            declaration,
            type_parameters.to_vec(),
            this_parameter,
            parameters.to_vec(),
            resolved_return_type,
            resolved_type_predicate,
            min_argument_count,
        )
    }

    /// `new_signature` for a caller that owns the lists, so the signature
    /// takes them without a copy.
    pub fn new_signature_owned(
        &mut self,
        flags: SignatureFlags,
        declaration: Node,
        type_parameters: Vec<TypeId>,
        this_parameter: SymbolId,
        parameters: Vec<SymbolId>,
        resolved_return_type: TypeId,
        resolved_type_predicate: TypePredicateId,
        min_argument_count: i32,
    ) -> SignatureId {
        self.signature_count += 1;
        let id = SignatureId(u32::try_from(self.signatures.len()).expect("signature overflow"));
        debug_assert_eq!(id.0, self.signature_count);
        self.signatures.push(Signature {
            id,
            flags,
            declaration,
            type_parameters,
            parameters,
            this_parameter,
            resolved_return_type,
            resolved_type_predicate,
            min_argument_count,
            resolved_min_argument_count: -1,
            ..Signature::default()
        });
        id
    }

    // PORT: helpers for Go slice identity of signature type parameter lists
    // (`Signature::type_parameters_origin`). A new origin stands for a newly
    // allocated Go slice.
    pub fn new_type_parameters_origin(&mut self) -> u32 {
        self.type_parameters_origin_count += 1;
        self.type_parameters_origin_count
    }

    // Returns the origin of the type parameter list of `sig`, giving the
    // list one first when Go is about to share its slice with another
    // signature. Empty lists need none (`core.Same` compares lengths first),
    // but an empty list that already has one (a non-nil empty Go slice, see
    // `class_type_parameters_origin`) keeps it.
    pub fn share_type_parameters_origin(&mut self, sig: SignatureId) -> u32 {
        let s = self.sig(sig);
        if s.type_parameters.is_empty() || s.type_parameters_origin != 0 {
            return s.type_parameters_origin;
        }
        let origin = self.new_type_parameters_origin();
        self.sig_mut(sig).type_parameters_origin = origin;
        origin
    }

    // Origin of the Go slice `classType.AsInterfaceType().LocalTypeParameters()`.
    // Go returns nil only when `allTypeParameters` is empty. A class always
    // holds its this-type there, so a non-generic class gets a non-nil empty
    // slice, and the origin marks it as non-nil (read by the language
    // service `getPossibleGenericSignatures`, `TypeParameters() != nil`).
    pub fn class_type_parameters_origin(&mut self, class_type: TypeId) -> u32 {
        if self
            .ty(class_type)
            .as_interface_type()
            .all_type_parameters
            .is_empty()
        {
            return 0;
        }
        if let Some(&origin) = self.class_type_parameters_origins.get(&class_type) {
            return origin;
        }
        let origin = self.new_type_parameters_origin();
        self.class_type_parameters_origins
            .insert(class_type, origin);
        origin
    }

    // Go `core.Same(source.typeParameters, target.typeParameters)`: same
    // length, and either empty or the same backing slice.
    pub fn same_signature_type_parameters(&self, source: SignatureId, target: SignatureId) -> bool {
        let (s, t) = (self.sig(source), self.sig(target));
        s.type_parameters.len() == t.type_parameters.len()
            && (s.type_parameters.is_empty()
                || source == target
                || s.type_parameters_origin != 0
                    && s.type_parameters_origin == t.type_parameters_origin)
    }

    // Go: checker/checker.go:25851 newIndexInfo
    pub fn new_index_info(
        &mut self,
        key_type: TypeId,
        value_type: TypeId,
        is_readonly: bool,
        declaration: Node,
        components: &[Node],
    ) -> IndexInfoId {
        let id = IndexInfoId(u32::try_from(self.index_infos.len()).expect("index info overflow"));
        self.index_infos.push(IndexInfo {
            key_type,
            value_type,
            is_readonly,
            declaration,
            components: components.to_vec(),
            ..IndexInfo::default()
        });
        id
    }
}
