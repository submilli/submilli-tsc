//! The type of a symbol: variables, parameters, binding patterns, functions,
//! classes, accessors and aliases.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:16809 getTypeOfSymbolWithDeferredType
    pub fn get_type_of_symbol_with_deferred_type(&mut self, symbol: SymbolId) -> TypeId {
        // One link lookup on the cached hit. The miss returns the value it
        // just stored, as Go returns links.resolvedType.
        let cached = self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type;
        if cached.is_some() {
            return cached;
        }
        let deferred = self.deferred_symbol_links.get(symbol);
        let parent = deferred.parent;
        if parent.is_nil() {
            // Go reads `deferred.parent.flags`: a symbol of another checker
            // has no links here.
            // Go loads `parent.flags` (offset 0): addr=0x0 (checker.go:16813).
            crate::core::go_nil_dereference_at(0x0);
        }
        let constituents = deferred.constituents.clone();
        let resolved_type = if self.ty(parent).flags.intersects(TypeFlags::UNION) {
            self.get_union_type(&constituents)
        } else {
            self.get_intersection_type(&constituents)
        };
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type = resolved_type;
        resolved_type
    }

    // Go: checker/checker.go:16822 getWriteTypeOfSymbolWithDeferredType
    pub fn get_write_type_of_symbol_with_deferred_type(&mut self, symbol: SymbolId) -> TypeId {
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .write_type
            .is_nil()
        {
            let deferred = self.deferred_symbol_links.get(symbol);
            let parent = deferred.parent;
            let write_constituents = deferred.write_constituents.clone();
            let write_type = if !write_constituents.is_empty() {
                if self.ty(parent).flags.intersects(TypeFlags::UNION) {
                    self.get_union_type(&write_constituents)
                } else {
                    self.get_intersection_type(&write_constituents)
                }
            } else {
                self.get_type_of_symbol_with_deferred_type(symbol)
            };
            self.value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .write_type = write_type;
        }
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .write_type
    }

    // Go: checker/checker.go:16842 getWriteTypeOfSymbol
    // Distinct write types come only from set accessors, but synthetic union and intersection
    // properties deriving from set accessors will either pre-compute or defer the union or
    // intersection of the writeTypes of their constituents.
    pub fn get_write_type_of_symbol(&mut self, symbol: SymbolId) -> TypeId {
        if symbol.is_nil() {
            // Go reads `symbol.CheckFlags` and panics on nil, for example
            // on the target of an instantiated symbol of another checker,
            // which has no links here.
            // Go loads `symbol.CheckFlags` (offset 4): addr=0x4 (checker.go:16843).
            crate::core::go_nil_dereference_at(0x4);
        }
        let check_flags = self.sym(symbol).check_flags;
        let flags = self.sym(symbol).flags;
        if check_flags.intersects(CheckFlags::SYNTHETIC_PROPERTY) {
            if check_flags.intersects(CheckFlags::DEFERRED_TYPE) {
                return self.get_write_type_of_symbol_with_deferred_type(symbol);
            }
            let links = self.value_symbol_links.get_by_id(&self.symbols, symbol);
            return if links.write_type.is_some() {
                links.write_type
            } else {
                links.resolved_type
            };
        }
        if flags.intersects(SymbolFlags::PROPERTY) {
            let t = self.get_type_of_symbol(symbol);
            return self.remove_missing_type(t, flags.intersects(SymbolFlags::OPTIONAL));
        }
        if flags.intersects(SymbolFlags::ACCESSOR) {
            if check_flags.intersects(CheckFlags::INSTANTIATED) {
                return self.get_write_type_of_instantiated_symbol(symbol);
            }
            return self.get_write_type_of_accessors(symbol);
        }
        self.get_type_of_symbol(symbol)
    }

    // Go: checker/checker.go:16862 GetTypeOfSymbolAtLocation
    pub fn get_type_of_symbol_at_location(&mut self, symbol: SymbolId, location: Node) -> TypeId {
        let symbol = self.get_export_symbol_of_value_symbol_if_exported(symbol);
        let mut location = location;
        if location.is_some() {
            // If we have an identifier or a property access at the given location, if the location is
            // an dotted name expression, and if the location is not an assignment target, obtain the type
            // of the expression (which will reflect control flow analysis). If the expression indeed
            // resolved to the given symbol, return the narrowed type.
            if is_identifier(self.ast, location) || is_private_identifier(self.ast, location) {
                if is_right_side_of_qualified_name_or_property_access(self.ast, location) {
                    location = location.parent(self.ast);
                }
                if is_expression_node(self.ast, location)
                    && (!is_assignment_target(self.ast, location)
                        || is_write_access(self.ast, location))
                {
                    let t = if is_write_access(self.ast, location)
                        && location.kind(self.ast) == SyntaxKind::PropertyAccessExpression
                    {
                        self.check_property_access_expression(
                            location,
                            CheckMode::NORMAL,
                            true, /*writeOnly*/
                        )
                    } else {
                        self.get_type_of_expression(location)
                    };
                    let resolved_symbol = self.symbol_node_links.get(location).resolved_symbol;
                    if self.get_export_symbol_of_value_symbol_if_exported(resolved_symbol) == symbol
                    {
                        return self.remove_optional_type_marker(t);
                    }
                }
            }
            if is_declaration_name(self.ast, location)
                && is_set_accessor_declaration(self.ast, location.parent(self.ast))
                && self
                    .get_annotated_accessor_type_node(location.parent(self.ast))
                    .is_some()
            {
                return self
                    .get_write_type_of_accessors(location.parent(self.ast).symbol(self.ast));
            }
            // The location isn't a reference to the given symbol, meaning we're being asked
            // a hypothetical question of what type the symbol would have if there was a reference
            // to it at the given location. Since we have no control flow information for the
            // hypothetical reference (control flow information is created and attached by the
            // binder), we simply return the declared type of the symbol.
            if is_right_side_of_access_expression(self.ast, location)
                && is_write_access(self.ast, location.parent(self.ast))
            {
                return self.get_write_type_of_symbol(symbol);
            }
        }
        self.get_non_missing_type_of_symbol(symbol)
    }

    // Go: checker/checker.go:16901 getTypeOfSymbol
    pub fn get_type_of_symbol(&mut self, symbol: SymbolId) -> TypeId {
        if symbol.is_nil() {
            // Go reads `symbol.CheckFlags` and panics on nil, for example
            // on the target of an instantiated symbol of another checker,
            // which has no links here.
            // Go loads `symbol.CheckFlags` (offset 4): addr=0x4 (checker.go:16902).
            crate::core::go_nil_dereference_at(0x4);
        }
        let s = self.sym(symbol);
        let (check_flags, flags) = (s.check_flags, s.flags);
        if check_flags.intersects(CheckFlags::DEFERRED_TYPE) {
            return self.get_type_of_symbol_with_deferred_type(symbol);
        }
        if check_flags.intersects(CheckFlags::INSTANTIATED) {
            return self.get_type_of_instantiated_symbol(symbol);
        }
        if check_flags.intersects(CheckFlags::MAPPED) {
            return self.get_type_of_mapped_symbol(symbol);
        }
        if check_flags.intersects(CheckFlags::REVERSE_MAPPED) {
            return self.get_type_of_reverse_mapped_symbol(symbol);
        }
        if flags.intersects(SymbolFlags::ACCESSOR) {
            return self.get_type_of_accessors(symbol);
        }
        if flags.intersects(SymbolFlags::VARIABLE | SymbolFlags::PROPERTY) {
            return self.get_type_of_variable_or_parameter_or_property(symbol);
        }
        if flags.intersects(
            SymbolFlags::FUNCTION
                | SymbolFlags::METHOD
                | SymbolFlags::CLASS
                | SymbolFlags::ENUM
                | SymbolFlags::VALUE_MODULE,
        ) {
            return self.get_type_of_func_class_enum_module(symbol);
        }
        if flags.intersects(SymbolFlags::ENUM_MEMBER) {
            return self.get_type_of_enum_member(symbol);
        }
        if flags.intersects(SymbolFlags::ALIAS) {
            return self.get_type_of_alias(symbol);
        }
        self.error_type
    }

    // Go: checker/checker.go:16932 getNonMissingTypeOfSymbol
    pub fn get_non_missing_type_of_symbol(&mut self, symbol: SymbolId) -> TypeId {
        let t = self.get_type_of_symbol(symbol);
        let is_optional = self.sym(symbol).flags.intersects(SymbolFlags::OPTIONAL);
        self.remove_missing_type(t, is_optional)
    }

    // Go: checker/checker.go:16936 getTypeOfInstantiatedSymbol
    pub fn get_type_of_instantiated_symbol(&mut self, symbol: SymbolId) -> TypeId {
        // One link lookup on the cached hit. The miss returns the value it
        // just stored, as Go returns links.resolvedType.
        let links = self.value_symbol_links.get_by_id(&self.symbols, symbol);
        if links.resolved_type.is_some() {
            return links.resolved_type;
        }
        let (target, mapper) = (links.target, links.mapper);
        let t = self.get_type_of_symbol(target);
        let resolved_type = self.instantiate_type(t, mapper);
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type = resolved_type;
        resolved_type
    }

    // Go: checker/checker.go:16944 getWriteTypeOfInstantiatedSymbol
    pub fn get_write_type_of_instantiated_symbol(&mut self, symbol: SymbolId) -> TypeId {
        // One link lookup on the cached hit, as in get_type_of_instantiated_symbol.
        let links = self.value_symbol_links.get_by_id(&self.symbols, symbol);
        if links.write_type.is_some() {
            return links.write_type;
        }
        let (target, mapper) = (links.target, links.mapper);
        let t = self.get_write_type_of_symbol(target);
        let write_type = self.instantiate_type(t, mapper);
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .write_type = write_type;
        write_type
    }

    // Go: checker/checker.go:16952 getTypeOfVariableOrParameterOrProperty
    pub fn get_type_of_variable_or_parameter_or_property(&mut self, symbol: SymbolId) -> TypeId {
        // One link lookup on the cached hit.
        let cached = self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type;
        if cached.is_some() {
            return cached;
        }
        let t = self.get_type_of_variable_or_parameter_or_property_worker(symbol);
        if t.is_nil() {
            panic!("Unexpected nil type");
        }
        // For a contextually typed parameter it is possible that a type has already
        // been assigned (in assignTypeToParameterAndFixTypeParameters), and we want
        // to preserve this type. In fact, we need to _prefer_ that type, but it won't
        // be assigned until contextual typing is complete, so we need to defer in
        // cases where contextual typing may take place.
        // The worker can set resolved_type, so read the links again here.
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
            .is_nil()
            && !self.is_parameter_of_context_sensitive_signature(symbol)
        {
            self.value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type = t;
        }
        t
    }

    // Go: checker/checker.go:16972 isParameterOfContextSensitiveSignature
    pub fn is_parameter_of_context_sensitive_signature(&mut self, symbol: SymbolId) -> bool {
        let mut decl = self.sym(symbol).value_declaration;
        if decl.is_nil() {
            return false;
        }
        if is_binding_element(self.ast, decl) {
            decl = walk_up_binding_elements_and_patterns(self.ast, decl);
        }
        if is_parameter_declaration(self.ast, decl) {
            return self
                .is_context_sensitive_function_or_object_literal_method(decl.parent(self.ast));
        }
        false
    }

    // Go: checker/checker.go:16986 getTypeOfVariableOrParameterOrPropertyWorker
    pub fn get_type_of_variable_or_parameter_or_property_worker(
        &mut self,
        symbol: SymbolId,
    ) -> TypeId {
        // Handle prototype property
        if self.sym(symbol).flags.intersects(SymbolFlags::PROTOTYPE) {
            return self.get_type_of_prototype_property(symbol);
        }
        let declaration = self.sym(symbol).value_declaration;
        go_assert!(declaration.is_some());
        if is_source_file(self.ast, declaration) && is_json_source_file(self.ast, declaration) {
            let statements = declaration.statements(self.ast);
            if statements.is_empty() {
                return self.empty_object_type;
            }
            let t = self.check_expression(statements.get(0).expression(self.ast));
            let t = self.get_widened_literal_type(t);
            return self.get_widened_type(t);
        }
        // Handle variable, parameter or property
        // SUBMILLI INTERVENTION (O-1150): in `submilli` mode a `const` in a
        // loop, of a conditional of calls, has the calls' types where a
        // circle could ask for it, as that of a plain call has (`hook_loop_call_circularity`,
        // row `loop-call-circularity`); Go:
        // checker/checker.go:getTypeOfVariableOrParameterOrPropertyWorker
        if let Some(t) = self.hook_loop_call_circularity(declaration) {
            return t;
        }
        if !self.push_type_resolution(
            TypeSystemEntity::Symbol(symbol),
            TypeSystemPropertyName::TYPE,
        ) {
            return self.report_circularity_error(symbol);
        }
        let result = match declaration.kind(self.ast) {
            SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::VariableDeclaration
            | SyntaxKind::BindingElement => {
                // only report diagnostics for context-insensitive parameters - context-sensitive ones may have their type fixed to something else
                let report_errors = !self.is_parameter_of_context_sensitive_signature(symbol);
                self.get_widened_type_for_variable_like_declaration(declaration, report_errors)
            }
            SyntaxKind::PropertyAssignment => {
                self.check_property_assignment(declaration, CheckMode::NORMAL)
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                self.check_shorthand_property_assignment(
                    declaration,
                    true, /*inDestructuringPattern*/
                    CheckMode::NORMAL,
                )
            }
            SyntaxKind::MethodDeclaration => {
                self.check_object_literal_method(declaration, CheckMode::NORMAL)
            }
            SyntaxKind::ExportAssignment => {
                let t = self.check_expression_cached(declaration.expression(self.ast));
                self.widen_type_for_variable_like_declaration(
                    t,
                    declaration,
                    false, /*reportErrors*/
                )
            }
            SyntaxKind::BinaryExpression => {
                self.get_widened_type_for_assignment_declaration(symbol)
            }
            SyntaxKind::EnumMember => self.get_type_of_enum_member(symbol),
            kind => panic!(
                "Unhandled case in getTypeOfVariableOrParameterOrPropertyWorker: {:?}",
                kind
            ),
        };
        if !self.pop_type_resolution() {
            return self.report_circularity_error(symbol);
        }
        result
    }

    // Go: checker/checker.go:17055 getWidenedTypeForVariableLikeDeclaration
    // Return the type associated with a variable, parameter, or property declaration. In the simple case this is the type
    // specified in a type annotation or inferred from an initializer. However, in the case of a destructuring declaration it
    // is a bit more involved. For example:
    //
    //	var [x, s = ""] = [1, "one"];
    //
    // Here, the array literal [1, "one"] is contextually typed by the type [any, string], which is the implied type of the
    // binding pattern [x, s = ""]. Because the contextual type is a tuple type, the resulting type of [1, "one"] is the
    // tuple type [number, string]. Thus, the type inferred for 'x' is number and the type inferred for 's' is string.
    pub fn get_widened_type_for_variable_like_declaration(
        &mut self,
        declaration: Node,
        report_errors: bool,
    ) -> TypeId {
        let t = self.get_type_for_variable_like_declaration(
            declaration,
            true, /*includeOptionality*/
            CheckMode::NORMAL,
        );
        self.widen_type_for_variable_like_declaration(t, declaration, report_errors)
    }

    // Go: checker/checker.go:17060 getTypeForVariableLikeDeclaration
    // Return the inferred type for a variable, parameter, or property declaration
    pub fn get_type_for_variable_like_declaration(
        &mut self,
        declaration: Node,
        include_optionality: bool,
        check_mode: CheckMode,
    ) -> TypeId {
        // A variable declared in a for..in statement is of type string, or of type keyof T when the
        // right hand expression is of a type parameter type.
        if is_variable_declaration(self.ast, declaration) {
            let grand_parent = declaration.parent(self.ast).parent(self.ast);
            match grand_parent.kind(self.ast) {
                SyntaxKind::ForInStatement => {
                    let t = self.check_expression_ex(
                        grand_parent.expression(self.ast),
                        check_mode, /*checkMode*/
                    );
                    // SUBMILLI INTERVENTION (O-254): as the object of the
                    // statement's check (`hook_for_in_object`, row
                    // `void-member-narrowing`); Go:
                    // checker/checker.go:getTypeForVariableLikeDeclaration
                    let t = self.hook_for_in_object(t);
                    let t = self.get_non_nullable_type_if_needed(t);
                    let index_type = self.get_index_type(t);
                    if self
                        .ty(index_type)
                        .flags
                        .intersects(TypeFlags::TYPE_PARAMETER | TypeFlags::INDEX)
                    {
                        return self.get_extract_string_type(index_type);
                    }
                    return self.string_type;
                }
                SyntaxKind::ForOfStatement => {
                    // checkRightHandSideOfForOf will return undefined if the for-of expression type was
                    // missing properties/signatures required to get its iteratedType (like
                    // [Symbol.iterator] or next). This may be because we accessed properties from anyType,
                    // or it may have led to an error inside getElementTypeOfIterable.
                    return self.check_right_hand_side_of_for_of(grand_parent);
                }
                _ => {}
            }
        } else if is_binding_element(self.ast, declaration) {
            return self.get_type_for_binding_element(declaration);
        }
        let is_property = is_property_declaration(self.ast, declaration)
            && !has_accessor_modifier(self.ast, declaration)
            || is_property_signature_declaration(self.ast, declaration);
        let is_optional = include_optionality && is_optional_declaration(self.ast, declaration);
        // Use type from type annotation if one is present
        let declared_type = self.try_get_type_from_type_node(declaration);
        if is_catch_clause_variable_declaration_or_binding_element(self.ast, declaration) {
            if declared_type.is_some() {
                // If the catch clause is explicitly annotated with any or unknown, accept it, otherwise error.
                // SUBMILLI INTERVENTION (O-96): so is an `Error` class in
                // `submilli` mode, the class the clause filters by
                // (`hook_catch_clause_class`, row `typed-multi-catch`); Go:
                // checker/checker.go:getTypeForVariableLikeDeclaration
                if self
                    .ty(declared_type)
                    .flags
                    .intersects(TypeFlags::ANY_OR_UNKNOWN)
                    || self.hook_catch_clause_class(declared_type)
                {
                    return declared_type;
                }
                return self.error_type;
            }
            // If the catch clause is not explicitly annotated, treat it as though it were explicitly
            // annotated with unknown or any, depending on useUnknownInCatchVariables.
            let pin = if self.use_unknown_in_catch_variables {
                self.unknown_type
            } else {
                self.any_type
            };
            // SUBMILLI INTERVENTION (O-19): in `submilli` mode it is the
            // global `Error` class's instance (`hook_catch_binding_error`,
            // row `catch-binding-error`); Go:
            // checker/checker.go:getTypeForVariableLikeDeclaration
            return self.hook_catch_binding_error(pin);
        }
        if declared_type.is_some() {
            return self.add_optionality_ex(declared_type, is_property, is_optional);
        }
        if self.no_implicit_any
            && is_variable_declaration(self.ast, declaration)
            && !is_binding_pattern(self.ast, declaration.name(self.ast))
            && !self
                .get_combined_modifier_flags_cached(declaration)
                .intersects(ModifierFlags::EXPORT)
            && !declaration.flags(self.ast).intersects(NodeFlags::AMBIENT)
        {
            // If --noImplicitAny is on or the declaration is in a Javascript file,
            // use control flow tracked 'any' type for non-ambient, non-exported var or let variables with no
            // initializer or a 'null' or 'undefined' initializer.
            let initializer = declaration.initializer(self.ast);
            if !self
                .get_combined_node_flags_cached(declaration)
                .intersects(NodeFlags::CONSTANT)
                && (initializer.is_nil() || self.is_null_or_undefined(initializer))
            {
                return self.auto_type;
            }
            // Use control flow tracked 'any[]' type for non-ambient, non-exported variables with an empty array
            // literal initializer.
            if initializer.is_some() && is_empty_array_literal(self.ast, initializer) {
                // SUBMILLI INTERVENTION (O-177): in `submilli` mode an array
                // a reference off row `no-evolving-any`'s closed lists holds
                // (D-884) is declared `unknown[]`, as the flow walk proves no
                // type of it (`hook_held_evolving_array`); Go: checker.go:getTypeForVariableLikeDeclaration
                if let Some(held) = self.hook_held_evolving_array(declaration) {
                    return held;
                }
                return self.auto_array_type;
            }
        }
        if is_parameter_declaration(self.ast, declaration) {
            if declaration.symbol(self.ast).is_nil() {
                // parameters of function types defined in JSDoc in TS files don't have symbols
                return TypeId::NIL;
            }
            let fn_ = declaration.parent(self.ast);
            // For a parameter of a set accessor, use the type of the get accessor if one is present
            if is_set_accessor_declaration(self.ast, fn_) && self.has_bindable_name(fn_) {
                let accessor_symbol = self.get_symbol_of_declaration(declaration.parent(self.ast));
                let getter = get_declaration_of_kind(
                    self.ast,
                    &self.symbols,
                    accessor_symbol,
                    SyntaxKind::GetAccessor,
                );
                if getter.is_some() {
                    let getter_signature = self.get_signature_from_declaration(getter);
                    let this_parameter = self.get_accessor_this_parameter(fn_);
                    if this_parameter.is_some() && declaration == this_parameter {
                        // Use the type from the *getter*
                        debug_assert!(this_parameter.type_(self.ast).is_nil());
                        let getter_this_parameter = self.sig(getter_signature).this_parameter;
                        return self.get_type_of_symbol(getter_this_parameter);
                    }
                    return self.get_return_type_of_signature(getter_signature);
                }
            }
            // Use contextual parameter type if one is available
            let t = if self.sym(declaration.symbol(self.ast)).name == Name::THIS {
                self.get_contextual_this_parameter_type(fn_)
            } else {
                self.get_contextually_typed_parameter_type(declaration)
            };
            if t.is_some() {
                return self.add_optionality_ex(t, false /*isProperty*/, is_optional);
            }
        }
        // Use the type of the initializer expression if one is present and the declaration is
        // not a parameter of a contextually typed function
        if declaration.initializer(self.ast).is_some() {
            let initializer_type = self.check_declaration_initializer(
                declaration,
                check_mode,
                TypeId::NIL, /*contextualType*/
            );
            let t = self.get_widened_literal_type_for_initializer(declaration, initializer_type);
            return self.add_optionality_ex(t, is_property, is_optional);
        }
        if self.no_implicit_any && is_property_declaration(self.ast, declaration) {
            // We have a property declaration with no type annotation or initializer, in noImplicitAny mode or a .js file.
            // Use control flow analysis of this.xxx assignments in the constructor or static block to determine the type of the property.
            if !has_static_modifier(self.ast, declaration) {
                let constructor =
                    find_constructor_declaration(self.ast, declaration.parent(self.ast));
                let t = if constructor.is_some() {
                    self.get_flow_type_in_constructor(declaration.symbol(self.ast), constructor)
                } else if declaration
                    .modifier_flags(self.ast)
                    .intersects(ModifierFlags::AMBIENT)
                {
                    self.get_type_of_property_in_base_class(declaration.symbol(self.ast))
                } else {
                    TypeId::NIL
                };
                if t.is_nil() {
                    return TypeId::NIL;
                }
                return self.add_optionality_ex(t, true /*isProperty*/, is_optional);
            } else {
                let static_blocks: Vec<Node> = declaration
                    .parent(self.ast)
                    .members(self.ast)
                    .iter()
                    .filter(|&m| is_class_static_block_declaration(self.ast, m))
                    .collect();
                let t = if !static_blocks.is_empty() {
                    self.get_flow_type_in_static_blocks(
                        declaration.symbol(self.ast),
                        &static_blocks,
                    )
                } else if declaration
                    .modifier_flags(self.ast)
                    .intersects(ModifierFlags::AMBIENT)
                {
                    self.get_type_of_property_in_base_class(declaration.symbol(self.ast))
                } else {
                    TypeId::NIL
                };
                if t.is_nil() {
                    return TypeId::NIL;
                }
                return self.add_optionality_ex(t, true /*isProperty*/, is_optional);
            }
        }
        // If the declaration specifies a binding pattern and is not a parameter of a contextually
        // typed function, use the type implied by the binding pattern
        if is_binding_pattern(self.ast, declaration.name(self.ast)) {
            return self.get_type_from_binding_pattern(
                declaration.name(self.ast),
                false, /*includePatternInType*/
                true,  /*reportErrors*/
            );
        }
        // No type specified and nothing can be inferred
        TypeId::NIL
    }
    // Go: checker/checker.go:17205 checkDeclarationInitializer
    pub fn check_declaration_initializer(
        &mut self,
        declaration: Node,
        check_mode: CheckMode,
        contextual_type: TypeId,
    ) -> TypeId {
        let initializer = declaration.initializer(self.ast);
        let mut t = self.get_quick_type_of_expression(initializer);
        if t.is_nil() {
            if contextual_type.is_some() {
                t = self.check_expression_with_contextual_type(
                    initializer,
                    contextual_type,
                    InferenceContextId::NIL, /*inferenceContext*/
                    check_mode,
                );
            } else {
                t = self.check_expression_cached_ex(initializer, check_mode);
            }
        }
        if is_parameter_declaration(self.ast, get_root_declaration(self.ast, declaration)) {
            let name = declaration.name(self.ast);
            match name.kind(self.ast) {
                SyntaxKind::ObjectBindingPattern => {
                    if self.is_object_literal_type(t) {
                        return self.pad_object_literal_type(t, name);
                    }
                }
                SyntaxKind::ArrayBindingPattern => {
                    if self.is_tuple_type(t) {
                        return self.pad_tuple_type(t, name);
                    }
                }
                _ => {}
            }
        }
        t
    }

    // Go: checker/checker.go:17231 padObjectLiteralType
    pub fn pad_object_literal_type(&mut self, t: TypeId, pattern: Node) -> TypeId {
        let mut missing_elements: Vec<Node> = Vec::new();
        for e in pattern.elements(self.ast).iter() {
            if has_dot_dot_dot_token(self.ast, e) {
                continue;
            }
            let name = self.get_property_name_from_binding_element(e);
            if name != INTERNAL_SYMBOL_NAME_MISSING
                && self
                    .get_property_of_type(t, &self.ast.names.intern(&name))
                    .is_nil()
            {
                missing_elements.push(e);
            }
        }
        if missing_elements.is_empty() {
            return t;
        }
        let members = self.symbols.new_table();
        let props = self.get_properties_of_object_type(t).to_vec();
        for prop in props {
            let prop_name = self.sym(prop).name.clone();
            self.symbols.set(members, &prop_name, prop);
        }
        for e in missing_elements {
            let name = self.get_property_name_from_binding_element(e);
            let symbol = self.new_symbol(
                SymbolFlags::PROPERTY | SymbolFlags::OPTIONAL,
                self.ast.names.intern(&name),
            );
            // Go reads the links (and gives the id) before the right side.
            self.value_symbol_links.get_by_id(&self.symbols, symbol);
            let resolved_type = self.get_type_from_binding_element(
                e, false, /*includePatternInType*/
                true,  /*reportErrors*/
            );
            self.value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type = resolved_type;
            let symbol_name = self.sym(symbol).name.clone();
            self.symbols.set(members, &symbol_name, symbol);
        }
        let t_symbol = self.ty(t).symbol;
        let index_infos = self.get_index_infos_of_type(t).to_vec();
        let result = self.new_anonymous_type(t_symbol, members, &[], &[], &index_infos);
        let object_flags = self.ty(t).object_flags;
        self.ty_mut(result).object_flags = object_flags;
        result
    }

    // Go: checker/checker.go:17259 getPropertyNameFromBindingElement
    pub fn get_property_name_from_binding_element(&mut self, e: Node) -> String {
        let expr_type = self.get_literal_type_from_property_name(e.property_name_or_name(self.ast));
        if self.is_type_usable_as_property_name(expr_type) {
            return self.get_property_name_from_type(expr_type);
        }
        INTERNAL_SYMBOL_NAME_MISSING.to_string()
    }

    // Go: checker/checker.go:17267 padTupleType
    pub fn pad_tuple_type(&mut self, t: TypeId, pattern: Node) -> TypeId {
        let pattern_elements = pattern.elements(self.ast);
        if self
            .target_tuple_type(t)
            .combined_flags
            .intersects(ElementFlags::VARIABLE)
            || self.get_type_reference_arity(t) as usize >= pattern_elements.len()
        {
            return t;
        }
        let mut element_types: Vec<TypeId> = self.get_element_types(t).to_vec();
        let mut element_infos: Vec<TupleElementInfo> =
            self.target_tuple_type(t).element_infos.clone();
        let mut i = self.get_type_reference_arity(t) as usize;
        while i < pattern_elements.len() {
            let e = pattern_elements.get(i);
            if i < pattern_elements.len() - 1
                || !(is_binding_element(self.ast, e) && has_dot_dot_dot_token(self.ast, e))
            {
                let mut element_type = self.any_type;
                if !is_omitted_expression(self.ast, e) && self.has_default_value(e) {
                    element_type = self.get_type_from_binding_element(
                        e, false, /*includePatternInType*/
                        false, /*reportErrors*/
                    );
                }
                element_types.push(element_type);
                element_infos.push(TupleElementInfo {
                    flags: ElementFlags::OPTIONAL,
                    labeled_declaration: Node::NIL,
                });
                if !is_omitted_expression(self.ast, e) && !self.has_default_value(e) {
                    let any_type = self.any_type;
                    self.report_implicit_any(e, any_type, WideningKind::NORMAL);
                }
            }
            i += 1;
        }
        let readonly = self.target_tuple_type(t).readonly;
        self.create_tuple_type_ex(&element_types, &element_infos, readonly)
    }

    // Go: checker/checker.go:17306 getWidenedLiteralTypeForInitializer
    pub fn get_widened_literal_type_for_initializer(
        &mut self,
        declaration: Node,
        t: TypeId,
    ) -> TypeId {
        if self
            .get_combined_node_flags_cached(declaration)
            .intersects(NodeFlags::CONSTANT)
            || is_declaration_readonly(self.ast, declaration)
        {
            return t;
        }
        self.get_widened_literal_type(t)
    }

    // Go: checker/checker.go:17313 getTypeOfFuncClassEnumModule
    pub fn get_type_of_func_class_enum_module(&mut self, symbol: SymbolId) -> TypeId {
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
            .is_nil()
        {
            let t = self.get_type_of_func_class_enum_module_worker(symbol);
            // PORT: Go assigns through the links pointer taken before the
            // worker call; re-fetch the record here.
            self.value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type = t;
        }
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
    }

    // Go: checker/checker.go:17321 getTypeOfFuncClassEnumModuleWorker
    pub fn get_type_of_func_class_enum_module_worker(&mut self, symbol: SymbolId) -> TypeId {
        let flags = self.sym(symbol).flags;
        if flags.intersects(SymbolFlags::MODULE) && self.is_shorthand_ambient_module_symbol(symbol)
        {
            return self.any_type;
        }
        let t = self.new_object_type(ObjectFlags::ANONYMOUS, symbol);
        if flags.intersects(SymbolFlags::CLASS) {
            let base_type_variable = self.get_base_type_variable_of_class(symbol);
            if base_type_variable.is_some() {
                return self.get_intersection_type(&[t, base_type_variable]);
            }
            return t;
        }
        if self.strict_null_checks && flags.intersects(SymbolFlags::OPTIONAL) {
            return self.get_optional_type(t, true /*isProperty*/);
        }
        t
    }

    // Go: checker/checker.go:17345 getBaseTypeVariableOfClass
    pub fn get_base_type_variable_of_class(&mut self, symbol: SymbolId) -> TypeId {
        let declared = self.get_declared_type_of_class_or_interface(symbol);
        let base_constructor_type = self.get_base_constructor_type_of_class(declared);
        let flags = self.ty(base_constructor_type).flags;
        if flags.intersects(TypeFlags::TYPE_VARIABLE) {
            return base_constructor_type;
        } else if flags.intersects(TypeFlags::INTERSECTION) {
            let types = self.ty(base_constructor_type).types_list();
            for t in types {
                if self.ty(t).flags.intersects(TypeFlags::TYPE_VARIABLE) {
                    return t;
                }
            }
            return TypeId::NIL;
        }
        TypeId::NIL
    }

    /**
     * The base constructor of a class can resolve to
     * * undefinedType if the class has no extends clause,
     * * errorType if an error occurred during resolution of the extends expression,
     * * nullType if the extends expression is the null value,
     * * anyType if the extends expression has type any, or
     * * an object type with at least one construct signature.
     */
    // Go: checker/checker.go:17366 getBaseConstructorTypeOfClass
    pub fn get_base_constructor_type_of_class(&mut self, t: TypeId) -> TypeId {
        let resolved = self
            .ty(t)
            .as_interface_type()
            .resolved_base_constructor_type;
        if resolved.is_some() {
            return resolved;
        }
        let base_type_node = self.get_base_type_node_of_class(t);
        if base_type_node.is_nil() {
            let undefined_type = self.undefined_type;
            self.ty_mut(t)
                .as_interface_type_mut()
                .resolved_base_constructor_type = undefined_type;
            return undefined_type;
        }
        if !self.push_type_resolution(
            t.into(),
            TypeSystemPropertyName::RESOLVED_BASE_CONSTRUCTOR_TYPE,
        ) {
            return self.error_type;
        }
        let base_constructor_type = self.check_expression(base_type_node.expression(self.ast));
        if self
            .ty(base_constructor_type)
            .flags
            .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
        {
            // Resolving the members of a class requires us to resolve the base class of that class.
            // We force resolution here such that we catch circularities now.
            self.resolve_structured_type_members(base_constructor_type);
        }
        if !self.pop_type_resolution() {
            let t_symbol = self.ty(t).symbol;
            let value_declaration = self.sym(t_symbol).value_declaration;
            let symbol_string = self.symbol_to_string(t_symbol);
            self.error(
                value_declaration,
                diag::X_0_is_referenced_directly_or_indirectly_in_its_own_base_expression,
                args![symbol_string],
            );
            if self
                .ty(t)
                .as_interface_type()
                .resolved_base_constructor_type
                .is_nil()
            {
                let error_type = self.error_type;
                self.ty_mut(t)
                    .as_interface_type_mut()
                    .resolved_base_constructor_type = error_type;
            }
            return self
                .ty(t)
                .as_interface_type()
                .resolved_base_constructor_type;
        }
        if !self
            .ty(base_constructor_type)
            .flags
            .intersects(TypeFlags::ANY)
            && base_constructor_type != self.null_widening_type
            && !self.is_constructor_type(base_constructor_type)
        {
            // PORT: Go calls `c.error` (which adds the diagnostic) and then
            // mutates the returned `*ast.Diagnostic` with `AddRelatedInfo`.
            // Diagnostics are owned values here, so the related info is
            // attached first and the diagnostic is added afterwards. `c.error`
            // is exactly `NewDiagnosticForNode` + `addDiagnostic`, and the
            // diagnostics collection keeps its entries sorted, so the result
            // is the same.
            let type_string = self.type_to_string(base_constructor_type);
            let mut err = new_diagnostic_for_node(
                self.ast,
                base_type_node.expression(self.ast),
                diag::Type_0_is_not_a_constructor_function_type,
                args![type_string],
            );
            if self
                .ty(base_constructor_type)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
            {
                let constraint = self.get_constraint_from_type_parameter(base_constructor_type);
                let mut ctor_return = self.unknown_type;
                if constraint.is_some() {
                    let ctor_sigs = self
                        .get_signatures_of_type(constraint, SignatureKind::CONSTRUCT)
                        .to_vec();
                    if !ctor_sigs.is_empty() {
                        ctor_return = self.get_return_type_of_signature(ctor_sigs[0]);
                    }
                }
                let base_symbol = self.ty(base_constructor_type).symbol;
                let declarations = self.sym(base_symbol).declarations.clone();
                if !declarations.is_empty() {
                    let symbol_string = self.symbol_to_string(base_symbol);
                    let ctor_return_string = self.type_to_string(ctor_return);
                    err.add_related_info(Some(create_diagnostic_for_node(
                        self.ast,
                        declarations[0],
                        diag::Did_you_mean_for_0_to_be_constrained_to_type_new_args_Colon_any_1,
                        args![symbol_string, ctor_return_string],
                    )));
                }
            }
            self.add_diagnostic(err);
            if self
                .ty(t)
                .as_interface_type()
                .resolved_base_constructor_type
                .is_nil()
            {
                let error_type = self.error_type;
                self.ty_mut(t)
                    .as_interface_type_mut()
                    .resolved_base_constructor_type = error_type;
            }
            return self
                .ty(t)
                .as_interface_type()
                .resolved_base_constructor_type;
        }
        if self
            .ty(t)
            .as_interface_type()
            .resolved_base_constructor_type
            .is_nil()
        {
            self.ty_mut(t)
                .as_interface_type_mut()
                .resolved_base_constructor_type = base_constructor_type;
        }
        self.ty(t)
            .as_interface_type()
            .resolved_base_constructor_type
    }

    // Go: checker/checker.go:17418 isFunctionType
    pub fn is_function_type(&mut self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(TypeFlags::OBJECT)
            && !self
                .get_signatures_of_type(t, SignatureKind::CALL)
                .is_empty()
    }

    // Go: checker/checker.go:17422 isConstructorType
    pub fn is_constructor_type(&mut self, t: TypeId) -> bool {
        if !self
            .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
            .is_empty()
        {
            return true;
        }
        if self.ty(t).flags.intersects(TypeFlags::TYPE_VARIABLE) {
            let constraint = self.get_base_constraint_of_type(t);
            return constraint.is_some() && self.is_mixin_constructor_type(constraint);
        }
        false
    }

    // A type is a mixin constructor if it has a single construct signature taking no type parameters and a single
    // rest parameter of type any[].
    // Go: checker/checker.go:17435 isMixinConstructorType
    pub fn is_mixin_constructor_type(&mut self, t: TypeId) -> bool {
        let signatures = self
            .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
            .to_vec();
        if signatures.len() == 1 {
            let s = signatures[0];
            if self.sig(s).type_parameters.is_empty()
                && self.sig(s).parameters.len() == 1
                && self.signature_has_rest_parameter(s)
            {
                let param = self.sig(s).parameters[0];
                let param_type = self.get_type_of_parameter(param);
                return self.is_type_any(param_type)
                    || self.get_element_type_of_array_type(param_type) == self.any_type;
            }
        }
        false
    }

    // Go: checker/checker.go:17447 signatureHasRestParameter
    // PORT: Go package function on `*Signature`; it reads signature data, so
    // it is a `Checker` method taking the handle.
    pub fn signature_has_rest_parameter(&self, sig: SignatureId) -> bool {
        self.sig(sig)
            .flags
            .intersects(SignatureFlags::HAS_REST_PARAMETER)
    }

    // Go: checker/checker.go:17451 getTypeOfParameter
    pub fn get_type_of_parameter(&mut self, symbol: SymbolId) -> TypeId {
        let declaration = self.sym(symbol).value_declaration;
        let t = self.get_type_of_symbol(symbol);
        let is_optional = self.parameter_declaration_is_optional(symbol, declaration);
        self.add_optionality_ex(t, false, is_optional)
    }

    /// The declaration test of Go `getTypeOfParameter`.
    ///
    /// PORT: memo, no Go counterpart. The test reads only the AST of the
    /// symbol's `value_declaration`, which does not change once the symbol is
    /// a signature parameter, so it runs once per symbol and the result is in
    /// `ValueSymbolLinks::optional_parameter`. The record is the one
    /// `get_type_of_symbol` has just read. When it has no record (a symbol
    /// with an error type), the test runs with no memo, so no record is added
    /// that `value_symbol_links.has` could see. Go reads no links here, so
    /// the read gives no symbol id (`try_get_without_id`).
    fn parameter_declaration_is_optional(&mut self, symbol: SymbolId, declaration: Node) -> bool {
        let test = |d: Node| {
            d.is_some()
                && (d.initializer(self.ast).is_some() || is_optional_declaration(self.ast, d))
        };
        match self
            .value_symbol_links
            .try_get_without_id(symbol)
            .map(|links| links.optional_parameter)
        {
            Some(Tristate::Unknown) => {
                let optional = test(declaration);
                self.value_symbol_links
                    .get_by_id(&self.symbols, symbol)
                    .optional_parameter = bool_to_tristate(optional);
                optional
            }
            Some(memo) => {
                debug_assert_eq!(memo.is_true(), test(declaration));
                memo.is_true()
            }
            None => test(declaration),
        }
    }

    // Go: checker/checker.go:18110 checkRightHandSideOfForOf
    pub fn check_right_hand_side_of_for_of(&mut self, statement: Node) -> TypeId {
        let use_ = if statement.await_modifier(self.ast).is_some() {
            IterationUse::FOR_AWAIT_OF
        } else {
            IterationUse::FOR_OF
        };
        let expression_type = self.check_non_null_expression(statement.expression(self.ast));
        let undefined_type = self.undefined_type;
        self.check_iterated_type_or_element_type(
            use_,
            expression_type,
            undefined_type,
            statement.expression(self.ast),
        )
    }

    // Return the inferred type for a binding element
    // Go: checker/checker.go:18116 getTypeForBindingElement
    pub fn get_type_for_binding_element(&mut self, declaration: Node) -> TypeId {
        let check_mode = if has_dot_dot_dot_token(self.ast, declaration) {
            CheckMode::REST_BINDING_ELEMENT
        } else {
            CheckMode::NORMAL
        };
        let parent_type = self.get_type_for_binding_element_parent(
            declaration.parent(self.ast).parent(self.ast),
            check_mode,
        );
        if parent_type.is_some() {
            return self.get_binding_element_type_from_parent_type(
                declaration,
                parent_type,
                false, /*noTupleBoundsCheck*/
            );
        }
        TypeId::NIL
    }

    // Return the type of a binding element parent. We check SymbolLinks first to see if a type has been
    // assigned by contextual typing.
    // Go: checker/checker.go:18127 getTypeForBindingElementParent
    pub fn get_type_for_binding_element_parent(
        &mut self,
        node: Node,
        check_mode: CheckMode,
    ) -> TypeId {
        if check_mode == CheckMode::NORMAL {
            // We can use a cached resolved type if no optionality was included in that type.
            let symbol = self.get_symbol_of_declaration(node);
            if symbol.is_some() {
                let resolved_type = self
                    .value_symbol_links
                    .get_by_id(&self.symbols, symbol)
                    .resolved_type;
                if resolved_type.is_some()
                    && !(self.strict_null_checks && is_optional_declaration(self.ast, node))
                {
                    return resolved_type;
                }
            }
        }
        // SUBMILLI INTERVENTION (D-1178): the check of the pattern's
        // initializer for the type of a rest element (`{ a, ...r } = t`),
        // where a generic value is not read at its constraint, replaces no
        // record of the initializer's own check; nothing in `pin` mode, and
        // the type is unchanged; Go: checker.go:getTypeForBindingElementParent
        if check_mode.intersects(CheckMode::REST_BINDING_ELEMENT) {
            return self.implying(node.initializer(self.ast), |checker| {
                checker.get_type_for_variable_like_declaration(
                    node, false, /*includeOptionality*/
                    check_mode,
                )
            });
        }
        self.get_type_for_variable_like_declaration(
            node, false, /*includeOptionality*/
            check_mode,
        )
    }
    // Go: checker/checker.go:18139 getBindingElementTypeFromParentType
    pub fn get_binding_element_type_from_parent_type(
        &mut self,
        declaration: Node,
        parent_type: TypeId,
        no_tuple_bounds_check: bool,
    ) -> TypeId {
        let mut parent_type = parent_type;
        // If an any type was inferred for parent, infer that for the binding element
        if self.is_type_any(parent_type) {
            return parent_type;
        }
        let pattern = declaration.parent(self.ast);
        // Relax null check on ambient destructuring parameters, since the parameters have no implementation and are just documentation
        if self.strict_null_checks
            && declaration.flags(self.ast).intersects(NodeFlags::AMBIENT)
            && is_part_of_parameter_declaration(self.ast, declaration)
        {
            parent_type = self.get_non_nullable_type(parent_type);
        } else if self.strict_null_checks
            && pattern.parent(self.ast).initializer(self.ast).is_some()
            && {
                let init_type =
                    self.get_type_of_initializer(pattern.parent(self.ast).initializer(self.ast));
                !self.has_type_facts(init_type, TypeFacts::EQ_UNDEFINED)
            }
        {
            parent_type = self.get_type_with_facts(parent_type, TypeFacts::NE_UNDEFINED);
        }
        let access_flags = AccessFlags::EXPRESSION_POSITION
            | if no_tuple_bounds_check || self.has_default_value(declaration) {
                AccessFlags::ALLOW_MISSING
            } else {
                AccessFlags::NONE
            };
        let t: TypeId;
        match pattern.kind(self.ast) {
            SyntaxKind::ObjectBindingPattern => {
                if has_dot_dot_dot_token(self.ast, declaration) {
                    parent_type = self.get_reduced_type(parent_type);
                    if self.ty(parent_type).flags.intersects(TypeFlags::UNKNOWN)
                        || !self.is_valid_spread_type(parent_type)
                    {
                        self.error(
                            declaration,
                            diag::Rest_types_may_only_be_created_from_object_types,
                            args![],
                        );
                        return self.error_type;
                    }
                    let elements = pattern.elements(self.ast);
                    let mut literal_members: Vec<Node> = Vec::with_capacity(elements.len());
                    for element in elements {
                        if !has_dot_dot_dot_token(self.ast, element) {
                            let name = element.property_name_or_name(self.ast);
                            literal_members.push(name);
                        }
                    }
                    t = self.get_rest_type(
                        parent_type,
                        &literal_members,
                        declaration.symbol(self.ast),
                    );
                } else {
                    // Use explicitly specified property name ({ p: xxx } form), or otherwise the implied name ({ p } form)
                    let name = declaration.property_name_or_name(self.ast);
                    let index_type = self.get_literal_type_from_property_name(name);
                    let declared_type = self.get_indexed_access_type_ex(
                        parent_type,
                        index_type,
                        access_flags,
                        name,
                        None,
                    );
                    t = self.get_flow_type_of_destructuring(declaration, declared_type);
                }
            }
            SyntaxKind::ArrayBindingPattern => {
                // This elementType will be used if the specific property corresponding to this index is not
                // present (aka the tuple element property). This call also checks that the parentType is in
                // fact an iterable or array (depending on target language).
                let use_ = IterationUse::DESTRUCTURING
                    | if has_dot_dot_dot_token(self.ast, declaration) {
                        IterationUse(0)
                    } else {
                        IterationUse::POSSIBLY_OUT_OF_BOUNDS
                    };
                let undefined_type = self.undefined_type;
                let element_type = self.check_iterated_type_or_element_type(
                    use_,
                    parent_type,
                    undefined_type,
                    pattern,
                );
                let index: i32 = pattern
                    .elements(self.ast)
                    .to_vec()
                    .iter()
                    .position(|&e| e == declaration)
                    .map_or(-1, |i| i as i32);
                if has_dot_dot_dot_token(self.ast, declaration) {
                    // If the parent is a tuple type, the rest element has a tuple type of the
                    // remaining tuple element types. Otherwise, the rest element has an array type with same
                    // element type as the parent type.
                    let base_constraint =
                        self.map_type(parent_type, &mut |c: &mut Checker, t: TypeId| {
                            if c.ty(t)
                                .flags
                                .intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
                            {
                                return c.get_base_constraint_or_type(t);
                            }
                            t
                        });
                    if self.every_type(base_constraint, &mut |c: &mut Checker, t: TypeId| {
                        c.is_tuple_type(t)
                    }) {
                        t = self.map_type(base_constraint, &mut |c: &mut Checker, t: TypeId| {
                            c.slice_tuple_type(t, index, 0)
                        });
                    } else {
                        t = self.create_array_type(element_type);
                    }
                } else if self.is_array_like_type(parent_type) {
                    let index_type =
                        self.get_number_literal_type(crate::jsnum::Number(f64::from(index)));
                    let mut declared_type = self.get_indexed_access_type_or_undefined(
                        parent_type,
                        index_type,
                        access_flags,
                        declaration.name(self.ast),
                        None,
                    );
                    if declared_type.is_nil() {
                        declared_type = self.error_type;
                    }
                    t = self.get_flow_type_of_destructuring(declaration, declared_type);
                } else {
                    t = element_type;
                }
            }
            _ => panic!("Unhandled case in getBindingElementTypeFromParentType"),
        }
        if declaration.initializer(self.ast).is_nil() {
            return t;
        }
        if walk_up_binding_elements_and_patterns(self.ast, declaration)
            .type_(self.ast)
            .is_some()
        {
            // In strict null checking mode, if a default value of a non-undefined type is specified, remove
            // undefined from the final type.
            if self.strict_null_checks {
                let init_type =
                    self.check_declaration_initializer(declaration, CheckMode::NORMAL, TypeId::NIL);
                if !self.has_type_facts(init_type, TypeFacts::IS_UNDEFINED) {
                    return self.get_non_undefined_type(t);
                }
            }
            return t;
        }
        let non_undefined = self.get_non_undefined_type(t);
        let init_type =
            self.check_declaration_initializer(declaration, CheckMode::NORMAL, TypeId::NIL);
        // SUBMILLI INTERVENTION (O-20): what this union drops is noted at the
        // pattern's name, whose default is its operand, and not at the node
        // that asked for the type first (`uniting_at`, `profile::absorbed`,
        // D-1966); Go: checker/checker.go:getBindingElementTypeFromParentType
        let union = self.uniting_at(declaration, |c| {
            c.get_union_type_ex(
                &[non_undefined, init_type],
                UnionReduction::SUBTYPE,
                None,
                TypeId::NIL,
            )
        });
        self.get_widened_literal_type_for_initializer(declaration, union)
    }

    // Go: checker/checker.go:18224 getRestType
    pub fn get_rest_type(
        &mut self,
        source: TypeId,
        properties: &[Node],
        symbol: SymbolId,
    ) -> TypeId {
        let source = self.filter_type(source, &mut |c: &mut Checker, t: TypeId| {
            !c.ty(t).flags.intersects(TypeFlags::NULLABLE)
        });
        if self.ty(source).flags.intersects(TypeFlags::NEVER) {
            return self.empty_object_type;
        }
        if self.ty(source).flags.intersects(TypeFlags::UNION) {
            return self.map_type(source, &mut |c: &mut Checker, t: TypeId| {
                c.get_rest_type(t, properties, symbol)
            });
        }
        // SUBMILLI INTERVENTION (D-1526): a key reads the object rest of the
        // value of `Object.assign` as it reads the value
        // (`hook_copy_of_assign`, row `object-assign-record-source`, O-596);
        // Go: checker/checker.go:getRestType
        if let Some(rest) = self.hook_copy_of_assign([source], |c, [source]| {
            c.get_rest_type(source, properties, symbol)
        }) {
            return rest;
        }
        let mut literal_types: Vec<TypeId> = Vec::with_capacity(properties.len());
        for &p in properties {
            literal_types.push(self.get_literal_type_from_property_name(p));
        }
        let mut omit_key_type = self.get_union_type(&literal_types);
        let mut spreadable_properties: Vec<SymbolId> = Vec::new();
        let mut unspreadable_to_rest_keys: Vec<TypeId> = Vec::new();
        for prop in self.get_properties_of_type(source) {
            let literal_type_from_property = self.get_literal_type_from_property(
                prop,
                TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                false,
            );
            if !self.is_type_assignable_to(literal_type_from_property, omit_key_type)
                && !self
                    .get_declaration_modifier_flags_from_symbol(prop)
                    .intersects(ModifierFlags::PRIVATE | ModifierFlags::PROTECTED)
                && self.is_spreadable_property(prop)
            {
                spreadable_properties.push(prop);
            } else {
                unspreadable_to_rest_keys.push(literal_type_from_property);
            }
        }
        if self.is_generic_object_type(source) || self.is_generic_index_type(omit_key_type) {
            if !unspreadable_to_rest_keys.is_empty() {
                // If the type we're spreading from has properties that cannot
                // be spread into the rest type (e.g. getters, methods), ensure
                // they are explicitly omitted, as they would in the non-generic case.
                let mut types = vec![omit_key_type];
                types.extend(unspreadable_to_rest_keys.iter().copied());
                omit_key_type = self.get_union_type(&types);
            }
            if self.ty(omit_key_type).flags.intersects(TypeFlags::NEVER) {
                return source;
            }
            let omit_type_alias = (self.get_global_omit_symbol.clone())(self);
            if omit_type_alias.is_nil() {
                return self.error_type;
            }
            return self.get_type_alias_instantiation(
                omit_type_alias,
                &[source, omit_key_type],
                None,
            );
        }
        let members = self.symbols.new_table();
        for prop in spreadable_properties {
            let spread = self.get_spread_symbol(prop, false /*readonly*/);
            let name = self.sym(prop).name.clone();
            self.symbols.set(members, &name, spread);
        }
        let index_infos = self.get_index_infos_of_type(source);
        let result = self.new_anonymous_type(symbol, members, &[], &[], &index_infos);
        self.ty_mut(result).object_flags |= ObjectFlags::OBJECT_REST_TYPE;
        result
    }

    // Determine the control flow type associated with a destructuring declaration or assignment. The following
    // forms of destructuring are possible:
    //
    //	let { x } = obj;  // BindingElement
    //	let [ x ] = obj;  // BindingElement
    //	{ x } = obj;      // ShorthandPropertyAssignment
    //	{ x: v } = obj;   // PropertyAssignment
    //	[ x ] = obj;      // Expression
    //
    // We construct a synthetic element access expression corresponding to 'obj.x' such that the control
    // flow analyzer doesn't have to handle all the different syntactic forms.
    // Go: checker/checker.go:18281 getFlowTypeOfDestructuring
    pub fn get_flow_type_of_destructuring(&mut self, node: Node, declared_type: TypeId) -> TypeId {
        let reference = self.get_synthetic_element_access(node);
        if reference.is_some() {
            return self.get_flow_type_of_reference(reference, declared_type);
        }
        declared_type
    }

    // Go: checker/checker.go:18289 getSyntheticElementAccess
    pub fn get_synthetic_element_access(&mut self, node: Node) -> Node {
        let parent_access = self.get_parent_element_access(node);
        if parent_access.is_some() && get_flow_node_of_node(self.ast, parent_access).is_some() {
            let (prop_name, ok) = self.get_destructuring_property_name(node);
            if ok {
                let literal = self.factory.new_string_literal(prop_name, TokenFlags::NONE);
                set_node_loc(self.ast, literal, node.loc(self.ast));
                let mut lhs_expr = parent_access;
                if !is_left_hand_side_expression(self.ast, parent_access) {
                    lhs_expr = self.factory.new_parenthesized_expression(parent_access);
                    set_node_loc(self.ast, lhs_expr, node.loc(self.ast));
                }
                let result = self.factory.new_element_access_expression(
                    lhs_expr,
                    Node::NIL,
                    literal,
                    NodeFlags::NONE,
                );
                set_node_loc(self.ast, result, node.loc(self.ast));
                set_node_parent(self.ast, literal, result);
                set_node_parent(self.ast, result, node);
                if lhs_expr != parent_access {
                    set_node_parent(self.ast, lhs_expr, result);
                }
                set_node_flow_node(
                    self.ast,
                    result,
                    get_flow_node_of_node(self.ast, parent_access),
                );
                return result;
            }
        }
        Node::NIL
    }

    // Go: checker/checker.go:18314 getParentElementAccess
    pub fn get_parent_element_access(&mut self, node: Node) -> Node {
        let ancestor = node.parent(self.ast).parent(self.ast);
        match ancestor.kind(self.ast) {
            SyntaxKind::BindingElement | SyntaxKind::PropertyAssignment => {
                self.get_synthetic_element_access(ancestor)
            }
            SyntaxKind::ArrayLiteralExpression => {
                self.get_synthetic_element_access(node.parent(self.ast))
            }
            SyntaxKind::VariableDeclaration => ancestor.initializer(self.ast),
            SyntaxKind::BinaryExpression => ancestor.right(self.ast),
            _ => Node::NIL,
        }
    }

    // Return the type implied by a binding pattern. This is the type implied purely by the binding pattern itself
    // and without regard to its context (i.e. without regard any type annotation or initializer associated with the
    // declaration in which the binding pattern is contained). For example, the implied type of [x, y] is [any, any]
    // and the implied type of { x, y: z = 1 } is { x: any; y: number; }. The type implied by a binding pattern is
    // used as the contextual type of an initializer associated with the binding pattern. Also, for a destructuring
    // parameter with no type annotation or initializer, the type implied by the binding pattern becomes the type of
    // the parameter.
    // Go: checker/checker.go:18336 getTypeFromBindingPattern
    pub fn get_type_from_binding_pattern(
        &mut self,
        pattern: Node,
        include_pattern_in_type: bool,
        report_errors: bool,
    ) -> TypeId {
        if include_pattern_in_type {
            self.contextual_binding_patterns.push(pattern);
        }
        let result = if is_object_binding_pattern(self.ast, pattern) {
            self.get_type_from_object_binding_pattern(
                pattern,
                include_pattern_in_type,
                report_errors,
            )
        } else {
            self.get_type_from_array_binding_pattern(
                pattern,
                include_pattern_in_type,
                report_errors,
            )
        };
        if include_pattern_in_type {
            self.contextual_binding_patterns.pop();
        }
        result
    }

    // Return the type implied by an object binding pattern
    // Go: checker/checker.go:18353 getTypeFromObjectBindingPattern
    pub fn get_type_from_object_binding_pattern(
        &mut self,
        pattern: Node,
        include_pattern_in_type: bool,
        report_errors: bool,
    ) -> TypeId {
        let members = self.symbols.new_table();
        let mut string_index_info = IndexInfoId::NIL;
        let mut object_flags =
            ObjectFlags::OBJECT_LITERAL | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL;
        for e in pattern.elements(self.ast) {
            let name = e.property_name_or_name(self.ast);
            if has_dot_dot_dot_token(self.ast, e) {
                let (string_type, any_type) = (self.string_type, self.any_type);
                string_index_info = self.new_index_info(
                    string_type,
                    any_type,
                    false, /*isReadonly*/
                    Node::NIL,
                    &[],
                );
                continue;
            }
            let expr_type = self.get_literal_type_from_property_name(name);
            if !self.is_type_usable_as_property_name(expr_type) {
                // do not include computed properties in the implied type
                object_flags |= ObjectFlags::OBJECT_LITERAL_PATTERN_WITH_COMPUTED_PROPERTIES;
                continue;
            }
            let text = self.get_property_name_from_type(expr_type);
            let flags = SymbolFlags::PROPERTY
                | if e.initializer(self.ast).is_some() {
                    SymbolFlags::OPTIONAL
                } else {
                    SymbolFlags::NONE
                };
            let symbol = self.new_symbol(flags, self.ast.names.intern(&text));
            // Go reads the links (and gives the id) before the right side.
            self.value_symbol_links.get_by_id(&self.symbols, symbol);
            let resolved_type =
                self.get_type_from_binding_element(e, include_pattern_in_type, report_errors);
            self.value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type = resolved_type;
            let symbol_name = self.sym(symbol).name.clone();
            self.symbols.set(members, &symbol_name, symbol);
        }
        let index_infos: Vec<IndexInfoId> = if string_index_info.is_some() {
            vec![string_index_info]
        } else {
            Vec::new()
        };
        let result = self.new_anonymous_type(SymbolId::NIL, members, &[], &[], &index_infos);
        self.ty_mut(result).object_flags |= object_flags;
        if include_pattern_in_type {
            self.pattern_for_type.insert(result, pattern);
            self.ty_mut(result).object_flags |= ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL;
        }
        result
    }

    // Return the type implied by an array binding pattern
    // Go: checker/checker.go:18389 getTypeFromArrayBindingPattern
    pub fn get_type_from_array_binding_pattern(
        &mut self,
        pattern: Node,
        include_pattern_in_type: bool,
        report_errors: bool,
    ) -> TypeId {
        let elements = pattern.elements(self.ast).to_vec();
        let last_element = elements.last().copied().unwrap_or(Node::NIL);
        let mut rest_element = Node::NIL;
        if last_element.is_some()
            && is_binding_element(self.ast, last_element)
            && has_dot_dot_dot_token(self.ast, last_element)
        {
            rest_element = last_element;
        }
        if elements.is_empty() || elements.len() == 1 && rest_element.is_some() {
            let any_type = self.any_type;
            return self.create_iterable_type(any_type);
        }
        // Go: core.FindLastIndex(...) + 1
        let mut min_length: usize = 0;
        for i in (0..elements.len()).rev() {
            let e = elements[i];
            if !(e == rest_element || e.name(self.ast).is_nil() || self.has_default_value(e)) {
                min_length = i + 1;
                break;
            }
        }
        let mut element_types: Vec<TypeId> = vec![TypeId::NIL; elements.len()];
        let mut element_infos: Vec<TupleElementInfo> =
            vec![TupleElementInfo::default(); elements.len()];
        for (i, &e) in elements.iter().enumerate() {
            let t = if e.name(self.ast).is_nil() {
                self.any_type
            } else {
                self.get_type_from_binding_element(e, include_pattern_in_type, report_errors)
            };
            let flags = if e == rest_element {
                ElementFlags::REST
            } else if i >= min_length {
                ElementFlags::OPTIONAL
            } else {
                ElementFlags::REQUIRED
            };
            element_types[i] = t;
            element_infos[i] = TupleElementInfo {
                flags,
                ..Default::default()
            };
        }
        let mut result = self.create_tuple_type_ex(&element_types, &element_infos, false);
        if include_pattern_in_type {
            result = self.clone_type_reference(result);
            self.pattern_for_type.insert(result, pattern);
            self.ty_mut(result).object_flags |= ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL;
        }
        result
    }

    // Return the type implied by a binding pattern element. This is the type of the initializer of the element if
    // one is present. Otherwise, if the element is itself a binding pattern, it is the type implied by the binding
    // pattern. Otherwise, it is the type any.
    // Go: checker/checker.go:18438 getTypeFromBindingElement
    pub fn get_type_from_binding_element(
        &mut self,
        element: Node,
        include_pattern_in_type: bool,
        report_errors: bool,
    ) -> TypeId {
        if element.initializer(self.ast).is_some() {
            // The type implied by a binding pattern is independent of context, so we check the initializer with no
            // contextual type or, if the element itself is a binding pattern, with the type implied by that binding
            // pattern.
            let mut contextual_type = self.unknown_type;
            if is_binding_pattern(self.ast, element.name(self.ast)) {
                contextual_type = self.get_type_from_binding_pattern(
                    element.name(self.ast),
                    true,  /*includePatternInType*/
                    false, /*reportErrors*/
                );
            }
            // SUBMILLI INTERVENTION (D-1056): the default's record stays that
            // of its own check, not of this one for the pattern's implied
            // type; nothing in `pin` mode, and the type is unchanged; Go:
            // checker.go:getTypeFromBindingElement
            let init_type = self.implying(element.initializer(self.ast), |checker| {
                checker.check_declaration_initializer(element, CheckMode::NORMAL, contextual_type)
            });
            let widened = self.get_widened_literal_type_for_initializer(element, init_type);
            return self.add_optionality(widened);
        }
        if is_binding_pattern(self.ast, element.name(self.ast)) {
            return self.get_type_from_binding_pattern(
                element.name(self.ast),
                include_pattern_in_type,
                report_errors,
            );
        }
        if report_errors && !self.declaration_belongs_to_private_ambient_member(element) {
            let any_type = self.any_type;
            self.report_implicit_any(element, any_type, WideningKind::NORMAL);
        }
        // When we're including the pattern in the type (an indication we're obtaining a contextual type), we
        // use a non-inferrable any type. Inference will never directly infer this type, but it is possible
        // to infer a type that contains it, e.g. for a binding pattern like [foo] or { foo }. In such cases,
        // widening of the binding pattern type substitutes a regular any for the non-inferrable any.
        if include_pattern_in_type {
            return self.non_inferrable_any_type;
        }
        self.any_type
    }

    // Go: checker/checker.go:18465 declarationBelongsToPrivateAmbientMember
    pub fn declaration_belongs_to_private_ambient_member(&self, declaration: Node) -> bool {
        let mut member_declaration = get_root_declaration(self.ast, declaration);
        if is_parameter_declaration(self.ast, member_declaration) {
            member_declaration = member_declaration.parent(self.ast);
        }
        is_private_within_ambient(self.ast, member_declaration)
    }

    // Go: checker/checker.go:18473 getTypeOfPrototypeProperty
    pub fn get_type_of_prototype_property(&mut self, prototype: SymbolId) -> TypeId {
        // TypeScript 1.0 spec (April 2014): 8.4
        // Every class automatically contains a static property member named 'prototype',
        // the type of which is an instantiation of the class type with type Any supplied as a type argument for each type parameter.
        // It is an error to explicitly declare a static property member with the name 'prototype'.
        let parent = self.get_parent_of_symbol(prototype);
        let class_type = self.get_declared_type_of_symbol(parent);
        let type_parameters = self
            .ty(class_type)
            .as_interface_type()
            .type_parameters()
            .to_vec();
        if !type_parameters.is_empty() {
            let any_type = self.any_type;
            let type_arguments: Vec<TypeId> = type_parameters.iter().map(|_| any_type).collect();
            return self.create_type_reference(class_type, &type_arguments);
        }
        class_type
    }

    // Go: checker/checker.go:18495 getWidenedTypeForAssignmentDeclaration
    pub fn get_widened_type_for_assignment_declaration(&mut self, symbol: SymbolId) -> TypeId {
        let mut types: Vec<TypeId> = Vec::new();
        let declarations = self.sym(symbol).declarations.clone();
        for &declaration in declarations.iter() {
            let assigned_type = self.get_assignment_declaration_initializer_type(declaration);
            if assigned_type.is_some() && !types.contains(&assigned_type) {
                types.push(assigned_type);
            }
        }
        let t = if types.is_empty() {
            self.any_type
        } else {
            self.get_union_type(&types)
        };
        self.get_widened_type(t)
    }

    // Go: checker/checker.go:18548 getAssignmentDeclarationInitializerType
    pub fn get_assignment_declaration_initializer_type(&mut self, node: Node) -> TypeId {
        if is_binary_expression(self.ast, node) {
            let t =
                self.check_expression_for_mutable_location(node.right(self.ast), CheckMode::NORMAL);
            if self.is_empty_array_literal_type(t)
                && !self.has_parent_with_type_annotation(node.symbol(self.ast))
            {
                let any_array_type = self.any_array_type;
                self.report_implicit_any(node, any_array_type, WideningKind::NORMAL);
                return self.any_array_type;
            }
            return t;
        }
        TypeId::NIL
    }

    // Return true if the parent symbol of the given assignment declaration symbol has declaration with a type
    // annotation. For example, returns true for the symbol associated with `f.a` below:
    //
    //	const f: { (): void, a: string[] } = () => {};
    //	f.a = [];
    // Go: checker/checker.go:18579 hasParentWithTypeAnnotation
    pub fn has_parent_with_type_annotation(&mut self, symbol: SymbolId) -> bool {
        let parent = self.sym(symbol).parent;
        if parent.is_some() {
            let parent_value_declaration = self.sym(parent).value_declaration;
            if parent_value_declaration.is_some()
                && is_function_expression_or_arrow_function(self.ast, parent_value_declaration)
            {
                let possibly_annotated_symbol =
                    self.get_symbol_of_node(parent_value_declaration.parent(self.ast));
                if possibly_annotated_symbol.is_some() {
                    let value_declaration = self.sym(possibly_annotated_symbol).value_declaration;
                    if value_declaration.is_some() {
                        return value_declaration.type_(self.ast).is_some();
                    }
                }
            }
        }
        false
    }

    // Go: checker/checker.go:18668 isGlobalSymbolConstructor
    pub fn is_global_symbol_constructor(&mut self, node: Node) -> bool {
        let symbol = self.get_symbol_of_node(node);
        let global_symbol = (self
            .get_global_es_symbol_constructor_type_symbol_or_nil
            .clone())(self);
        global_symbol.is_some() && symbol == global_symbol
    }

    // Go: checker/checker.go:18939 getTypeOfEnumMember
    pub fn get_type_of_enum_member(&mut self, symbol: SymbolId) -> TypeId {
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
            .is_nil()
        {
            let t = self.get_declared_type_of_enum_member(symbol);
            self.value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type = t;
        }
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
    }

    // Go: checker/checker.go:18947 getTypeOfAccessors
    pub fn get_type_of_accessors(&mut self, symbol: SymbolId) -> TypeId {
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
            .is_nil()
        {
            if !self.push_type_resolution(
                TypeSystemEntity::Symbol(symbol),
                TypeSystemPropertyName::TYPE,
            ) {
                return self.error_type;
            }
            let getter =
                get_declaration_of_kind(self.ast, &self.symbols, symbol, SyntaxKind::GetAccessor);
            let setter =
                get_declaration_of_kind(self.ast, &self.symbols, symbol, SyntaxKind::SetAccessor);
            let accessor = self
                .sym(symbol)
                .declarations
                .iter()
                .copied()
                .find(|&d| is_auto_accessor_property_declaration(self.ast, d))
                .unwrap_or(Node::NIL);
            // We try to resolve a getter type annotation, a setter type annotation, or a getter function
            // body return type inference, in that order.
            let mut t = self.get_annotated_accessor_type(getter);
            if t.is_nil() {
                t = self.get_annotated_accessor_type(setter);
            }
            if t.is_nil() {
                t = self.get_annotated_accessor_type(accessor);
            }
            if t.is_nil() && getter.is_some() {
                let body = getter.body(self.ast);
                if body.is_some() {
                    t = self.get_return_type_from_body(getter, CheckMode::NORMAL);
                    // SUBMILLI INTERVENTION (D-1585): of a getter as of a
                    // function (`hook_returned_by_itself`, row
                    // `object-assign-record-source`, O-596); Go:
                    // checker/checker.go:getTypeOfAccessors
                    t = self.hook_returned_by_itself(getter, t);
                }
            }
            if t.is_nil() && accessor.is_some() {
                t = self.get_widened_type_for_variable_like_declaration(
                    accessor, true, /*reportErrors*/
                );
            }
            if t.is_nil() {
                let no_implicit_any = self.no_implicit_any;
                if setter.is_some() && !is_private_within_ambient(self.ast, setter) {
                    let symbol_string = self.symbol_to_string(symbol);
                    self.error_or_suggestion(
                        no_implicit_any,
                        setter,
                        diag::Property_0_implicitly_has_type_any_because_its_set_accessor_lacks_a_parameter_type_annotation,
                        args![symbol_string],
                    );
                } else if getter.is_some() && !is_private_within_ambient(self.ast, getter) {
                    let symbol_string = self.symbol_to_string(symbol);
                    self.error_or_suggestion(
                        no_implicit_any,
                        getter,
                        diag::Property_0_implicitly_has_type_any_because_its_get_accessor_lacks_a_return_type_annotation,
                        args![symbol_string],
                    );
                } else if accessor.is_some() && !is_private_within_ambient(self.ast, accessor) {
                    let symbol_string = self.symbol_to_string(symbol);
                    self.error_or_suggestion(
                        no_implicit_any,
                        accessor,
                        diag::Member_0_implicitly_has_an_1_type,
                        args![symbol_string, "any"],
                    );
                }
                t = self.any_type;
            }
            if !self.pop_type_resolution() {
                if self.get_annotated_accessor_type_node(getter).is_some() {
                    let symbol_string = self.symbol_to_string(symbol);
                    self.error(
                        getter,
                        diag::X_0_is_referenced_directly_or_indirectly_in_its_own_type_annotation,
                        args![symbol_string],
                    );
                } else if self.get_annotated_accessor_type_node(setter).is_some() {
                    let symbol_string = self.symbol_to_string(symbol);
                    self.error(
                        setter,
                        diag::X_0_is_referenced_directly_or_indirectly_in_its_own_type_annotation,
                        args![symbol_string],
                    );
                } else if self.get_annotated_accessor_type_node(accessor).is_some() {
                    // PORT: Go reports on `setter` here, not `accessor`. Kept as in Go.
                    let symbol_string = self.symbol_to_string(symbol);
                    self.error(
                        setter,
                        diag::X_0_is_referenced_directly_or_indirectly_in_its_own_type_annotation,
                        args![symbol_string],
                    );
                } else if getter.is_some() && self.no_implicit_any {
                    let symbol_string = self.symbol_to_string(symbol);
                    self.error(
                        getter,
                        diag::X_0_implicitly_has_return_type_any_because_it_does_not_have_a_return_type_annotation_and_is_referenced_directly_or_indirectly_in_one_of_its_return_expressions,
                        args![symbol_string],
                    );
                }
                t = self.any_type;
            }
            let links = self.value_symbol_links.get_by_id(&self.symbols, symbol);
            if links.resolved_type.is_nil() {
                links.resolved_type = t;
            }
        }
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
    }

    // Go: checker/checker.go:19002 getWriteTypeOfAccessors
    pub fn get_write_type_of_accessors(&mut self, symbol: SymbolId) -> TypeId {
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .write_type
            .is_nil()
        {
            if !self.push_type_resolution(
                TypeSystemEntity::Symbol(symbol),
                TypeSystemPropertyName::WRITE_TYPE,
            ) {
                return self.error_type;
            }
            let mut setter =
                get_declaration_of_kind(self.ast, &self.symbols, symbol, SyntaxKind::SetAccessor);
            if setter.is_nil() {
                let prop_declaration = get_declaration_of_kind(
                    self.ast,
                    &self.symbols,
                    symbol,
                    SyntaxKind::PropertyDeclaration,
                );
                if prop_declaration.is_some()
                    && is_auto_accessor_property_declaration(self.ast, prop_declaration)
                {
                    setter = prop_declaration;
                }
            }
            let mut write_type = self.get_annotated_accessor_type(setter);
            if !self.pop_type_resolution() {
                if self.get_annotated_accessor_type_node(setter).is_some() {
                    let symbol_string = self.symbol_to_string(symbol);
                    self.error(
                        setter,
                        diag::X_0_is_referenced_directly_or_indirectly_in_its_own_type_annotation,
                        args![symbol_string],
                    );
                }
                write_type = self.any_type;
            }
            // Absent an explicit setter type annotation we use the read type of the accessor.
            if self
                .value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .write_type
                .is_nil()
            {
                if write_type.is_some() {
                    self.value_symbol_links
                        .get_by_id(&self.symbols, symbol)
                        .write_type = write_type;
                } else {
                    let read_type = self.get_type_of_accessors(symbol);
                    self.value_symbol_links
                        .get_by_id(&self.symbols, symbol)
                        .write_type = read_type;
                }
            }
        }
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .write_type
    }

    // Go: checker/checker.go:19034 getTypeOfAlias
    pub fn get_type_of_alias(&mut self, symbol: SymbolId) -> TypeId {
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
            .is_nil()
        {
            if !self.push_type_resolution(
                TypeSystemEntity::Symbol(symbol),
                TypeSystemPropertyName::TYPE,
            ) {
                return self.error_type;
            }
            let target_symbol = self.resolve_alias(symbol);
            let alias_declaration = self.get_declaration_of_alias_symbol(symbol);
            let export_symbol = self.get_target_of_alias_declaration(alias_declaration);
            // It only makes sense to get the type of a value symbol. If the result of resolving
            // the alias is not a value, then it has no type. To get the type associated with a
            // type symbol, call getDeclaredTypeOfSymbol.
            // This check is important because without it, a call to getTypeOfSymbol could end
            // up recursively calling getTypeOfAlias, causing a stack overflow.
            if self
                .value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type
                .is_nil()
            {
                if self
                    .get_symbol_flags(target_symbol)
                    .intersects(SymbolFlags::VALUE)
                {
                    let t = self.get_type_of_symbol(target_symbol);
                    self.value_symbol_links
                        .get_by_id(&self.symbols, symbol)
                        .resolved_type = t;
                } else {
                    let error_type = self.error_type;
                    self.value_symbol_links
                        .get_by_id(&self.symbols, symbol)
                        .resolved_type = error_type;
                }
            }
            if !self.pop_type_resolution() {
                self.report_circularity_error(if export_symbol.is_some() {
                    export_symbol
                } else {
                    symbol
                });
                if self
                    .value_symbol_links
                    .get_by_id(&self.symbols, symbol)
                    .resolved_type
                    .is_nil()
                {
                    let error_type = self.error_type;
                    self.value_symbol_links
                        .get_by_id(&self.symbols, symbol)
                        .resolved_type = error_type;
                }
                return self
                    .value_symbol_links
                    .get_by_id(&self.symbols, symbol)
                    .resolved_type;
            }
        }
        self.value_symbol_links
            .get_by_id(&self.symbols, symbol)
            .resolved_type
    }
}
