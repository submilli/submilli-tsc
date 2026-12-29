//! Object literals: spreads, property assignments, computed names and the object
//! type they build.

use crate::prelude::*;

// PORT: Go `checkObjectLiteral` builds its result with a closure
// (`createObjectLiteralType`) that reads these locals by reference. The
// locals live in this struct so the closure can become a method.
struct ObjectLiteralBuildState {
    node: Node,
    in_destructuring_pattern: bool,
    properties_table: SymbolTable,
    properties_array: Vec<SymbolId>,
    object_flags: ObjectFlags,
    pattern_with_computed_properties: bool,
    has_computed_string_property: bool,
    has_computed_number_property: bool,
    has_computed_symbol_property: bool,
    offset: usize,
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:13385 checkObjectLiteral
    pub fn check_object_literal(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        let node_symbol = node.symbol(self.ast);
        self.check_node_deferred(node);
        let in_destructuring_pattern = is_assignment_target(self.ast, node);
        // Grammar checking
        self.check_grammar_object_literal_expression(node, in_destructuring_pattern);
        let mut all_properties_table = SymbolTable::NIL;
        if self.strict_null_checks {
            all_properties_table = self.symbols.new_table();
        }
        let properties_table = self.symbols.new_table();
        let mut spread = self.empty_object_type;
        self.push_cached_contextual_type(node);
        let contextual_type = self.get_apparent_type_of_contextual_type(node, ContextFlags::NONE);
        let mut contextual_type_has_pattern = false;
        if contextual_type.is_some() {
            let pattern = self
                .pattern_for_type
                .get(&contextual_type)
                .copied()
                .unwrap_or_default();
            if pattern.is_some()
                && (is_object_binding_pattern(self.ast, pattern)
                    || is_object_literal_expression(self.ast, pattern))
            {
                contextual_type_has_pattern = true;
            }
        }
        let in_const_context = self.is_const_context(node);
        let check_flags = if in_const_context {
            CheckFlags::READONLY
        } else {
            CheckFlags::NONE
        };
        let mut st = ObjectLiteralBuildState {
            node,
            in_destructuring_pattern,
            properties_table,
            properties_array: Vec::new(),
            object_flags: ObjectFlags::FRESH_LITERAL,
            pattern_with_computed_properties: false,
            has_computed_string_property: false,
            has_computed_number_property: false,
            has_computed_symbol_property: false,
            offset: 0,
        };
        // Spreads may cause an early bail; ensure computed names are always checked (this is cached)
        // As otherwise they may not be checked until exports for the type at this position are retrieved,
        // which may never occur.
        let properties = node.properties(self.ast);
        for elem in properties {
            if elem.name(self.ast).is_some()
                && is_computed_property_name(self.ast, elem.name(self.ast))
            {
                self.check_computed_property_name(elem.name(self.ast));
            }
        }
        for member_decl in properties {
            let mut member = self.get_symbol_of_declaration(member_decl);
            let mut computed_name_type = TypeId::NIL;
            if member_decl.name(self.ast).is_some()
                && member_decl.name(self.ast).kind(self.ast) == SyntaxKind::ComputedPropertyName
            {
                computed_name_type = self.check_computed_property_name(member_decl.name(self.ast));
            }
            if is_property_assignment(self.ast, member_decl)
                || is_shorthand_property_assignment(self.ast, member_decl)
                || is_object_literal_method(self.ast, member_decl)
            {
                let t = match member_decl.kind(self.ast) {
                    SyntaxKind::PropertyAssignment => {
                        self.check_property_assignment(member_decl, check_mode)
                    }
                    SyntaxKind::ShorthandPropertyAssignment => self
                        .check_shorthand_property_assignment(
                            member_decl,
                            in_destructuring_pattern,
                            check_mode,
                        ),
                    _ => self.check_object_literal_method(member_decl, check_mode),
                };
                st.object_flags |= self.ty(t).object_flags & ObjectFlags::PROPAGATING_FLAGS;
                let mut name_type = TypeId::NIL;
                if computed_name_type.is_some()
                    && self.is_type_usable_as_property_name(computed_name_type)
                {
                    name_type = computed_name_type;
                }
                let member_flags = self.sym(member).flags;
                let prop = if name_type.is_some() {
                    let name = self.get_property_name_from_type(name_type);
                    self.new_symbol_ex(
                        SymbolFlags::PROPERTY | member_flags,
                        self.ast.names.intern(&name),
                        check_flags | CheckFlags::LATE,
                    )
                } else {
                    let name = self.sym(member).name.clone();
                    self.new_symbol_ex(SymbolFlags::PROPERTY | member_flags, name, check_flags)
                };
                // Go `links := c.valueSymbolLinks.Get(prop)` gives the id here.
                let links = self.value_symbol_links.get_by_id(&self.symbols, prop);
                if name_type.is_some() {
                    links.name_type = name_type;
                }
                if in_destructuring_pattern && self.has_default_value(member_decl) {
                    // If object literal is an assignment pattern and if the assignment pattern specifies a default value
                    // for the property, make the property optional.
                    self.sym_mut(prop).flags |= SymbolFlags::OPTIONAL;
                } else if contextual_type_has_pattern
                    && !self
                        .ty(contextual_type)
                        .object_flags
                        .intersects(ObjectFlags::OBJECT_LITERAL_PATTERN_WITH_COMPUTED_PROPERTIES)
                {
                    // If object literal is contextually typed by the implied type of a binding pattern, and if the
                    // binding pattern specifies a default value for the property, make the property optional.
                    let member_name = self.sym(member).name.clone();
                    let implied_prop = self.get_property_of_type(contextual_type, &member_name);
                    if implied_prop.is_some() {
                        let implied_flags = self.sym(implied_prop).flags;
                        self.sym_mut(prop).flags |= implied_flags & SymbolFlags::OPTIONAL;
                    } else {
                        let string_type = self.string_type;
                        if self
                            .get_index_info_of_type(contextual_type, string_type)
                            .is_nil()
                        {
                            let member_string = self.symbol_to_string(member);
                            let contextual_string = self.type_to_string_exported(contextual_type);
                            self.error(
                                member_decl.name(self.ast),
                                diag::Object_literal_may_only_specify_known_properties_and_0_does_not_exist_in_type_1,
                                args![member_string, contextual_string],
                            );
                        }
                    }
                }
                let (declarations, parent, value_declaration) = {
                    let m = self.sym(member);
                    (m.declarations.clone(), m.parent, m.value_declaration)
                };
                {
                    let p = self.sym_mut(prop);
                    p.declarations = declarations;
                    p.parent = parent;
                    p.value_declaration = value_declaration;
                }
                {
                    let links = self.value_symbol_links.get_by_id(&self.symbols, prop);
                    links.resolved_type = t;
                    links.target = member;
                }
                member = prop;
                if all_properties_table.is_some() {
                    let prop_name = self.sym(prop).name.clone();
                    self.symbols.set(all_properties_table, &prop_name, prop);
                }
                if contextual_type.is_some()
                    && check_mode.intersects(CheckMode::INFERENTIAL)
                    && !check_mode.intersects(CheckMode::SKIP_CONTEXT_SENSITIVE)
                    && (is_property_assignment(self.ast, member_decl)
                        || is_method_declaration(self.ast, member_decl))
                    && self.is_context_sensitive(member_decl)
                {
                    let inference_context = self.get_inference_context(node);
                    // In CheckMode.Inferential we should always have an inference context
                    let mut inference_node = member_decl;
                    if is_property_assignment(self.ast, member_decl) {
                        inference_node = member_decl.initializer(self.ast);
                    }
                    self.add_intra_expression_inference_site(inference_context, inference_node, t);
                }
            } else if member_decl.kind(self.ast) == SyntaxKind::SpreadAssignment {
                if !st.properties_array.is_empty() {
                    let object_literal_type = self.check_object_literal_create_type(&st);
                    spread = self.get_spread_type(
                        spread,
                        object_literal_type,
                        node_symbol,
                        st.object_flags,
                        in_const_context,
                    );
                    st.properties_array = Vec::new();
                    st.properties_table = self.symbols.new_table();
                    st.has_computed_string_property = false;
                    st.has_computed_number_property = false;
                    st.has_computed_symbol_property = false;
                }
                let expr_type = self.check_expression_ex(
                    member_decl.expression(self.ast),
                    check_mode & CheckMode::INFERENTIAL,
                );
                let t = self.get_reduced_type(expr_type);
                if self.is_valid_spread_type(t) {
                    let merged_type =
                        self.try_merge_union_of_object_type_and_empty_object(t, in_const_context);
                    if all_properties_table.is_some() {
                        self.check_spread_prop_overrides(
                            merged_type,
                            all_properties_table,
                            member_decl,
                        );
                    }
                    st.offset = st.properties_array.len();
                    if self.is_error_type(spread) {
                        continue;
                    }
                    spread = self.get_spread_type(
                        spread,
                        merged_type,
                        node_symbol,
                        st.object_flags,
                        in_const_context,
                    );
                } else {
                    self.error(
                        member_decl,
                        diag::Spread_types_may_only_be_created_from_object_types,
                        args![],
                    );
                    spread = self.error_type;
                }
                continue;
            } else {
                // TypeScript 1.0 spec (April 2014)
                // A get accessor declaration is processed in the same manner as
                // an ordinary function declaration(section 6.1) with no parameters.
                // A set accessor declaration is processed in the same manner
                // as an ordinary function declaration with a single parameter and a Void return type.
                debug_assert!(
                    member_decl.kind(self.ast) == SyntaxKind::GetAccessor
                        || member_decl.kind(self.ast) == SyntaxKind::SetAccessor
                );
                self.check_node_deferred(member_decl);
            }
            if computed_name_type.is_some()
                && !self
                    .ty(computed_name_type)
                    .flags
                    .intersects(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE)
            {
                let string_number_symbol_type = self.string_number_symbol_type;
                if self.is_type_assignable_to(computed_name_type, string_number_symbol_type) {
                    let number_type = self.number_type;
                    let es_symbol_type = self.es_symbol_type;
                    if self.is_type_assignable_to(computed_name_type, number_type) {
                        st.has_computed_number_property = true;
                    } else if self.is_type_assignable_to(computed_name_type, es_symbol_type) {
                        st.has_computed_symbol_property = true;
                    } else {
                        st.has_computed_string_property = true;
                    }
                    if in_destructuring_pattern {
                        st.pattern_with_computed_properties = true;
                    }
                }
            } else {
                let member_name = self.sym(member).name.clone();
                self.symbols.set(st.properties_table, &member_name, member);
            }
            st.properties_array.push(member);
        }
        self.pop_contextual_type();
        if self.is_error_type(spread) {
            return self.error_type;
        }
        if spread != self.empty_object_type {
            if !st.properties_array.is_empty() {
                let object_literal_type = self.check_object_literal_create_type(&st);
                spread = self.get_spread_type(
                    spread,
                    object_literal_type,
                    node_symbol,
                    st.object_flags,
                    in_const_context,
                );
                st.properties_array = Vec::new();
                st.properties_table = self.symbols.new_table();
                st.has_computed_string_property = false;
                st.has_computed_number_property = false;
            }
            // remap the raw emptyObjectType fed in at the top into a fresh empty object literal type, unique to this use site
            let st_ref = &st;
            return self.map_type(spread, &mut |c: &mut Checker, t: TypeId| {
                if t == c.empty_object_type {
                    return c.check_object_literal_create_type(st_ref);
                }
                t
            });
        }
        self.check_object_literal_create_type(&st)
    }

    // Go: checker/checker.go:13434 checkObjectLiteral.createObjectLiteralType
    // PORT: the Go closure `createObjectLiteralType` inside `checkObjectLiteral`.
    // Go slices `propertiesArray[offset:]`, which panics when `offset` is past
    // the end; the Rust slice panics in the same case.
    fn check_object_literal_create_type(&mut self, st: &ObjectLiteralBuildState) -> TypeId {
        let node = st.node;
        let mut index_infos: Vec<IndexInfoId> = Vec::new();
        let is_readonly = self.is_const_context(node);
        if st.has_computed_string_property {
            let string_type = self.string_type;
            let info = self.get_object_literal_index_info(
                is_readonly,
                &st.properties_array[st.offset..],
                string_type,
            );
            index_infos.push(info);
        }
        if st.has_computed_number_property {
            let number_type = self.number_type;
            let info = self.get_object_literal_index_info(
                is_readonly,
                &st.properties_array[st.offset..],
                number_type,
            );
            index_infos.push(info);
        }
        if st.has_computed_symbol_property {
            let es_symbol_type = self.es_symbol_type;
            let info = self.get_object_literal_index_info(
                is_readonly,
                &st.properties_array[st.offset..],
                es_symbol_type,
            );
            index_infos.push(info);
        }
        let result = self.new_anonymous_type(
            node.symbol(self.ast),
            st.properties_table,
            &[],
            &[],
            &index_infos,
        );
        self.ty_mut(result).object_flags |= st.object_flags
            | ObjectFlags::OBJECT_LITERAL
            | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL;
        if st.pattern_with_computed_properties {
            self.ty_mut(result).object_flags |=
                ObjectFlags::OBJECT_LITERAL_PATTERN_WITH_COMPUTED_PROPERTIES;
        }
        if st.in_destructuring_pattern {
            self.pattern_for_type.insert(result, node);
        }
        result
    }

    // Go: checker/checker.go:13597 checkContextualDeprecations
    // Runs as a deferred check of an object literal node, so
    // each property is checked once and not on every inference pass.
    pub fn check_contextual_deprecations(&mut self, node: Node) {
        let contextual_type = self.get_apparent_type_of_contextual_type(node, ContextFlags::NONE);
        for property in node.properties(self.ast).to_vec() {
            let name = property.name(self.ast);
            if name.is_some() && !is_computed_property_name(self.ast, name) {
                self.check_deprecated_property(name, contextual_type);
            }
        }
    }

    // Go: checker/checker.go:13609 checkDeprecatedProperty
    pub fn check_deprecated_property(&mut self, name: Node, contextual_type: TypeId) {
        if contextual_type.is_nil() {
            return;
        }
        // PERF (jsxname1): the property name's `Name` (`text_name`), so the
        // lookup compares name ids.
        let prop = self.get_property_of_type(contextual_type, &name.text_name(self.ast));
        if prop.is_nil() || self.sym(prop).declarations.is_empty() {
            return;
        }
        if self.is_deprecated_symbol(prop) {
            let prop_declarations = self.sym(prop).declarations.clone();
            self.add_deprecated_suggestion(name, &prop_declarations, name.text(self.ast));
        }
    }

    // Go: checker/checker.go:13622 checkSpreadPropOverrides
    pub fn check_spread_prop_overrides(&mut self, t: TypeId, props: SymbolTable, spread: Node) {
        for right in self.get_properties_of_type(t) {
            let (right_flags, right_check_flags, right_name) = {
                let r = self.sym(right);
                (r.flags, r.check_flags, r.name.clone())
            };
            if !right_flags.intersects(SymbolFlags::OPTIONAL)
                && !right_check_flags.intersects(CheckFlags::PARTIAL)
            {
                let left = self.symbols.get(props, &right_name);
                if left.is_some() {
                    // PORT: a private name holds the key of its class, where
                    // Go's `left.Name()` holds the class's symbol id, which
                    // Go prints here (`symbol_name_with_class_id`).
                    let left_value_declaration = self.sym(left).value_declaration;
                    let left_name = symbol_name_with_class_id(self.ast, &self.symbols, left);
                    // PORT: Go calls `c.error` (which adds the diagnostic) and then
                    // mutates the returned `*ast.Diagnostic` with `AddRelatedInfo`.
                    // Diagnostics are owned values here, so the related info is
                    // attached before the diagnostic is added. The result is the same.
                    let mut diagnostic = new_diagnostic_for_node(
                        self.ast,
                        left_value_declaration,
                        diag::X_0_is_specified_more_than_once_so_this_usage_will_be_overwritten,
                        args![left_name],
                    );
                    diagnostic.add_related_info(Some(new_diagnostic_for_node(
                        self.ast,
                        spread,
                        diag::This_spread_always_overwrites_this_property,
                        args![],
                    )));
                    self.add_diagnostic(diagnostic);
                }
            }
        }
    }

    /**
     * Since the source of spread types are object literals, which are not binary,
     * this function should be called in a left folding style, with left = previous result of getSpreadType
     * and right = the new element to be spread.
     */
    // Go: checker/checker.go:13638 getSpreadType
    pub fn get_spread_type(
        &mut self,
        left: TypeId,
        right: TypeId,
        symbol: SymbolId,
        object_flags: ObjectFlags,
        readonly: bool,
    ) -> TypeId {
        let mut left = left;
        let mut right = right;
        if self.ty(left).flags.intersects(TypeFlags::ANY)
            || self.ty(right).flags.intersects(TypeFlags::ANY)
        {
            return self.any_type;
        }
        if self.ty(left).flags.intersects(TypeFlags::UNKNOWN)
            || self.ty(right).flags.intersects(TypeFlags::UNKNOWN)
        {
            return self.unknown_type;
        }
        if self.ty(left).flags.intersects(TypeFlags::NEVER) {
            return right;
        }
        if self.ty(right).flags.intersects(TypeFlags::NEVER) {
            return left;
        }
        left = self.try_merge_union_of_object_type_and_empty_object(left, readonly);
        if self.ty(left).flags.intersects(TypeFlags::UNION) {
            if self.check_cross_product_union(&[left, right]) {
                return self.map_type(left, &mut |c: &mut Checker, t: TypeId| {
                    c.get_spread_type(t, right, symbol, object_flags, readonly)
                });
            }
            return self.error_type;
        }
        right = self.try_merge_union_of_object_type_and_empty_object(right, readonly);
        if self.ty(right).flags.intersects(TypeFlags::UNION) {
            if self.check_cross_product_union(&[left, right]) {
                return self.map_type(right, &mut |c: &mut Checker, t: TypeId| {
                    c.get_spread_type(left, t, symbol, object_flags, readonly)
                });
            }
            return self.error_type;
        }
        // SUBMILLI INTERVENTION (D-1526): a key reads the spread of the value
        // of `Object.assign` as it reads the value (`hook_copy_of_assign`, row
        // `object-assign-record-source`, O-596); Go:
        // checker/checker.go:getSpreadType
        if let Some(spread) = self.hook_copy_of_assign([left, right], |c, [left, right]| {
            c.get_spread_type(left, right, symbol, object_flags, readonly)
        }) {
            return spread;
        }
        if self.ty(right).flags.intersects(
            TypeFlags::BOOLEAN_LIKE
                | TypeFlags::NUMBER_LIKE
                | TypeFlags::BIG_INT_LIKE
                | TypeFlags::STRING_LIKE
                | TypeFlags::ENUM_LIKE
                | TypeFlags::NON_PRIMITIVE
                | TypeFlags::INDEX,
        ) {
            return left;
        }
        if self.is_generic_object_type(left) || self.is_generic_object_type(right) {
            if self.is_empty_object_type(left) {
                return right;
            }
            // When the left type is an intersection, we may need to merge the last constituent of the
            // intersection with the right type. For example when the left type is 'T & { a: string }'
            // and the right type is '{ b: string }' we produce 'T & { a: string, b: string }'.
            if self.ty(left).flags.intersects(TypeFlags::INTERSECTION) {
                let types = self.ty(left).types_list();
                let last_left = types[types.len() - 1];
                if self.is_non_generic_object_type(last_left)
                    && self.is_non_generic_object_type(right)
                {
                    let mut new_types = types.to_vec();
                    let last = new_types.len() - 1;
                    new_types[last] =
                        self.get_spread_type(last_left, right, symbol, object_flags, readonly);
                    return self.get_intersection_type(&new_types);
                }
            }
            return self.get_intersection_type(&[left, right]);
        }
        let members = self.symbols.new_table();
        // PERF (jsxname1): names are `Name`s, so the set and the member
        // lookups compare name ids and copy no text.
        let mut skipped_private_members: FxHashSet<Name> = FxHashSet::default();
        let index_infos = if left == self.empty_object_type {
            self.get_index_infos_of_type(right).to_vec()
        } else {
            self.get_union_index_infos(&[left, right])
        };
        for right_prop in self.get_properties_of_type(right) {
            if self
                .get_declaration_modifier_flags_from_symbol(right_prop)
                .intersects(ModifierFlags::PRIVATE | ModifierFlags::PROTECTED)
            {
                let name = self.sym(right_prop).name.clone();
                skipped_private_members.insert(name);
            } else if self.is_spreadable_property(right_prop) {
                let name = self.sym(right_prop).name.clone();
                let spread_symbol = self.get_spread_symbol(right_prop, readonly);
                self.symbols.set(members, &name, spread_symbol);
            }
        }

        for left_prop in self.get_properties_of_type(left) {
            let left_name = self.sym(left_prop).name.clone();
            if skipped_private_members.contains(&left_name)
                || !self.is_spreadable_property(left_prop)
            {
                continue;
            }
            if self.symbols.get(members, &left_name).is_some() {
                let right_prop = self.symbols.get(members, &left_name);
                let right_type = self.get_type_of_symbol(right_prop);
                if self.sym(right_prop).flags.intersects(SymbolFlags::OPTIONAL) {
                    let mut declarations: Vec<Node> = self.sym(left_prop).declarations.to_vec();
                    declarations.extend(self.sym(right_prop).declarations.iter().copied());
                    let flags =
                        SymbolFlags::PROPERTY | (self.sym(left_prop).flags & SymbolFlags::OPTIONAL);
                    let result = self.new_symbol(flags, left_name);
                    // Go `links := c.valueSymbolLinks.Get(result)` gives the id here.
                    self.value_symbol_links.get_by_id(&self.symbols, result);
                    // Optimization: avoid calculating the union type if spreading into the exact same type.
                    // This is common, e.g. spreading one options bag into another where the bags have the
                    // same type, or have properties which overlap. If the unions are large, it may turn out
                    // to be expensive to perform subtype reduction.
                    let left_type = self.get_type_of_symbol(left_prop);
                    let left_type_without_undefined =
                        self.remove_missing_or_undefined_type(left_type);
                    let right_type_without_undefined =
                        self.remove_missing_or_undefined_type(right_type);
                    if left_type_without_undefined == right_type_without_undefined {
                        self.value_symbol_links
                            .get_by_id(&self.symbols, result)
                            .resolved_type = left_type;
                    } else {
                        let union = self.get_union_type_ex(
                            &[left_type, right_type_without_undefined],
                            UnionReduction::SUBTYPE,
                            None,
                            TypeId::NIL,
                        );
                        self.value_symbol_links
                            .get_by_id(&self.symbols, result)
                            .resolved_type = union;
                    }
                    self.spread_links.get(result).left_spread = left_prop;
                    self.spread_links.get(result).right_spread = right_prop;
                    self.sym_mut(result).declarations = declarations.into();
                    let name_type = self
                        .value_symbol_links
                        .get_by_id(&self.symbols, left_prop)
                        .name_type;
                    self.value_symbol_links
                        .get_by_id(&self.symbols, result)
                        .name_type = name_type;
                    self.symbols.set(members, &left_name, result);
                }
            } else {
                let spread_symbol = self.get_spread_symbol(left_prop, readonly);
                self.symbols.set(members, &left_name, spread_symbol);
            }
        }
        let mut spread_index_infos: Vec<IndexInfoId> = Vec::with_capacity(index_infos.len());
        for info in index_infos {
            let info = self.get_index_info_with_readonly(info, readonly);
            spread_index_infos.push(info);
        }
        let spread = self.new_anonymous_type(symbol, members, &[], &[], &spread_index_infos);
        self.ty_mut(spread).object_flags |= ObjectFlags::OBJECT_LITERAL
            | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL
            | ObjectFlags::CONTAINS_SPREAD
            | object_flags;
        spread
    }

    // Go: checker/checker.go:13748 getIndexInfoWithReadonly
    pub fn get_index_info_with_readonly(
        &mut self,
        info: IndexInfoId,
        readonly: bool,
    ) -> IndexInfoId {
        if self.index_info(info).is_readonly != readonly {
            let (key_type, value_type, declaration, components) = {
                let i = self.index_info(info);
                (
                    i.key_type,
                    i.value_type,
                    i.declaration,
                    i.components.clone(),
                )
            };
            return self.new_index_info(key_type, value_type, readonly, declaration, &components);
        }
        info
    }

    // Go: checker/checker.go:13755 isValidSpreadType
    pub fn is_valid_spread_type(&mut self, t: TypeId) -> bool {
        let mapped = self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.get_base_constraint_or_type(t)
        });
        // SUBMILLI INTERVENTION (O-254): nothing tests a spread value, so
        // `void` leaves its type as at the pin (`hook_void_left_out`, row
        // `void-member-narrowing`); Go: checker/checker.go:isValidSpreadType
        let mapped = self.hook_void_left_out(mapped);
        let s = self.remove_definitely_falsy_types(mapped);
        let s_flags = self.ty(s).flags;
        if s_flags.intersects(
            TypeFlags::ANY
                | TypeFlags::NON_PRIMITIVE
                | TypeFlags::OBJECT
                | TypeFlags::INSTANTIABLE_NON_PRIMITIVE,
        ) {
            return true;
        }
        if s_flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            let types = self.ty(s).types_list();
            for t in types {
                if !self.is_valid_spread_type(t) {
                    return false;
                }
            }
            return true;
        }
        false
    }

    // Go: checker/checker.go:13761 getUnionIndexInfos
    pub fn get_union_index_infos(&mut self, types: &[TypeId]) -> Vec<IndexInfoId> {
        let source_infos = self.get_index_infos_of_type(types[0]);
        let mut result: Vec<IndexInfoId> = Vec::new();
        for info in source_infos {
            let index_type = self.index_info(info).key_type;
            let mut every = true;
            for &t in types {
                if self.get_index_info_of_type(t, index_type).is_nil() {
                    every = false;
                    break;
                }
            }
            if every {
                let mut value_types: Vec<TypeId> = Vec::with_capacity(types.len());
                for &t in types {
                    let value_type = self.get_index_type_of_type(t, index_type);
                    value_types.push(value_type);
                }
                let value_type = self.get_union_type(&value_types);
                let mut is_readonly = false;
                for &t in types {
                    let i = self.get_index_info_of_type(t, index_type);
                    if self.index_info(i).is_readonly {
                        is_readonly = true;
                        break;
                    }
                }
                let new_info =
                    self.new_index_info(index_type, value_type, is_readonly, Node::NIL, &[]);
                result.push(new_info);
            }
        }
        result
    }

    // Go: checker/checker.go:13777 isNonGenericObjectType
    pub fn is_non_generic_object_type(&mut self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(TypeFlags::OBJECT) && !self.is_generic_mapped_type(t)
    }

    // Go: checker/checker.go:13781 tryMergeUnionOfObjectTypeAndEmptyObject
    pub fn try_merge_union_of_object_type_and_empty_object(
        &mut self,
        t: TypeId,
        readonly: bool,
    ) -> TypeId {
        if !self.ty(t).flags.intersects(TypeFlags::UNION) {
            return t;
        }
        let types = self.ty(t).types_list();
        let mut every = true;
        for &u in &types {
            if !self.is_empty_object_type_or_spreads_into_empty_object(u) {
                every = false;
                break;
            }
        }
        if every {
            let mut empty = TypeId::NIL;
            for &u in &types {
                if self.is_empty_object_type(u) {
                    empty = u;
                    break;
                }
            }
            if empty.is_some() {
                return empty;
            }
            return self.empty_object_type;
        }
        let mut first_type = TypeId::NIL;
        for &u in &types {
            if !self.is_empty_object_type_or_spreads_into_empty_object(u) {
                first_type = u;
                break;
            }
        }
        if first_type.is_nil() {
            return t;
        }
        let mut second_type = TypeId::NIL;
        for &u in &types {
            if u != first_type && !self.is_empty_object_type_or_spreads_into_empty_object(u) {
                second_type = u;
                break;
            }
        }
        if second_type.is_some() {
            return t;
        }
        // gets the type as if it had been spread, but where everything in the spread is made optional
        let members = self.symbols.new_table();
        for prop in self.get_properties_of_type(first_type) {
            if self
                .get_declaration_modifier_flags_from_symbol(prop)
                .intersects(ModifierFlags::PRIVATE | ModifierFlags::PROTECTED)
            {
                // do nothing, skip privates
            } else if self.is_spreadable_property(prop) {
                let (prop_flags, prop_check_flags, prop_name) = {
                    let p = self.sym(prop);
                    (p.flags, p.check_flags, p.name.clone())
                };
                let is_setonly_accessor = prop_flags.intersects(SymbolFlags::SET_ACCESSOR)
                    && !prop_flags.intersects(SymbolFlags::GET_ACCESSOR);
                let flags = SymbolFlags::PROPERTY | SymbolFlags::OPTIONAL;
                let check_flags = (prop_check_flags & CheckFlags::LATE)
                    | if readonly {
                        CheckFlags::READONLY
                    } else {
                        CheckFlags::NONE
                    };
                let result = self.new_symbol_ex(flags, prop_name, check_flags);
                // Go `links := c.valueSymbolLinks.Get(result)` gives the id here.
                self.value_symbol_links.get_by_id(&self.symbols, result);
                if is_setonly_accessor {
                    let undefined_type = self.undefined_type;
                    self.value_symbol_links
                        .get_by_id(&self.symbols, result)
                        .resolved_type = undefined_type;
                } else {
                    let prop_type = self.get_type_of_symbol(prop);
                    let resolved = self.add_optionality_ex(
                        prop_type, true, /*isProperty*/
                        true, /*isOptional*/
                    );
                    self.value_symbol_links
                        .get_by_id(&self.symbols, result)
                        .resolved_type = resolved;
                }
                let declarations = self.sym(prop).declarations.clone();
                self.sym_mut(result).declarations = declarations;
                let name_type = self
                    .value_symbol_links
                    .get_by_id(&self.symbols, prop)
                    .name_type;
                self.value_symbol_links
                    .get_by_id(&self.symbols, result)
                    .name_type = name_type;
                self.mapped_symbol_links.get(result).synthetic_origin = prop;
                self.symbols.set(members, &prop_name, result);
            }
        }
        let first_symbol = self.ty(first_type).symbol;
        let index_infos = self.get_index_infos_of_type(first_type);
        let spread = self.new_anonymous_type(first_symbol, members, &[], &[], &index_infos);
        self.ty_mut(spread).object_flags |=
            ObjectFlags::OBJECT_LITERAL | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL;
        spread
    }

    // We approximate own properties as non-methods plus methods that are inside the object literal
    // Go: checker/checker.go:13831 isSpreadableProperty
    pub fn is_spreadable_property(&self, prop: SymbolId) -> bool {
        let p = self.sym(prop);
        !p.declarations
            .iter()
            .any(|&d| is_private_identifier_class_element_declaration(self.ast, d))
            && !p.flags.intersects(
                SymbolFlags::METHOD | SymbolFlags::GET_ACCESSOR | SymbolFlags::SET_ACCESSOR,
            )
            || !p.declarations.iter().any(|&d| {
                d.parent(self.ast).is_some() && is_class_like(self.ast, d.parent(self.ast))
            })
    }

    // Go: checker/checker.go:13836 getSpreadSymbol
    pub fn get_spread_symbol(&mut self, prop: SymbolId, readonly: bool) -> SymbolId {
        let (prop_flags, prop_check_flags, prop_name) = {
            let p = self.sym(prop);
            (p.flags, p.check_flags, p.name.clone())
        };
        let is_setonly_accessor = prop_flags.intersects(SymbolFlags::SET_ACCESSOR)
            && !prop_flags.intersects(SymbolFlags::GET_ACCESSOR);
        if !is_setonly_accessor && readonly == self.is_readonly_symbol(prop) {
            return prop;
        }
        let flags = SymbolFlags::PROPERTY | (prop_flags & SymbolFlags::OPTIONAL);
        let check_flags = (prop_check_flags & CheckFlags::LATE)
            | if readonly {
                CheckFlags::READONLY
            } else {
                CheckFlags::NONE
            };
        let result = self.new_symbol_ex(flags, prop_name, check_flags);
        // Go `links := c.valueSymbolLinks.Get(result)` gives the id here.
        self.value_symbol_links.get_by_id(&self.symbols, result);
        if is_setonly_accessor {
            let undefined_type = self.undefined_type;
            self.value_symbol_links
                .get_by_id(&self.symbols, result)
                .resolved_type = undefined_type;
        } else {
            let prop_type = self.get_type_of_symbol(prop);
            self.value_symbol_links
                .get_by_id(&self.symbols, result)
                .resolved_type = prop_type;
        }
        let declarations = self.sym(prop).declarations.clone();
        self.sym_mut(result).declarations = declarations;
        let name_type = self
            .value_symbol_links
            .get_by_id(&self.symbols, prop)
            .name_type;
        self.value_symbol_links
            .get_by_id(&self.symbols, result)
            .name_type = name_type;
        self.mapped_symbol_links.get(result).synthetic_origin = prop;
        result
    }

    // Go: checker/checker.go:13855 isEmptyObjectTypeOrSpreadsIntoEmptyObject
    pub fn is_empty_object_type_or_spreads_into_empty_object(&mut self, t: TypeId) -> bool {
        self.is_empty_object_type(t)
            || self.ty(t).flags.intersects(
                TypeFlags::NULL
                    | TypeFlags::UNDEFINED
                    | TypeFlags::BOOLEAN_LIKE
                    | TypeFlags::NUMBER_LIKE
                    | TypeFlags::BIG_INT_LIKE
                    | TypeFlags::STRING_LIKE
                    | TypeFlags::ENUM_LIKE
                    | TypeFlags::NON_PRIMITIVE
                    | TypeFlags::INDEX,
            )
    }

    // Go: checker/checker.go:13859 hasDefaultValue
    pub fn has_default_value(&self, node: Node) -> bool {
        is_binding_element(self.ast, node) && node.initializer(self.ast).is_some()
            || is_property_assignment(self.ast, node)
                && self.has_default_value(node.initializer(self.ast))
            || is_shorthand_property_assignment(self.ast, node)
                && node.object_assignment_initializer(self.ast).is_some()
            || is_binary_expression(self.ast, node)
                && node.operator_token(self.ast).kind(self.ast) == SyntaxKind::EqualsToken
    }

    // Go: checker/checker.go:13941 checkPropertyAssignment
    pub fn check_property_assignment(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        // Do not use hasDynamicName here, because that returns false for well known symbols.
        // We want to perform checkComputedPropertyName for all computed properties, including
        // well known symbols.
        if is_computed_property_name(self.ast, node.name(self.ast)) {
            self.check_computed_property_name(node.name(self.ast));
        }
        let initializer_type =
            self.check_expression_for_mutable_location(node.initializer(self.ast), check_mode);
        if node.type_(self.ast).is_some() {
            let t = self.get_type_from_type_node(node.type_(self.ast));
            self.check_type_assignable_to_and_optionally_elaborate(
                initializer_type,
                t,
                node,
                node.initializer(self.ast),
                None, /*headMessage*/
                None,
            );
            return t;
        }
        initializer_type
    }

    // Go: checker/checker.go:13957 checkShorthandPropertyAssignment
    pub fn check_shorthand_property_assignment(
        &mut self,
        node: Node,
        in_destructuring_pattern: bool,
        check_mode: CheckMode,
    ) -> TypeId {
        let mut expr = Node::NIL;
        if !in_destructuring_pattern {
            expr = node.object_assignment_initializer(self.ast);
        }
        if expr.is_nil() {
            expr = node.name(self.ast);
        }
        let expression_type = self.check_expression_for_mutable_location(expr, check_mode);
        if node.type_(self.ast).is_some() {
            let t = self.get_type_from_type_node(node.type_(self.ast));
            self.check_type_assignable_to_and_optionally_elaborate(
                expression_type,
                t,
                node,
                expr,
                None, /*headMessage*/
                None,
            );
            return t;
        }
        expression_type
    }

    // Go: checker/checker.go:13974 isInPropertyInitializerOrClassStaticBlock
    pub fn is_in_property_initializer_or_class_static_block(
        &self,
        node: Node,
        ignore_arrow_functions: bool,
    ) -> bool {
        // PERF: checkid1. Each node and its parent are read through views
        // (`find_ancestor_or_quit_ref`). The tests and their order are Go's.
        find_ancestor_or_quit_ref(self.ast, node, |node: NodeRef| match node.kind(self.ast) {
            SyntaxKind::PropertyDeclaration | SyntaxKind::ClassStaticBlockDeclaration => {
                FindAncestorResult::FIND_ANCESTOR_TRUE
            }
            SyntaxKind::TypeQuery => FindAncestorResult::FIND_ANCESTOR_QUIT,
            SyntaxKind::ArrowFunction => {
                if ignore_arrow_functions {
                    FindAncestorResult::FIND_ANCESTOR_FALSE
                } else {
                    FindAncestorResult::FIND_ANCESTOR_QUIT
                }
            }
            SyntaxKind::Block => {
                // `is_function_like_declaration(node.Parent)`: a nil parent
                // is not function-like.
                let parent_kind = node.parent(self.ast).kind_or_unknown(self.ast);
                if is_function_like_declaration_kind(parent_kind)
                    && parent_kind != SyntaxKind::ArrowFunction
                {
                    FindAncestorResult::FIND_ANCESTOR_QUIT
                } else {
                    FindAncestorResult::FIND_ANCESTOR_FALSE
                }
            }
            _ => FindAncestorResult::FIND_ANCESTOR_FALSE,
        })
        .is_some()
    }

    // Go: checker/checker.go:14133 checkObjectLiteralMethod
    pub fn check_object_literal_method(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        // Grammar checking
        self.check_grammar_method(node);
        // Do not use hasDynamicName here, because that returns false for well known symbols.
        // We want to perform checkComputedPropertyName for all computed properties, including
        // well known symbols.
        if is_computed_property_name(self.ast, node.name(self.ast)) {
            self.check_computed_property_name(node.name(self.ast));
        }
        let uninstantiated_type =
            self.check_function_expression_or_object_literal_method(node, check_mode);
        self.instantiate_type_with_single_generic_call_signature(
            node,
            uninstantiated_type,
            check_mode,
        )
    }

    // Go: checker/checker.go:14146 checkExpressionForMutableLocation
    pub fn check_expression_for_mutable_location(
        &mut self,
        node: Node,
        check_mode: CheckMode,
    ) -> TypeId {
        let t = self.check_expression_ex(node, check_mode);
        if self.is_const_context(node) {
            self.get_regular_type_of_literal_type(t)
        } else if checker_is_type_assertion(self.ast, node) {
            t
        } else {
            let contextual_type = self.get_contextual_type(node, ContextFlags::NONE);
            let instantiated =
                self.instantiate_contextual_type(contextual_type, node, ContextFlags::NONE);
            self.get_widened_literal_like_type_for_contextual_type(t, instantiated)
        }
    }
}
