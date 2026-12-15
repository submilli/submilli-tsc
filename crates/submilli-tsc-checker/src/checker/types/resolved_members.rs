//! Resolves the members of class, reference, anonymous, mapped, union and
//! intersection types. Reads of the result are `checker/types/members.rs`.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:19501 resolveStructuredTypeMembers
    // PORT: Go returns `*StructuredType`. Rust returns a shared borrow of the
    // resolved type's `StructuredType`; callers that need to call other
    // checker methods copy what they need out of it first.
    // PORT: the resolved case is the common one, so it stays inline and the
    // dispatch below is out of line.
    // PERF: the resolved path returns from inside the flags test, so the
    // test and the cast read the same `&Type` (one arena lookup). With the
    // cast after the `if`, the slow path joins the fast path before the cast
    // and the arena was read again.
    #[inline]
    pub fn resolve_structured_type_members(&mut self, t: TypeId) -> &StructuredType {
        if self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::MEMBERS_RESOLVED)
        {
            return self.ty(t).as_structured_type();
        }
        self.resolve_structured_type_members_slow(t)
    }

    /// The member resolution dispatch of `resolve_structured_type_members`.
    #[inline(never)]
    fn resolve_structured_type_members_slow(&mut self, t: TypeId) -> &StructuredType {
        let flags = self.ty(t).flags;
        let object_flags = self.ty(t).object_flags;
        // SUBMILLI INTERVENTION (O-131): in `submilli` mode, note that
        // `t`'s members resolve, and the type-resolution stack's height, so
        // row `object-type-truthiness` relates no partial `t` (a cycle,
        // `Checker::members_resolving`, D-895, D-896); Go: checker/checker.go:resolveStructuredTypeMembers
        let noted = self.compiler_options.submilli_scope().is_some()
            && !self.members_resolving.contains_key(&t);
        if noted {
            let height = self.type_resolutions.len();
            self.members_resolving.insert(t, height);
        }
        if flags.intersects(TypeFlags::OBJECT) {
            if object_flags.intersects(ObjectFlags::REFERENCE) {
                self.resolve_type_reference_members(t);
            } else if object_flags.intersects(ObjectFlags::CLASS_OR_INTERFACE) {
                self.resolve_class_or_interface_members(t);
            } else if object_flags.intersects(ObjectFlags::REVERSE_MAPPED) {
                self.resolve_reverse_mapped_type_members(t);
            } else if object_flags.intersects(ObjectFlags::ANONYMOUS) {
                self.resolve_anonymous_type_members(t);
            } else if object_flags.intersects(ObjectFlags::MAPPED) {
                self.resolve_mapped_type_members(t);
            } else {
                panic!("Unhandled case in resolveStructuredTypeMembers");
            }
        } else if flags.intersects(TypeFlags::UNION) {
            self.resolve_union_type_members(t);
        } else if flags.intersects(TypeFlags::INTERSECTION) {
            self.resolve_intersection_type_members(t);
        } else {
            panic!("Unhandled case in resolveStructuredTypeMembers");
        }
        // SUBMILLI INTERVENTION (O-131): `t`'s members are resolved
        // (D-895, D-896); Go: checker/checker.go:resolveStructuredTypeMembers
        if noted {
            self.members_resolving.remove(&t);
        }
        self.ty(t).as_structured_type()
    }

    // Go: checker/checker.go:19530 resolveClassOrInterfaceMembers
    pub fn resolve_class_or_interface_members(&mut self, t: TypeId) {
        self.resolve_object_type_members(t, t, &[], &[]);
    }

    // Go: checker/checker.go:19534 resolveTypeReferenceMembers
    pub fn resolve_type_reference_members(&mut self, t: TypeId) {
        let source = self.ty(t).target();
        let type_parameters = self
            .ty(source)
            .as_interface_type()
            .all_type_parameters
            .clone();
        // One exact-size allocation: the arguments, then `t` as the `this`
        // argument when only that one is missing.
        let padded_type_arguments = {
            let type_arguments = self.type_arguments_of(t);
            let pad = type_arguments.len() == type_parameters.len().wrapping_sub(1);
            let mut padded = Vec::with_capacity(type_arguments.len() + usize::from(pad));
            padded.extend_from_slice(&type_arguments);
            if pad {
                padded.push(t);
            }
            padded
        };
        self.resolve_object_type_members(t, source, &type_parameters, &padded_type_arguments);
    }

    // Go: checker/checker.go:19545 resolveObjectTypeMembers
    // PERF: the declared lists are `SharedList`s. A type without
    // instantiation stores them without a copy, and an instantiated list
    // that does not change is the declared list, as in Go.
    pub fn resolve_object_type_members(
        &mut self,
        t: TypeId,
        source: TypeId,
        type_parameters: &[TypeId],
        type_arguments: &[TypeId],
    ) {
        let mut mapper = MapperId::NIL;
        let mut members: SymbolTable;
        let mut call_signatures: SharedList<SignatureId>;
        let mut construct_signatures: SharedList<SignatureId>;
        let mut index_infos: SharedList<IndexInfoId>;
        let mut instantiated = false;
        let (
            declared_members,
            declared_call_signatures,
            declared_construct_signatures,
            declared_index_infos,
        ) = {
            let resolved = self.resolve_declared_members(source);
            (
                resolved.declared_members,
                resolved.declared_call_signatures.clone(),
                resolved.declared_construct_signatures.clone(),
                resolved.declared_index_infos.clone(),
            )
        };
        if type_parameters == type_arguments {
            members = declared_members;
            call_signatures = declared_call_signatures;
            construct_signatures = declared_construct_signatures;
            index_infos = declared_index_infos;
        } else {
            instantiated = true;
            mapper = self.new_type_mapper(type_parameters, type_arguments);
            members = self.instantiate_symbol_table(declared_members, mapper);
            call_signatures = self.instantiate_shared_list(
                declared_call_signatures,
                mapper,
                Checker::instantiate_signature,
            );
            construct_signatures = self.instantiate_shared_list(
                declared_construct_signatures,
                mapper,
                Checker::instantiate_signature,
            );
            index_infos = self.instantiate_shared_list(
                declared_index_infos,
                mapper,
                Checker::instantiate_index_info,
            );
        }
        // PERF: an instantiated table reuses the named members order of
        // `declared_members` (`get_named_members_of_instantiation`) until
        // inherited members are added to it.
        let instantiated_from = if instantiated {
            declared_members
        } else {
            SymbolTable::NIL
        };
        let base_types = self.get_base_types_shared(source);
        if !base_types.is_empty() {
            if !instantiated {
                // PORT: Go `maps.Clone(members)`; a nil map clones to nil.
                members = self.symbols.clone_table(members);
            }
            let this_argument = type_arguments.last().copied().unwrap_or(TypeId::NIL);
            for base_type in base_types {
                let mut instantiated_base_type = base_type;
                if this_argument.is_some() {
                    let instantiated_type = self.instantiate_type(base_type, mapper);
                    instantiated_base_type = self.get_type_with_this_argument(
                        instantiated_type,
                        this_argument,
                        false, /*needsApparentType*/
                    );
                }
                let base_properties = self.get_properties_of_type(instantiated_base_type);
                members = self.add_inherited_members(members, &base_properties);
                call_signatures = SharedList::concat(
                    call_signatures,
                    self.get_signatures_of_type(instantiated_base_type, SignatureKind::CALL),
                );
                construct_signatures = SharedList::concat(
                    construct_signatures,
                    self.get_signatures_of_type(instantiated_base_type, SignatureKind::CONSTRUCT),
                );
                let inherited_index_infos: SharedList<IndexInfoId> =
                    if instantiated_base_type != self.any_type {
                        self.get_index_infos_of_type(instantiated_base_type)
                    } else {
                        SharedList::from(&[self.any_base_type_index_info][..])
                    };
                let filtered: Vec<IndexInfoId> = inherited_index_infos
                    .iter()
                    .copied()
                    .filter(|&info| {
                        let key_type = self.index_info(info).key_type;
                        self.find_index_info(&index_infos, key_type).is_nil()
                    })
                    .collect();
                index_infos = SharedList::concat(index_infos, SharedList::from(filtered));
            }
            let call_signature_count = call_signatures.len();
            self.set_structured_type_members_ex(
                t,
                members,
                SymbolTable::NIL,
                SharedList::concat(call_signatures, construct_signatures),
                call_signature_count,
                index_infos,
            );
            self.augment_members_set(t);
            return;
        }
        let call_signature_count = call_signatures.len();
        self.set_structured_type_members_ex(
            t,
            members,
            instantiated_from,
            SharedList::concat(call_signatures, construct_signatures),
            call_signature_count,
            index_infos,
        );
        self.augment_members_set(t);
    }

    /// Go `instantiateList` on a shared list. When no element changes, the
    /// result is `values` itself, as Go returns the input slice.
    fn instantiate_shared_list<T: Copy + Default + PartialEq>(
        &mut self,
        values: SharedList<T>,
        m: MapperId,
        instantiator: fn(&mut Checker<'a>, T, MapperId) -> T,
    ) -> SharedList<T> {
        match self.instantiate_list_if_changed(&values, m, instantiator) {
            Some(list) => list.into(),
            None => values,
        }
    }
}

impl Type {
    /// The resolved base types of a class, interface or tuple: Go
    /// `getBaseTypes` (checker.go:19571) when it has no work to do. `None`
    /// when they are not resolved yet or this is another kind of type; then
    /// call `get_base_types_shared`, which has side effects.
    ///
    /// PERF: no arena read and no call. `has_base_type` uses it on each
    /// step of its walk.
    #[inline(always)]
    pub fn resolved_base_types(&self) -> Option<&SharedList<TypeId>> {
        if !self
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::TUPLE)
        {
            return None;
        }
        match self.data.as_interface_type() {
            Some(data) if data.base_types_resolved => Some(&data.resolved_base_types),
            // PORT: data that is not an interface panics in
            // `get_base_types_shared`, as Go `AsInterfaceType` does.
            _ => None,
        }
    }
}

// Go: checker/checker.go:19594 findIndexInfo
// PORT: package-level Go function that reads index info data, so it is a
// `Checker` method (`&self`).
impl<'a> Checker<'a> {
    pub fn find_index_info(&self, index_infos: &[IndexInfoId], key_type: TypeId) -> IndexInfoId {
        for &info in index_infos {
            if self.index_info(info).key_type == key_type {
                return info;
            }
        }
        IndexInfoId::NIL
    }

    // Go: checker/checker.go:20034 addInheritedMembers
    pub fn add_inherited_members(
        &mut self,
        symbols: SymbolTable,
        base_symbols: &[SymbolId],
    ) -> SymbolTable {
        let mut symbols = symbols;
        // PERF: room for every base property up front, so the loop does not
        // grow the table or rebuild its index. Entry order does not change.
        self.symbols.reserve(symbols, base_symbols.len());
        for &base in base_symbols {
            if !self.is_static_private_identifier_property(base) {
                let base_name = self.sym(base).name.clone();
                // PORT: one table lookup for the Go read and write. A nil
                // table has no entry, so Go always writes; make it first.
                if symbols.is_nil() {
                    symbols = self.symbols.new_table_with_capacity(base_symbols.len());
                }
                self.symbols
                    .set_if_absent_or(symbols, &base_name, base, |s| {
                        !s.flags.intersects(SymbolFlags::VALUE)
                    });
            }
        }
        symbols
    }

    // Go: checker/checker.go:20048 resolveDeclaredMembers
    // PORT: returns `t.AsInterfaceType()` borrowed from the type arena.
    pub fn resolve_declared_members(&mut self, t: TypeId) -> &InterfaceType {
        if !self.ty(t).as_interface_type().declared_members_resolved {
            let symbol = self.ty(t).symbol;
            let members = self.get_members_of_symbol(symbol);
            {
                let d = self.ty_mut(t).as_interface_type_mut();
                d.declared_members_resolved = true;
                d.declared_members = members;
            }
            let call_symbol = self.symbols.get(members, &Name::INTERNAL_CALL);
            let call_signatures = self.get_signatures_of_symbol(call_symbol);
            self.ty_mut(t)
                .as_interface_type_mut()
                .declared_call_signatures = call_signatures.into();
            let new_symbol = self.symbols.get(members, &Name::INTERNAL_NEW);
            let construct_signatures = self.get_signatures_of_symbol(new_symbol);
            self.ty_mut(t)
                .as_interface_type_mut()
                .declared_construct_signatures = construct_signatures.into();
            let index_infos = self.get_index_infos_of_symbol(symbol);
            self.ty_mut(t).as_interface_type_mut().declared_index_infos = index_infos.into();
        }
        self.ty(t).as_interface_type()
    }

    // Go: checker/checker.go:20061 getIndexInfosOfSymbol
    pub fn get_index_infos_of_symbol(&mut self, symbol: SymbolId) -> Vec<IndexInfoId> {
        let index_symbol = self.get_index_symbol(symbol);
        if index_symbol.is_some() {
            let members = self.get_members_of_symbol(symbol);
            // PORT: Go `maps.Values` order is random; ours is insertion order.
            let sibling_symbols = self.symbols.values(members);
            return self.get_index_infos_of_index_symbol(index_symbol, &sibling_symbols);
        }
        Vec::new()
    }

    // note intentional similarities to index signature building in `checkObjectLiteral` for parity
    // Go: checker/checker.go:20070 getIndexInfosOfIndexSymbol
    pub fn get_index_infos_of_index_symbol(
        &mut self,
        index_symbol: SymbolId,
        sibling_symbols: &[SymbolId],
    ) -> Vec<IndexInfoId> {
        let mut index_infos: Vec<IndexInfoId> = Vec::new();
        let mut has_computed_string_property = false;
        let mut has_computed_number_property = false;
        let mut has_computed_symbol_property = false;
        let mut readonly_computed_string_property = true;
        let mut readonly_computed_number_property = true;
        let mut readonly_computed_symbol_property = true;
        let mut property_symbols: Vec<SymbolId> = Vec::new();
        let declarations = self.sym(index_symbol).declarations.clone();
        for &declaration in declarations.iter() {
            if is_index_signature_declaration(self.ast, declaration) {
                let parameters = declaration.parameters(self.ast);
                let return_type_node = declaration.type_(self.ast);
                if parameters.len() == 1 {
                    let type_node = parameters.get(0).type_(self.ast);
                    if type_node.is_some() {
                        let mut value_type = self.any_type;
                        if return_type_node.is_some() {
                            value_type = self.get_type_from_type_node(return_type_node);
                        }
                        let key_types = self.get_type_from_type_node(type_node);
                        self.for_each_type(key_types, &mut |c: &mut Checker, key_type: TypeId| {
                            if c.is_valid_index_key_type(key_type)
                                && c.find_index_info(&index_infos, key_type).is_nil()
                            {
                                let index_info = c.new_index_info(
                                    key_type,
                                    value_type,
                                    has_modifier(self.ast, declaration, ModifierFlags::READONLY),
                                    declaration,
                                    &[],
                                );
                                index_infos.push(index_info);
                            }
                        });
                    }
                }
            } else if self.has_late_bindable_index_signature(declaration) {
                let decl_name = if is_binary_expression(self.ast, declaration) {
                    declaration.left(self.ast)
                } else {
                    declaration.name(self.ast)
                };
                let key_type = if is_element_access_expression(self.ast, decl_name) {
                    self.check_expression_cached(decl_name.argument_expression(self.ast))
                } else {
                    self.check_computed_property_name(decl_name)
                };
                if self.find_index_info(&index_infos, key_type).is_some() {
                    continue;
                    // Explicit index for key type takes priority
                }
                let string_number_symbol_type = self.string_number_symbol_type;
                if self.is_type_assignable_to(key_type, string_number_symbol_type) {
                    let number_type = self.number_type;
                    let es_symbol_type = self.es_symbol_type;
                    if self.is_type_assignable_to(key_type, number_type) {
                        has_computed_number_property = true;
                        if !has_readonly_modifier(self.ast, declaration) {
                            readonly_computed_number_property = false;
                        }
                    } else if self.is_type_assignable_to(key_type, es_symbol_type) {
                        has_computed_symbol_property = true;
                        if !has_readonly_modifier(self.ast, declaration) {
                            readonly_computed_symbol_property = false;
                        }
                    } else {
                        has_computed_string_property = true;
                        if !has_readonly_modifier(self.ast, declaration) {
                            readonly_computed_string_property = false;
                        }
                    }
                    property_symbols.push(declaration.symbol(self.ast));
                }
            }
        }
        if has_computed_string_property
            || has_computed_number_property
            || has_computed_symbol_property
        {
            for &sym in sibling_symbols {
                if sym != index_symbol {
                    property_symbols.push(sym);
                }
            }
            // aggregate similar index infos implied to be the same key to the same combined index info
            let string_type = self.string_type;
            if has_computed_string_property
                && self.find_index_info(&index_infos, string_type).is_nil()
            {
                let info = self.get_object_literal_index_info(
                    readonly_computed_string_property,
                    &property_symbols,
                    string_type,
                );
                index_infos.push(info);
            }
            let number_type = self.number_type;
            if has_computed_number_property
                && self.find_index_info(&index_infos, number_type).is_nil()
            {
                let info = self.get_object_literal_index_info(
                    readonly_computed_number_property,
                    &property_symbols,
                    number_type,
                );
                index_infos.push(info);
            }
            let es_symbol_type = self.es_symbol_type;
            if has_computed_symbol_property
                && self.find_index_info(&index_infos, es_symbol_type).is_nil()
            {
                let info = self.get_object_literal_index_info(
                    readonly_computed_symbol_property,
                    &property_symbols,
                    es_symbol_type,
                );
                index_infos.push(info);
            }
        }
        index_infos
    }

    // NOTE: currently does not make pattern literal indexers, eg `${number}px`
    // Go: checker/checker.go:20157 getObjectLiteralIndexInfo
    pub fn get_object_literal_index_info(
        &mut self,
        is_readonly: bool,
        properties: &[SymbolId],
        key_type: TypeId,
    ) -> IndexInfoId {
        let mut prop_types: Vec<TypeId> = Vec::new();
        let mut components: Vec<Node> = Vec::new();
        for &prop in properties {
            if key_type == self.string_type && !self.is_symbol_with_symbol_name(prop)
                || key_type == self.number_type && self.is_symbol_with_numeric_name(prop)
                || key_type == self.es_symbol_type && self.is_symbol_with_symbol_name(prop)
            {
                let prop_type = self.get_type_of_symbol(prop);
                prop_types.push(prop_type);
                if self.is_symbol_with_computed_name(prop) {
                    components.push(self.sym(prop).declarations[0]);
                }
            }
        }
        let mut union_type = self.undefined_type;
        if !prop_types.is_empty() {
            union_type =
                self.get_union_type_ex(&prop_types, UnionReduction::SUBTYPE, None, TypeId::NIL);
        }
        self.new_index_info(
            key_type,
            union_type,
            is_readonly,
            Node::NIL, /*declaration*/
            &components,
        )
    }

    // Go: checker/checker.go:20177 isSymbolWithSymbolName
    pub fn is_symbol_with_symbol_name(&mut self, symbol: SymbolId) -> bool {
        if self.is_known_symbol(symbol) {
            return true;
        }
        if let Some(&decl) = self.sym(symbol).declarations.first() {
            let name = decl.name(self.ast);
            if !(name.is_some() && is_computed_property_name(self.ast, name)) {
                return false;
            }
            let t = self.check_computed_property_name(name);
            return self.is_type_assignable_to_kind(t, TypeFlags::ES_SYMBOL);
        }
        false
    }

    // Go: checker/checker.go:20188 isSymbolWithNumericName
    pub fn is_symbol_with_numeric_name(&mut self, symbol: SymbolId) -> bool {
        if is_numeric_literal_name(self.ast.names.text(&self.sym(symbol).name)) {
            return true;
        }
        if let Some(&decl) = self.sym(symbol).declarations.first() {
            let name = decl.name(self.ast);
            return name.is_some() && self.is_numeric_name(name);
        }
        false
    }

    // Go: checker/checker.go:20199 isSymbolWithComputedName
    pub fn is_symbol_with_computed_name(&self, symbol: SymbolId) -> bool {
        if let Some(&decl) = self.sym(symbol).declarations.first() {
            let name = decl.name(self.ast);
            return name.is_some() && is_computed_property_name(self.ast, name);
        }
        false
    }

    // Go: checker/checker.go:20207 isNumericName
    pub fn is_numeric_name(&mut self, name: Node) -> bool {
        match name.kind(self.ast) {
            SyntaxKind::ComputedPropertyName => return self.is_numeric_computed_name(name),
            SyntaxKind::Identifier | SyntaxKind::NumericLiteral | SyntaxKind::StringLiteral => {
                return is_numeric_literal_name(name.text(self.ast));
            }
            _ => {}
        }
        false
    }

    // Go: checker/checker.go:20217 isNumericComputedName
    pub fn is_numeric_computed_name(&mut self, name: Node) -> bool {
        // It seems odd to consider an expression of type Any to result in a numeric name,
        // but this behavior is consistent with checkIndexedAccess
        let t = self.check_computed_property_name(name);
        self.is_type_assignable_to_kind(t, TypeFlags::NUMBER_LIKE)
    }

    // Go: checker/checker.go:20223 isValidIndexKeyType
    pub fn is_valid_index_key_type(&mut self, t: TypeId) -> bool {
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::STRING | TypeFlags::NUMBER | TypeFlags::ES_SYMBOL)
        {
            return true;
        }
        if self.is_pattern_literal_type(t) {
            return true;
        }
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) && !self.is_generic_type(t) {
            let types = self.ty(t).types_list();
            return types.iter().any(|&t| self.is_valid_index_key_type(t));
        }
        false
    }

    // Go: checker/checker.go:20229 findIndexInfo
    // PORT: Go has both a package-level `findIndexInfo` (checker.go:19594,
    // ported elsewhere as `Checker::find_index_info`) and this `*Checker`
    // method with the same body. Both would be `find_index_info`, so this
    // method gets a `_method` suffix.
    pub fn find_index_info_method(
        &self,
        index_infos: &[IndexInfoId],
        key_type: TypeId,
    ) -> IndexInfoId {
        for &info in index_infos {
            if self.index_info(info).key_type == key_type {
                return info;
            }
        }
        IndexInfoId::NIL
    }

    // Go: checker/checker.go:20238 getIndexSymbol
    pub fn get_index_symbol(&mut self, symbol: SymbolId) -> SymbolId {
        let members = self.get_members_of_symbol(symbol);
        self.symbols.get(members, &Name::INTERNAL_INDEX)
    }

    // Go: checker/checker.go:21086 resolveAnonymousTypeMembers
    pub fn resolve_anonymous_type_members(&mut self, t: TypeId) {
        let (d_target, d_mapper) = {
            let d = self.ty(t).as_object_type();
            (d.target, d.mapper)
        };
        if d_target.is_some() {
            self.set_structured_type_members(t, SymbolTable::NIL, &[], &[], &[]);
            let properties = self.get_properties_of_object_type(d_target);
            let members = self.create_instantiated_symbol_table(&properties, d_mapper);
            let call_signatures =
                self.instantiate_signatures_of_type(d_target, SignatureKind::CALL, d_mapper);
            let construct_signatures =
                self.instantiate_signatures_of_type(d_target, SignatureKind::CONSTRUCT, d_mapper);
            let target_index_infos = self.get_index_infos_of_type(d_target);
            let index_infos = self.instantiate_index_infos(&target_index_infos, d_mapper);
            self.set_structured_type_members(
                t,
                members,
                &call_signatures,
                &construct_signatures,
                &index_infos,
            );
            return;
        }
        let t_symbol = self.ty(t).symbol;
        let symbol = self.get_merged_symbol(t_symbol);
        if self.sym(symbol).flags.intersects(SymbolFlags::TYPE_LITERAL) {
            self.set_structured_type_members(t, SymbolTable::NIL, &[], &[], &[]);
            let members = self.get_members_of_symbol(symbol);
            let call_symbol = self.symbols.get(members, &Name::INTERNAL_CALL);
            let call_signatures = self.get_signatures_of_symbol(call_symbol);
            let new_symbol = self.symbols.get(members, &Name::INTERNAL_NEW);
            let construct_signatures = self.get_signatures_of_symbol(new_symbol);
            let index_infos = self.get_index_infos_of_symbol(symbol);
            self.set_structured_type_members(
                t,
                members,
                &call_signatures,
                &construct_signatures,
                &index_infos,
            );
            return;
        }
        // Combinations of function, class, enum and module
        let mut members = self.get_exports_of_symbol(symbol);
        let mut index_infos: Vec<IndexInfoId> = Vec::new();
        if symbol == self.global_this_symbol {
            let vars_only = self.symbols.new_table();
            for p in self.symbols.values(members) {
                let (p_flags, p_name, p_declarations) = {
                    let ps = self.sym(p);
                    (ps.flags, ps.name.clone(), ps.declarations.clone())
                };
                if !p_flags.intersects(SymbolFlags::BLOCK_SCOPED)
                    && !(p_flags.intersects(SymbolFlags::VALUE_MODULE)
                        && !p_declarations.is_empty()
                        && p_declarations
                            .iter()
                            .all(|&d| is_ambient_module(self.ast, d)))
                {
                    self.symbols.set(vars_only, &p_name, p);
                }
            }
            members = vars_only;
        }
        let mut base_constructor_index_info = IndexInfoId::NIL;
        self.set_structured_type_members(t, members, &[], &[], &[]);
        if self.sym(symbol).flags.intersects(SymbolFlags::CLASS) {
            let class_type = self.get_declared_type_of_class_or_interface(symbol);
            let base_constructor_type = self.get_base_constructor_type_of_class(class_type);
            if self
                .ty(base_constructor_type)
                .flags
                .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION | TypeFlags::TYPE_VARIABLE)
            {
                // PORT: Go `maps.Clone(members)` (nil stays nil).
                members = self.symbols.clone_table(members);
                let base_properties = self.get_properties_of_type(base_constructor_type);
                self.add_inherited_members(members, &base_properties);
                self.set_structured_type_members(t, members, &[], &[], &[]);
            } else if base_constructor_type == self.any_type {
                base_constructor_index_info = self.any_base_type_index_info;
            }
        }
        let index_symbol = self.symbols.get(members, &Name::INTERNAL_INDEX);
        if index_symbol.is_some() {
            let sibling_symbols = self.symbols.values(members);
            index_infos = self.get_index_infos_of_index_symbol(index_symbol, &sibling_symbols);
        } else {
            if base_constructor_index_info.is_some() {
                index_infos.push(base_constructor_index_info);
            }
            if self.sym(symbol).flags.intersects(SymbolFlags::ENUM) {
                let declared_type = self.get_declared_type_of_symbol(symbol);
                let is_enum = self.ty(declared_type).flags.intersects(TypeFlags::ENUM) || {
                    let properties = self.ty(t).as_object_type().structured.properties.clone();
                    properties.iter().any(|&prop| {
                        let prop_type = self.get_type_of_symbol(prop);
                        self.ty(prop_type).flags.intersects(TypeFlags::NUMBER_LIKE)
                    })
                };
                if is_enum {
                    index_infos.push(self.enum_number_index_info);
                }
            }
        }
        {
            let d = &mut self.ty_mut(t).as_object_type_mut().structured;
            let (signatures, call_signature_count) =
                (d.signatures_list(), d.call_signature_count());
            d.set_signatures(signatures, call_signature_count, index_infos.into());
        }
        // We resolve the members before computing the signatures because a signature may use
        // typeof with a qualified name expression that circularly references the type we are
        // in the process of resolving (see issue #6072). The temporarily empty signature list
        // will never be observed because a qualified name can't reference signatures.
        if self
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::FUNCTION | SymbolFlags::METHOD)
        {
            let signatures = self.get_signatures_of_symbol(symbol);
            let d = &mut self.ty_mut(t).as_object_type_mut().structured;
            let call_signature_count = signatures.len() as i32;
            let index_infos = d.index_infos_list();
            d.set_signatures(signatures.into(), call_signature_count, index_infos);
        }
        // And likewise for construct signatures for classes
        if self.sym(symbol).flags.intersects(SymbolFlags::CLASS) {
            let class_type = self.get_declared_type_of_class_or_interface(symbol);
            let symbol_members = self.sym(symbol).members;
            let constructor_symbol = self
                .symbols
                .get(symbol_members, &Name::INTERNAL_CONSTRUCTOR);
            let mut construct_signatures = self.get_signatures_of_symbol(constructor_symbol);
            if construct_signatures.is_empty() {
                construct_signatures = self.get_default_construct_signatures(class_type);
            }
            let d = &mut self.ty_mut(t).as_object_type_mut().structured;
            let mut signatures = d.signatures().to_vec();
            signatures.extend(construct_signatures);
            let (call_signature_count, index_infos) =
                (d.call_signature_count(), d.index_infos_list());
            d.set_signatures(signatures.into(), call_signature_count, index_infos);
        }
    }
    // Go: checker/checker.go:21298 getDefaultConstructSignatures
    pub fn get_default_construct_signatures(&mut self, class_type: TypeId) -> Vec<SignatureId> {
        let base_constructor_type = self.get_base_constructor_type_of_class(class_type);
        let base_signatures =
            self.get_signatures_of_type(base_constructor_type, SignatureKind::CONSTRUCT);
        let class_symbol = self.ty(class_type).symbol;
        let declaration =
            get_class_like_declaration_of_symbol(self.ast, &self.symbols, class_symbol);
        let is_abstract = declaration.is_some()
            && has_syntactic_modifier(self.ast, declaration, ModifierFlags::ABSTRACT);
        if base_signatures.is_empty() {
            let flags = if is_abstract {
                SignatureFlags::CONSTRUCT | SignatureFlags::ABSTRACT
            } else {
                SignatureFlags::CONSTRUCT
            };
            let local_type_parameters = self
                .ty(class_type)
                .as_interface_type()
                .local_type_parameters()
                .to_vec();
            let sig = self.new_signature(
                flags,
                Node::NIL,
                &local_type_parameters,
                SymbolId::NIL,
                &[],
                class_type,
                TypePredicateId::NIL,
                0,
            );
            let origin = self.class_type_parameters_origin(class_type);
            self.sig_mut(sig).type_parameters_origin = origin;
            return vec![sig];
        }
        let base_type_node = self.get_base_type_node_of_class(class_type);
        let type_arguments = self.get_type_arguments_from_node(base_type_node);
        let type_arg_count = type_arguments.len() as i32;
        let mut result: Vec<SignatureId> = Vec::new();
        for base_sig in base_signatures {
            let base_sig_type_parameters = self.sig(base_sig).type_parameters.clone();
            let min_type_argument_count =
                self.get_min_type_argument_count(&base_sig_type_parameters);
            let type_param_count = base_sig_type_parameters.len() as i32;
            if type_arg_count >= min_type_argument_count && type_arg_count <= type_param_count {
                let sig = if type_param_count != 0 {
                    let filled = self.fill_missing_type_arguments(
                        &type_arguments,
                        &base_sig_type_parameters,
                        min_type_argument_count,
                    );
                    self.create_signature_instantiation(base_sig, &filled)
                } else {
                    self.clone_signature(base_sig)
                };
                let local_type_parameters = self
                    .ty(class_type)
                    .as_interface_type()
                    .local_type_parameters()
                    .to_vec();
                let origin = self.class_type_parameters_origin(class_type);
                let s = self.sig_mut(sig);
                s.type_parameters = local_type_parameters;
                s.type_parameters_origin = origin;
                s.resolved_return_type = class_type;
                if is_abstract {
                    s.flags |= SignatureFlags::ABSTRACT;
                } else {
                    s.flags = s.flags.without(SignatureFlags::ABSTRACT);
                }
                result.push(sig);
            }
        }
        result
    }

    /// `get_property_name_from_type` as an interned `Name`. String literal
    /// and unique symbol names are interned from the type with no `String`.
    ///
    /// PORT: a string or number literal type keeps its name after the first
    /// call, so each mapped member does not intern the text again or format
    /// the number again. The literal value never changes.
    pub fn get_property_name_from_type_as_name(&self, t: TypeId) -> Name {
        let ty = self.ty(t);
        if ty
            .flags
            .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL)
        {
            let literal = ty.as_literal_type();
            return literal
                .property_name
                .get_or_init(|| match literal.value.as_ref() {
                    Some(LiteralValue::String(s))
                        if ty.flags.intersects(TypeFlags::STRING_LITERAL) =>
                    {
                        self.ast.names.intern(s.as_str())
                    }
                    _ => self.ast.names.intern(&self.get_property_name_from_type(t)),
                })
                .clone();
        }
        if ty.flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL) {
            return self
                .ast
                .names
                .intern(ty.as_unique_es_symbol_type().name.as_str());
        }
        self.ast
            .names
            .intern(self.get_property_name_from_type(t).as_str())
    }

    // Go: checker/checker.go:21335 resolveMappedTypeMembers
    pub fn resolve_mapped_type_members(&mut self, t: TypeId) {
        let members = self.symbols.new_table();
        let mut index_infos: Vec<IndexInfoId> = Vec::new();
        // Resolve upfront such that recursive references see an empty object type.
        self.set_structured_type_members(t, SymbolTable::NIL, &[], &[], &[]);
        // In { [P in K]: T }, we refer to P as the type parameter type, K as the constraint type,
        // and T as the template type.
        let type_parameter = self.get_type_parameter_from_mapped_type(t);
        let constraint_type = self.get_constraint_type_from_mapped_type(t);
        let mapped_type = {
            let target = self.ty(t).as_mapped_type().object.target;
            if target.is_some() { target } else { t }
        };
        let name_type = self.get_name_type_from_mapped_type(mapped_type);
        let should_link_prop_declarations =
            self.get_mapped_type_name_type_kind(mapped_type) != MappedTypeNameTypeKind::REMAPPING;
        let template_type = self.get_template_type_from_mapped_type(mapped_type);
        let modifiers_type_raw = self.get_modifiers_type_from_mapped_type(t);
        let modifiers_type = self.get_apparent_type(modifiers_type_raw);
        // The 'T' in 'keyof T'
        let template_modifiers = self.get_mapped_type_modifiers(t);
        let include = TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE;
        {
            // PORT: Go closure `addMemberForKeyTypeWorker`. It writes `members` (a
            // table handle) and `indexInfos` (captured by `&mut`).
            let mut add_member_for_key_type_worker =
                |c: &mut Checker, key_type: TypeId, prop_name_type: TypeId| {
                    // If the current iteration type constituent is a string literal type, create a property.
                    // Otherwise, for type string create a string index signature.
                    if c.is_type_usable_as_property_name(prop_name_type) {
                        let prop_name = c.get_property_name_from_type_as_name(prop_name_type);
                        // String enum members from separate enums with identical values
                        // are distinct types with the same property name. Make the resulting
                        // property symbol's name type be the union of those enum member types.
                        let existing_prop = c.symbols.get(members, &prop_name);
                        if existing_prop.is_some() {
                            let existing_name_type = c
                                .value_symbol_links
                                .get_by_id(&c.symbols, existing_prop)
                                .name_type;
                            let name_type_union =
                                c.get_union_type(&[existing_name_type, prop_name_type]);
                            c.value_symbol_links
                                .get_by_id(&c.symbols, existing_prop)
                                .name_type = name_type_union;
                            let existing_key_type =
                                c.mapped_symbol_links.get(existing_prop).key_type;
                            let key_type_union = c.get_union_type(&[existing_key_type, key_type]);
                            c.mapped_symbol_links.get(existing_prop).key_type = key_type_union;
                        } else {
                            let mut modifiers_prop = SymbolId::NIL;
                            if c.is_type_usable_as_property_name(key_type) {
                                let key_name = c.get_property_name_from_type_as_name(key_type);
                                modifiers_prop = c.get_property_of_type(modifiers_type, &key_name);
                            }
                            let is_optional = template_modifiers
                                .intersects(MappedTypeModifiers::INCLUDE_OPTIONAL)
                                || !template_modifiers
                                    .intersects(MappedTypeModifiers::EXCLUDE_OPTIONAL)
                                    && modifiers_prop.is_some()
                                    && c.sym(modifiers_prop)
                                        .flags
                                        .intersects(SymbolFlags::OPTIONAL);
                            let is_readonly = template_modifiers
                                .intersects(MappedTypeModifiers::INCLUDE_READONLY)
                                || !template_modifiers
                                    .intersects(MappedTypeModifiers::EXCLUDE_READONLY)
                                    && modifiers_prop.is_some()
                                    && c.is_readonly_symbol(modifiers_prop);
                            let strip_optional = c.strict_null_checks
                                && !is_optional
                                && modifiers_prop.is_some()
                                && c.sym(modifiers_prop)
                                    .flags
                                    .intersects(SymbolFlags::OPTIONAL);
                            let mut late_flag = CheckFlags::NONE;
                            if modifiers_prop.is_some() {
                                late_flag = c.sym(modifiers_prop).check_flags & CheckFlags::LATE;
                            }
                            let prop = c.new_symbol(
                                SymbolFlags::PROPERTY
                                    | if is_optional {
                                        SymbolFlags::OPTIONAL
                                    } else {
                                        SymbolFlags::NONE
                                    },
                                // PERF: the `Name`, not its text, so the name
                                // is not interned a second time.
                                prop_name.clone(),
                            );
                            c.sym_mut(prop).check_flags = late_flag
                                | CheckFlags::MAPPED
                                | if is_readonly {
                                    CheckFlags::READONLY
                                } else {
                                    CheckFlags::NONE
                                }
                                | if strip_optional {
                                    CheckFlags::STRIP_OPTIONAL
                                } else {
                                    CheckFlags::NONE
                                };
                            // PERF: Go `Get` and then sets the fields. `prop`
                            // is new, so each record is added once with its
                            // fields set. A nil `modifiers_prop` is the
                            // default (nil) origin.
                            c.value_symbol_links.insert_new_by_id(
                                &c.symbols,
                                prop,
                                ValueSymbolLinks {
                                    containing_type: t,
                                    name_type: prop_name_type,
                                    ..ValueSymbolLinks::default()
                                },
                            );
                            c.mapped_symbol_links.insert_new(
                                prop,
                                MappedSymbolLinks {
                                    key_type,
                                    synthetic_origin: modifiers_prop,
                                },
                            );
                            if modifiers_prop.is_some() && should_link_prop_declarations {
                                let declarations = c.sym(modifiers_prop).declarations.clone();
                                c.sym_mut(prop).declarations = declarations;
                            }
                            c.symbols.set(members, &prop_name, prop);
                        }
                    } else if c.is_valid_index_key_type(prop_name_type)
                        || c.ty(prop_name_type)
                            .flags
                            .intersects(TypeFlags::ANY | TypeFlags::ENUM)
                    {
                        let mut index_key_type = prop_name_type;
                        let prop_name_flags = c.ty(prop_name_type).flags;
                        if prop_name_flags.intersects(TypeFlags::ANY | TypeFlags::STRING) {
                            index_key_type = c.string_type;
                        } else if prop_name_flags.intersects(TypeFlags::NUMBER | TypeFlags::ENUM) {
                            index_key_type = c.number_type;
                        }
                        let t_mapper = c.ty(t).as_mapped_type().object.mapper;
                        let prop_mapper = c.append_type_mapping(t_mapper, type_parameter, key_type);
                        let prop_type = c.instantiate_type(template_type, prop_mapper);
                        let modifiers_index_info =
                            c.get_applicable_index_info(modifiers_type, prop_name_type);
                        let is_readonly = template_modifiers
                            .intersects(MappedTypeModifiers::INCLUDE_READONLY)
                            || !template_modifiers
                                .intersects(MappedTypeModifiers::EXCLUDE_READONLY)
                                && modifiers_index_info.is_some()
                                && c.index_info(modifiers_index_info).is_readonly;
                        let index_info = c.new_index_info(
                            index_key_type,
                            prop_type,
                            is_readonly,
                            Node::NIL,
                            &[],
                        );
                        let current = std::mem::take(&mut index_infos);
                        index_infos = c.append_index_info(current, index_info, true /*union*/);
                    }
                };
            let mut add_member_for_key_type = |c: &mut Checker, key_type: TypeId| {
                let mut prop_name_type = key_type;
                if name_type.is_some() {
                    let t_mapper = c.ty(t).as_mapped_type().object.mapper;
                    let name_mapper = c.append_type_mapping(t_mapper, type_parameter, key_type);
                    prop_name_type = c.instantiate_type(name_type, name_mapper);
                }
                c.for_each_type(prop_name_type, &mut |c: &mut Checker, u: TypeId| {
                    add_member_for_key_type_worker(c, key_type, u);
                });
            };
            if self.is_mapped_type_with_keyof_constraint_declaration(t) {
                // We have a { [P in keyof T]: X }
                self.for_each_mapped_type_property_key_type_and_index_signature_key_type(
                    modifiers_type,
                    include,
                    false, /*stringsOnly*/
                    &mut add_member_for_key_type,
                );
            } else {
                let lower_bound = self.get_lower_bound_of_key_type(constraint_type);
                self.for_each_type(lower_bound, &mut add_member_for_key_type);
            }
        }
        self.set_structured_type_members(t, members, &[], &[], &index_infos);
    }

    // Go: checker/checker.go:21425 getTypeOfMappedSymbol
    pub fn get_type_of_mapped_symbol(&mut self, symbol: SymbolId) -> TypeId {
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
            .is_nil()
        {
            let mapped_type = self
                .value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .containing_type;
            let pushed = self.push_type_resolution(
                TypeSystemEntity::Symbol(symbol),
                TypeSystemPropertyName::TYPE,
            );
            if mapped_type.is_nil() {
                // Go reads `mappedType.AsMappedType()` on both branches: a
                // symbol of another checker has no links here.
                // Go loads `t.kind` in the `castType` of `AsMappedType` (offset 0xc): addr=0xc
                // (types.go:821, checker.go:21430 and :21433).
                crate::core::go_nil_dereference_at(0xc);
            }
            if !pushed {
                self.ty_mut(mapped_type).as_mapped_type_mut().contains_error = true;
                return self.error_type;
            }
            let mapped_type_target = self.ty(mapped_type).as_mapped_type().object.target;
            let template_type =
                self.get_template_type_from_mapped_type(if mapped_type_target.is_some() {
                    mapped_type_target
                } else {
                    mapped_type
                });
            let mapped_type_mapper = self.ty(mapped_type).as_mapped_type().object.mapper;
            let type_parameter = self.get_type_parameter_from_mapped_type(mapped_type);
            let key_type = self.mapped_symbol_links.get(symbol).key_type;
            let mapper = self.append_type_mapping(mapped_type_mapper, type_parameter, key_type);
            let mut prop_type = self.instantiate_type(template_type, mapper);
            // When creating an optional property in strictNullChecks mode, if 'undefined' isn't assignable to the
            // type, we include 'undefined' in the type. Similarly, when creating a non-optional property in strictNullChecks
            // mode, if the underlying property is optional we remove 'undefined' from the type.
            if self.strict_null_checks
                && self.sym(symbol).flags.intersects(SymbolFlags::OPTIONAL)
                && !self.maybe_type_of_kind(prop_type, TypeFlags::UNDEFINED | TypeFlags::VOID)
            {
                prop_type = self.get_optional_type(prop_type, true /*isProperty*/);
            } else if self
                .sym(symbol)
                .check_flags
                .intersects(CheckFlags::STRIP_OPTIONAL)
            {
                prop_type = self.remove_missing_or_undefined_type(prop_type);
            }
            if self.pop_type_resolution() {
                let links = self.value_symbol_links.get_by_id(&self.symbols, symbol);
                if links.resolved_type.is_nil() {
                    links.resolved_type = prop_type;
                }
            } else {
                let error_type = self.error_type;
                let links = self.value_symbol_links.get_by_id(&self.symbols, symbol);
                if links.resolved_type.is_nil() {
                    links.resolved_type = error_type;
                }
                let current_node = self.current_node;
                let symbol_string = self.symbol_to_string(symbol);
                let type_string = self.type_to_string(mapped_type);
                self.error(
                    current_node,
                    diag::Type_of_property_0_circularly_references_itself_in_mapped_type_1,
                    args![symbol_string, type_string],
                );
            }
        }
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
    }

    // Return the lower bound of the key type in a mapped type. Intuitively, the lower
    // bound includes those keys that are known to always be present, for example because
    // because of constraints on type parameters (e.g. 'keyof T' for a constrained T).
    // Go: checker/checker.go:21462 getLowerBoundOfKeyType
    pub fn get_lower_bound_of_key_type(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::INDEX) {
            let index_target = self.ty(t).as_index_type().target;
            let t = self.get_apparent_type(index_target);
            if self.is_generic_tuple_type(t) {
                return self.get_known_keys_of_tuple_type(t);
            }
            return self.get_index_type(t);
        } else if flags.intersects(TypeFlags::CONDITIONAL) {
            let (is_distributive, root_check_type) = {
                let root = self.ty(t).as_conditional_type().root.borrow();
                (root.is_distributive, root.check_type)
            };
            if is_distributive {
                let check_type = self.ty(t).as_conditional_type().check_type;
                let constraint = self.get_lower_bound_of_key_type(check_type);
                if constraint != check_type {
                    let t_mapper = self.ty(t).as_conditional_type().mapper;
                    let mapper = self.prepend_type_mapping(root_check_type, constraint, t_mapper);
                    return self.get_conditional_type_instantiation(
                        t, mapper, false, /*forConstraint*/
                        None,
                    );
                }
            }
            return t;
        } else if flags.intersects(TypeFlags::UNION) {
            return self.map_type_ex(
                t,
                &mut |c: &mut Checker, t: TypeId| c.get_lower_bound_of_key_type(t),
                true, /*noReductions*/
            );
        } else if flags.intersects(TypeFlags::INTERSECTION) {
            // Similarly to getTypeFromIntersectionTypeNode, we preserve the special string & {}, number & {},
            // and bigint & {} intersections that are used to prevent subtype reduction in union types.
            let types = self.ty(t).types_list();
            if types.len() == 2
                && self
                    .ty(types[0])
                    .flags
                    .intersects(TypeFlags::STRING | TypeFlags::NUMBER | TypeFlags::BIG_INT)
                && types[1] == self.empty_type_literal_type
            {
                return t;
            }
            let mapped: Vec<TypeId> = types
                .iter()
                .map(|&u| self.get_lower_bound_of_key_type(u))
                .collect();
            return self.get_intersection_type(&mapped);
        }
        t
    }

    // Go: checker/checker.go:21493 resolveUnionTypeMembers
    pub fn resolve_union_type_members(&mut self, t: TypeId) {
        // The members and properties collections are empty for union types. To get all properties of a union
        // type use getPropertiesOfType (only the language service uses this).
        let types = self.ty(t).types_list();
        let call_signature_lists: Vec<Vec<SignatureId>> = types
            .iter()
            .map(|&u| {
                if u == self.global_function_type {
                    return vec![self.unknown_signature];
                }
                self.get_signatures_of_type(u, SignatureKind::CALL).to_vec()
            })
            .collect();
        let mut call_signatures = self.get_union_signatures(&call_signature_lists);
        if call_signatures.is_empty() {
            call_signatures = self.get_array_member_call_signatures(t);
        }
        let construct_signature_lists: Vec<Vec<SignatureId>> = types
            .iter()
            .map(|&u| {
                self.get_signatures_of_type(u, SignatureKind::CONSTRUCT)
                    .to_vec()
            })
            .collect();
        let construct_signatures = self.get_union_signatures(&construct_signature_lists);
        let index_infos = self.get_union_index_infos(&types);
        self.set_structured_type_members(
            t,
            SymbolTable::NIL,
            &call_signatures,
            &construct_signatures,
            &index_infos,
        );
    }

    // Go: checker/checker.go:21512 getArrayMemberCallSignatures
    pub fn get_array_member_call_signatures(&mut self, t: TypeId) -> Vec<SignatureId> {
        // Check if union is exclusively instantiations of a member of the global Array or ReadonlyArray type.
        let mut member_name = String::new();
        let types = self.ty(t).types_list();
        for (i, u) in types.into_iter().enumerate() {
            let (u_object_flags, u_symbol) = {
                let ut = self.ty(u);
                (ut.object_flags, ut.symbol)
            };
            if !u_object_flags.intersects(ObjectFlags::INSTANTIATED) || u_symbol.is_nil() || {
                let u_parent = self.sym(u_symbol).parent;
                u_parent.is_nil() || !self.is_array_or_tuple_symbol(u_parent)
            } {
                return Vec::new();
            }
            if i == 0 {
                member_name = self.ast.names.text(&self.sym(u_symbol).name).to_string();
            } else if member_name != self.ast.names.text(&self.sym(u_symbol).name) {
                return Vec::new();
            }
        }
        // Transform the type from `(A[] | B[])["member"]` to `(A | B)[]["member"]` (since we pretend array is covariant anyway).
        let array_arg = self.map_type(t, &mut |c: &mut Checker, u: TypeId| {
            let u_mapper = c.ty(u).mapper();
            let u_parent = c.sym(c.ty(u).symbol).parent;
            let array_type = if c.is_readonly_array_symbol(u_parent) {
                c.global_readonly_array_type
            } else {
                c.global_array_type
            };
            let type_parameter = c.ty(array_type).as_interface_type().type_parameters()[0];
            c.get_mapped_type(type_parameter, u_mapper)
        });
        let readonly = self.some_type(t, &mut |c: &mut Checker, u: TypeId| {
            let u_parent = c.sym(c.ty(u).symbol).parent;
            c.is_readonly_array_symbol(u_parent)
        });
        let array_type = self.create_array_type_ex(array_arg, readonly);
        let prop_type =
            self.get_type_of_property_of_type(array_type, &self.ast.names.intern(&member_name));
        self.get_signatures_of_type(prop_type, SignatureKind::CALL)
            .to_vec()
    }

    // Go: checker/checker.go:21535 isArrayOrTupleSymbol
    pub fn is_array_or_tuple_symbol(&mut self, symbol: SymbolId) -> bool {
        let global_array_symbol = self.ty(self.global_array_type).symbol;
        let global_readonly_array_symbol = self.ty(self.global_readonly_array_type).symbol;
        if symbol.is_nil() || global_array_symbol.is_nil() || global_readonly_array_symbol.is_nil()
        {
            return false;
        }
        self.get_symbol_if_same_reference(symbol, global_array_symbol)
            .is_some()
            || self
                .get_symbol_if_same_reference(symbol, global_readonly_array_symbol)
                .is_some()
    }

    // Go: checker/checker.go:21542 isReadonlyArraySymbol
    pub fn is_readonly_array_symbol(&mut self, symbol: SymbolId) -> bool {
        let global_readonly_array_symbol = self.ty(self.global_readonly_array_type).symbol;
        if symbol.is_nil() || global_readonly_array_symbol.is_nil() {
            return false;
        }
        self.get_symbol_if_same_reference(symbol, global_readonly_array_symbol)
            .is_some()
    }

    // The signatures of a union type are those signatures that are present in each of the constituent types.
    // Generic signatures must match exactly, but non-generic signatures are allowed to have extra optional
    // parameters and may differ in return types. When signatures differ in return types, the resulting return
    // type is the union of the constituent return types.
    // Go: checker/checker.go:21553 getUnionSignatures
    pub fn get_union_signatures(
        &mut self,
        signature_lists: &[Vec<SignatureId>],
    ) -> Vec<SignatureId> {
        let mut result: Vec<SignatureId> = Vec::new();
        let mut index_with_length_over_one: usize = 0;
        let mut count_length_over_one: i32 = 0;
        for i in 0..signature_lists.len() {
            if signature_lists[i].is_empty() {
                return Vec::new();
            }
            if signature_lists[i].len() > 1 {
                index_with_length_over_one = i;
                count_length_over_one += 1;
            }
            for &signature in &signature_lists[i] {
                // Only process signatures with parameter lists that aren't already in the result list
                if result.is_empty()
                    || self
                        .find_matching_signature(
                            &result, signature, false, /*partialMatch*/
                            false, /*ignoreThisTypes*/
                            true,  /*ignoreReturnTypes*/
                        )
                        .is_nil()
                {
                    // PORT: Go checks `unionSignatures != nil`. Go findMatchingSignatures
                    // never returns an empty non-nil slice, so `!is_empty()` matches.
                    let union_signatures =
                        self.find_matching_signatures(signature_lists, signature, i as i32);
                    if !union_signatures.is_empty() {
                        let mut s = signature;
                        // Union the result types when more than one signature matches
                        if union_signatures.len() > 1 {
                            let mut this_parameter = self.sig(signature).this_parameter;
                            let first_this_parameter_of_union_signatures = union_signatures
                                .iter()
                                .map(|&sig| self.sig(sig).this_parameter)
                                .find(|p| p.is_some())
                                .unwrap_or(SymbolId::NIL);
                            if first_this_parameter_of_union_signatures.is_some() {
                                let mut this_types: Vec<TypeId> = Vec::new();
                                for &sig in &union_signatures {
                                    let sig_this_parameter = self.sig(sig).this_parameter;
                                    if sig_this_parameter.is_some() {
                                        let this_type = self.get_type_of_symbol(sig_this_parameter);
                                        if this_type.is_some() {
                                            this_types.push(this_type);
                                        }
                                    }
                                }
                                let this_type = self.get_intersection_type(&this_types);
                                this_parameter = self.create_symbol_with_type(
                                    first_this_parameter_of_union_signatures,
                                    this_type,
                                );
                            }
                            s = self.create_union_signature(signature, &union_signatures);
                            self.sig_mut(s).this_parameter = this_parameter;
                        }
                        result.push(s);
                    }
                }
            }
        }
        if result.is_empty() && count_length_over_one <= 1 {
            // No sufficiently similar signature existed to subsume all the other signatures in the union - time to see if we can make a single
            // signature that handles all of them. We only do this when there are overloads in only one constituent. (Overloads are conditional in
            // nature and having overloads in multiple constituents would necessitate making a power set of signatures from the type, whose
            // ordering would be non-obvious)
            let master_list = &signature_lists[index_with_length_over_one];
            let mut results: Vec<SignatureId> = master_list.clone();
            for signatures in signature_lists {
                // PORT: Go `core.Same` compares slice identity (same backing array
                // and length). Rust lists are owned copies, so equal contents
                // stand in for identity.
                if signatures != master_list {
                    let signature = signatures[0];
                    debug_assert!(
                        signature.is_some(),
                        "getUnionSignatures bails early on empty signature lists and should not have empty lists on second pass"
                    );
                    let signature_type_parameters = self.sig(signature).type_parameters.clone();
                    if !signature_type_parameters.is_empty()
                        && results.iter().any(|&s| {
                            let s_type_parameters = self.sig(s).type_parameters.clone();
                            !s_type_parameters.is_empty()
                                && !self.compare_type_parameters_identical(
                                    &signature_type_parameters,
                                    &s_type_parameters,
                                )
                        })
                    {
                        results = Vec::new();
                    } else {
                        results = results
                            .iter()
                            .map(|&sig| {
                                self.combine_union_or_intersection_member_signatures(
                                    sig, signature, true, /*isUnion*/
                                )
                            })
                            .collect();
                    }
                    if results.is_empty() {
                        break;
                    }
                }
            }
            result = results;
        }
        result
    }

    // Go: checker/checker.go:21624 combineUnionOrIntersectionMemberSignatures
    pub fn combine_union_or_intersection_member_signatures(
        &mut self,
        left: SignatureId,
        right: SignatureId,
        is_union: bool,
    ) -> SignatureId {
        let left_type_parameters = self.sig(left).type_parameters.clone();
        let right_type_parameters = self.sig(right).type_parameters.clone();
        let (type_params, type_params_origin) = if left_type_parameters.is_empty() {
            (
                right_type_parameters.clone(),
                self.share_type_parameters_origin(right),
            )
        } else {
            (
                left_type_parameters.clone(),
                self.share_type_parameters_origin(left),
            )
        };
        let mut param_mapper = MapperId::NIL;
        if !left_type_parameters.is_empty() && !right_type_parameters.is_empty() {
            // We just use the type parameter defaults from the first signature
            param_mapper = self.new_type_mapper(&right_type_parameters, &left_type_parameters);
        }
        let mut flags = (self.sig(left).flags | self.sig(right).flags)
            & SignatureFlags::PROPAGATING_FLAGS.without(SignatureFlags::HAS_REST_PARAMETER);
        let declaration = self.sig(left).declaration;
        let params =
            self.combine_union_or_intersection_parameters(left, right, param_mapper, is_union);
        let last_param = params.last().copied().unwrap_or(SymbolId::NIL);
        if last_param.is_some()
            && self
                .sym(last_param)
                .check_flags
                .intersects(CheckFlags::REST_PARAMETER)
        {
            flags |= SignatureFlags::HAS_REST_PARAMETER;
        }
        let (left_this_parameter, right_this_parameter) = (
            self.sig(left).this_parameter,
            self.sig(right).this_parameter,
        );
        let this_param = self.combine_union_or_intersection_this_param(
            left_this_parameter,
            right_this_parameter,
            param_mapper,
            is_union,
        );
        let min_arg_count = std::cmp::max(
            self.sig(left).min_argument_count,
            self.sig(right).min_argument_count,
        );
        let result = self.new_signature(
            flags,
            declaration,
            &type_params,
            this_param,
            &params,
            TypeId::NIL,
            TypePredicateId::NIL,
            min_arg_count,
        );
        self.sig_mut(result).type_parameters_origin = type_params_origin;
        let left_composite = self.sig(left).composite.clone();
        let left_mapper = self.sig(left).mapper;
        let mut left_signatures: Vec<SignatureId> = match &left_composite {
            Some(composite) if composite.is_union => composite.signatures.clone(),
            _ => vec![left],
        };
        left_signatures.push(right);
        self.sig_mut(result).composite = Some(Rc::new(CompositeSignature {
            is_union,
            signatures: left_signatures,
        }));
        if param_mapper.is_some() {
            if left_composite
                .as_ref()
                .is_some_and(|c| c.is_union == is_union)
                && left_mapper.is_some()
            {
                let combined = self.combine_type_mappers(left_mapper, param_mapper);
                self.sig_mut(result).mapper = combined;
            } else {
                self.sig_mut(result).mapper = param_mapper;
            }
        } else if left_composite
            .as_ref()
            .is_some_and(|c| c.is_union == is_union)
        {
            self.sig_mut(result).mapper = left_mapper;
        }
        result
    }

    // Go: checker/checker.go:21663 combineUnionOrIntersectionParameters
    pub fn combine_union_or_intersection_parameters(
        &mut self,
        left: SignatureId,
        right: SignatureId,
        mapper: MapperId,
        is_union: bool,
    ) -> Vec<SymbolId> {
        let left_count = self.get_parameter_count(left);
        let right_count = self.get_parameter_count(right);
        let (longest_count, longest, shorter) = if left_count >= right_count {
            (left_count, left, right)
        } else {
            (right_count, right, left)
        };
        let either_has_effective_rest =
            self.has_effective_rest_parameter(left) || self.has_effective_rest_parameter(right);
        let needs_extra_rest_element =
            either_has_effective_rest && !self.has_effective_rest_parameter(longest);
        let mut params: Vec<SymbolId> = vec![
            SymbolId::NIL;
            (longest_count + if needs_extra_rest_element { 1 } else { 0 })
                as usize
        ];
        for i in 0..longest_count {
            let mut longest_param_type = self.try_get_type_at_position(longest, i);
            if longest == right {
                longest_param_type = self.instantiate_type(longest_param_type, mapper);
            }
            let mut shorter_param_type = {
                let pt = self.try_get_type_at_position(shorter, i);
                if pt.is_some() { pt } else { self.unknown_type }
            };
            if shorter == right {
                shorter_param_type = self.instantiate_type(shorter_param_type, mapper);
            }
            let combined_param_type = self.get_union_or_intersection_type(
                &[longest_param_type, shorter_param_type],
                !is_union,
                UnionReduction::LITERAL,
            );
            let is_rest_param =
                either_has_effective_rest && !needs_extra_rest_element && i == (longest_count - 1);
            let is_optional = i >= self.get_min_argument_count(longest)
                && i >= self.get_min_argument_count(shorter);
            let mut left_name = String::new();
            let mut right_name = String::new();
            if i < left_count {
                left_name = self.get_parameter_name_at_position(left, i);
            }
            if i < right_count {
                right_name = self.get_parameter_name_at_position(right, i);
            }
            let mut param_name = String::new();
            if left_name == right_name {
                param_name = left_name;
            } else if left_name.is_empty() {
                param_name = right_name;
            } else if right_name.is_empty() {
                param_name = left_name;
            }
            if param_name.is_empty() {
                param_name = format!("arg{i}");
            }
            let param_symbol = self.new_symbol_ex(
                SymbolFlags::FUNCTION_SCOPED_VARIABLE
                    | if is_optional && !is_rest_param {
                        SymbolFlags::OPTIONAL
                    } else {
                        SymbolFlags::NONE
                    },
                self.ast.names.intern(param_name.as_str()),
                if is_rest_param {
                    CheckFlags::REST_PARAMETER
                } else if is_optional {
                    CheckFlags::OPTIONAL_PARAMETER
                } else {
                    CheckFlags::NONE
                },
            );
            let resolved_type = if is_rest_param {
                self.create_array_type(combined_param_type)
            } else {
                combined_param_type
            };
            self.value_symbol_links
                .get_by_id(&self.symbols, param_symbol)
                .resolved_type = resolved_type;
            params[i as usize] = param_symbol;
        }
        if needs_extra_rest_element {
            let rest_param_symbol = self.new_symbol_ex(
                SymbolFlags::FUNCTION_SCOPED_VARIABLE,
                Name::ARGS,
                CheckFlags::REST_PARAMETER,
            );
            // Go `links := c.valueSymbolLinks.Get(restParamSymbol)` gives the id here.
            self.value_symbol_links
                .get_by_id(&self.symbols, rest_param_symbol);
            let type_at_position = self.get_type_at_position(shorter, longest_count);
            let mut resolved_type = self.create_array_type(type_at_position);
            self.value_symbol_links
                .get_by_id(&self.symbols, rest_param_symbol)
                .resolved_type = resolved_type;
            if shorter == right {
                resolved_type = self.instantiate_type(resolved_type, mapper);
                self.value_symbol_links
                    .get_by_id(&self.symbols, rest_param_symbol)
                    .resolved_type = resolved_type;
            }
            params[longest_count as usize] = rest_param_symbol;
        }
        params
    }

    // Go: checker/checker.go:21729 combineUnionOrIntersectionThisParam
    pub fn combine_union_or_intersection_this_param(
        &mut self,
        left: SymbolId,
        right: SymbolId,
        mapper: MapperId,
        is_union: bool,
    ) -> SymbolId {
        if left.is_nil() {
            return right;
        }
        if right.is_nil() {
            return left;
        }
        // A signature `this` type might be a read or a write position... It's very possible that it should be invariant
        // and we should refuse to merge signatures if there are `this` types and they do not match. However, so as to be
        // permissive when calling, for now, we'll intersect the `this` types just like we do for param types in union signatures.
        let left_type = self.get_type_of_symbol(left);
        let right_type = self.get_type_of_symbol(right);
        let right_instantiated = self.instantiate_type(right_type, mapper);
        let this_type = self.get_union_or_intersection_type(
            &[left_type, right_instantiated],
            !is_union,
            UnionReduction::LITERAL,
        );
        self.create_symbol_with_type(left, this_type)
    }

    // Go: checker/checker.go:21743 resolveIntersectionTypeMembers
    pub fn resolve_intersection_type_members(&mut self, t: TypeId) {
        // The members and properties collections are empty for intersection types. To get all properties of an
        // intersection type use getPropertiesOfType (only the language service uses this).
        let mut call_signatures: Vec<SignatureId> = Vec::new();
        let mut construct_signatures: Vec<SignatureId> = Vec::new();
        let mut index_infos: Vec<IndexInfoId> = Vec::new();
        let types = self.ty(t).types_list();
        let (mixin_flags, mixin_count) = self.find_mixins(&types);
        for (i, &u) in types.iter().enumerate() {
            // When an intersection type contains mixin constructor types, the construct signatures from
            // those types are discarded and their return types are mixed into the return types of all
            // other construct signatures in the intersection type. For example, the intersection type
            // '{ new(...args: any[]) => A } & { new(s: string) => B }' has a single construct signature
            // 'new(s: string) => A & B'.
            if !mixin_flags[i] {
                let mut signatures = self
                    .get_signatures_of_type(u, SignatureKind::CONSTRUCT)
                    .to_vec();
                if !signatures.is_empty() && mixin_count > 0 {
                    signatures = signatures
                        .iter()
                        .map(|&s| {
                            let clone = self.clone_signature(s);
                            let return_type = self.get_return_type_of_signature(s);
                            let mixed = self.include_mixin_type(
                                return_type,
                                &types,
                                &mixin_flags,
                                i as i32,
                            );
                            self.sig_mut(clone).resolved_return_type = mixed;
                            clone
                        })
                        .collect();
                }
                construct_signatures = self.append_signatures(construct_signatures, &signatures);
            }
            let call = self.get_signatures_of_type(u, SignatureKind::CALL);
            call_signatures = self.append_signatures(call_signatures, &call);
            for info in self.get_index_infos_of_type(u) {
                index_infos = self.append_index_info(index_infos, info, false /*union*/);
            }
        }
        self.set_structured_type_members(
            t,
            SymbolTable::NIL,
            &call_signatures,
            &construct_signatures,
            &index_infos,
        );
    }

    // Go: checker/checker.go:21776 appendSignatures
    pub fn append_signatures(
        &mut self,
        signatures: Vec<SignatureId>,
        new_signatures: &[SignatureId],
    ) -> Vec<SignatureId> {
        let mut signatures = signatures;
        for &sig in new_signatures {
            let should_append = signatures.is_empty()
                || signatures.clone().into_iter().all(|s| {
                    self.compare_signatures_identical(
                        s,
                        sig,
                        false, /*partialMatch*/
                        false, /*ignoreThisTypes*/
                        false, /*ignoreReturnTypes*/
                        &mut |c: &mut Checker, s: TypeId, t: TypeId| {
                            c.compare_types_identical(s, t)
                        },
                    ) == Ternary::FALSE
                });
            if should_append {
                signatures.push(sig);
            }
        }
        signatures
    }

    // Go: checker/checker.go:21787 appendIndexInfo
    pub fn append_index_info(
        &mut self,
        index_infos: Vec<IndexInfoId>,
        new_info: IndexInfoId,
        union: bool,
    ) -> Vec<IndexInfoId> {
        let mut index_infos = index_infos;
        let (new_key_type, new_value_type, new_is_readonly) = {
            let n = self.index_info(new_info);
            (n.key_type, n.value_type, n.is_readonly)
        };
        for i in 0..index_infos.len() {
            let info = index_infos[i];
            let (key_type, value_type, is_readonly) = {
                let n = self.index_info(info);
                (n.key_type, n.value_type, n.is_readonly)
            };
            if key_type == new_key_type {
                let result_value_type;
                let result_is_readonly;
                if union {
                    result_value_type = self.get_union_type(&[value_type, new_value_type]);
                    result_is_readonly = is_readonly || new_is_readonly;
                } else {
                    result_value_type = self.get_intersection_type(&[value_type, new_value_type]);
                    result_is_readonly = is_readonly && new_is_readonly;
                }
                index_infos[i] = self.new_index_info(
                    key_type,
                    result_value_type,
                    result_is_readonly,
                    Node::NIL,
                    &[],
                );
                return index_infos;
            }
        }
        index_infos.push(new_info);
        index_infos
    }
    // Go: checker/checker.go:21806 findMixins
    pub fn find_mixins(&mut self, types: &[TypeId]) -> (Vec<bool>, i32) {
        let mut mixin_flags: Vec<bool> = Vec::with_capacity(types.len());
        for &t in types {
            mixin_flags.push(self.is_mixin_constructor_type(t));
        }
        let mut constructor_type_count: i32 = 0;
        let mut mixin_count: i32 = 0;
        let mut first_mixin_index: i32 = -1;
        for (i, &t) in types.iter().enumerate() {
            if !self
                .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
                .is_empty()
            {
                constructor_type_count += 1;
            }
            if mixin_flags[i] {
                if first_mixin_index < 0 {
                    first_mixin_index = i as i32;
                }
                mixin_count += 1;
            }
        }
        if constructor_type_count > 0 && constructor_type_count == mixin_count {
            mixin_flags[first_mixin_index as usize] = false;
            mixin_count -= 1;
        }
        (mixin_flags, mixin_count)
    }

    // Go: checker/checker.go:21828 includeMixinType
    pub fn include_mixin_type(
        &mut self,
        t: TypeId,
        types: &[TypeId],
        mixin_flags: &[bool],
        index: i32,
    ) -> TypeId {
        let mut mixed_types: Vec<TypeId> = Vec::new();
        for i in 0..types.len() {
            if i as i32 == index {
                mixed_types.push(t);
            } else if mixin_flags[i] {
                let sig = self.get_signatures_of_type(types[i], SignatureKind::CONSTRUCT)[0];
                let ret = self.get_return_type_of_signature(sig);
                mixed_types.push(ret);
            }
        }
        self.get_intersection_type(&mixed_types)
    }
}
