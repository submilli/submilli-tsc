//! Variable statements, binding elements and shadowed names.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:4326 checkBindingElement
    pub fn check_binding_element(&mut self, node: Node) {
        // PORT: Go passes `node.AsBindingElement()`; the Rust callee takes the node.
        self.check_grammar_binding_element(node);
        self.check_variable_like_declaration(node);
    }
    // Go: checker/checker.go:5947 checkVariableStatement
    pub fn check_variable_statement(&mut self, node: Node) {
        let declaration_list = node.declaration_list(self.ast);
        if !self.check_grammar_modifiers(node)
            && !self.check_grammar_variable_declaration_list(declaration_list)
        {
            self.check_grammar_for_disallowed_block_scoped_variable_statement(node);
        }
        self.check_variable_declaration_list(declaration_list);
    }

    // Go: checker/checker.go:5956 checkVariableDeclarationList
    pub fn check_variable_declaration_list(&mut self, node: Node) {
        self.check_source_elements(node.declarations(self.ast).nodes(self.ast));
    }

    // Go: checker/checker.go:5964 checkVariableDeclaration
    pub fn check_variable_declaration(&mut self, node: Node) {
        self.check_grammar_variable_declaration(node);
        self.check_variable_like_declaration(node);
    }

    // Check variable, parameter, or property declaration
    // Go: checker/checker.go:5973 checkVariableLikeDeclaration
    pub fn check_variable_like_declaration(&mut self, node: Node) {
        let name = node.name(self.ast);
        if name.is_nil() {
            return; // Missing array binding elements have no name
        }
        let type_node = node.type_(self.ast);
        let initializer = node.initializer(self.ast);
        if !is_binding_element(self.ast, node) {
            self.check_source_element(type_node);
        }
        // For a computed property, just check the initializer and exit
        // Do not use hasDynamicName here, because that returns false for well known symbols.
        // We want to perform checkComputedPropertyName for all computed properties, including
        // well known symbols.
        if is_computed_property_name(self.ast, name) {
            self.check_computed_property_name(name);
            if initializer.is_some() {
                self.check_expression_cached(initializer);
            }
        }
        if is_binding_element(self.ast, node) {
            let prop_name = node.property_name(self.ast);

            if prop_name.is_some() && is_private_identifier(self.ast, prop_name) {
                self.grammar_error_on_node(
                    prop_name,
                    diag::Private_identifiers_cannot_be_used_in_destructuring_patterns,
                    args![],
                );
            }

            if prop_name.is_some()
                && is_identifier(self.ast, node.name(self.ast))
                && is_part_of_parameter_declaration(self.ast, node)
                && node_is_missing(
                    self.ast,
                    get_containing_function(self.ast, node).body(self.ast),
                )
            {
                // type F = ({a: string}) => void;
                //               ^^^^^^
                // variable renaming in function type notation is confusing,
                // so we forbid it even if noUnusedLocals is not enabled
                self.renamed_binding_elements_in_types.push(node);
                return;
            }
            // check computed properties inside property names of binding elements
            if prop_name.is_some() && is_computed_property_name(self.ast, prop_name) {
                self.check_computed_property_name(prop_name);
            }
            // check private/protected variable access
            let parent = node.parent(self.ast).parent(self.ast);
            let parent_check_mode = if has_dot_dot_dot_token(self.ast, node) {
                CheckMode::REST_BINDING_ELEMENT
            } else {
                CheckMode::NORMAL
            };
            let parent_type = self.get_type_for_binding_element_parent(parent, parent_check_mode);
            let prop_name_name = node.property_name_or_name(self.ast);
            if parent_type.is_some() && !is_binding_pattern(self.ast, prop_name_name) {
                let expr_type = self.get_literal_type_from_property_name(prop_name_name);
                if self.is_type_usable_as_property_name(expr_type) {
                    let name_text = self.get_property_name_from_type(expr_type);
                    let property =
                        self.get_property_of_type(parent_type, &self.ast.names.intern(&name_text));
                    if property.is_some() {
                        self.mark_property_as_referenced(
                            property,
                            Node::NIL, /*nodeForCheckWriteOnly*/
                            false,     /*isSelfTypeAccess*/
                        );
                        // A destructuring is never a write-only reference.
                        let is_super = parent.initializer(self.ast).is_some()
                            && parent.initializer(self.ast).kind(self.ast)
                                == SyntaxKind::SuperKeyword;
                        self.check_property_accessibility(
                            node,
                            is_super,
                            false, /*writing*/
                            parent_type,
                            property,
                        );
                    }
                }
            }
        }
        // For a binding pattern, check contained binding elements
        if is_binding_pattern(self.ast, name) {
            self.check_source_elements(name.elements(self.ast));
        }
        // For a parameter declaration with an initializer, error and exit if the containing function doesn't have a body
        if initializer.is_some()
            && is_part_of_parameter_declaration(self.ast, node)
            && node_is_missing(
                self.ast,
                get_containing_function(self.ast, node).body(self.ast),
            )
        {
            self.error(node, diag::A_parameter_initializer_is_only_allowed_in_a_function_or_constructor_implementation, vec![]);
            return;
        }
        // For a binding pattern, validate the initializer and exit
        if is_binding_pattern(self.ast, name) {
            if is_in_ambient_or_type_node(self.ast, node) {
                return;
            }
            let need_check_initializer = initializer.is_some()
                && node.parent(self.ast).parent(self.ast).kind(self.ast)
                    != SyntaxKind::ForInStatement;
            let need_check_widened_type = !name
                .elements(self.ast)
                .iter()
                .any(|n| n.name(self.ast).is_some());
            if need_check_initializer || need_check_widened_type {
                // Don't validate for-in initializer as it is already an error
                let widened_type = self.get_widened_type_for_variable_like_declaration(
                    node, false, /*reportErrors*/
                );
                if need_check_initializer {
                    let initializer_type = self.check_expression_cached(initializer);
                    // SUBMILLI INTERVENTION (O-114): in `submilli` mode a
                    // direct `JSON.parse` call's `unknown` is tested against
                    // the annotation at run time (`hook_json_slot`), not
                    // here; Go: checker/checker.go:checkVariableLikeDeclaration
                    if self.hook_json_slot(node) {
                    } else if self.strict_null_checks && need_check_widened_type {
                        self.check_non_null_non_void_type(initializer_type, node);
                    } else {
                        let target =
                            self.get_widened_type_for_variable_like_declaration(node, false);
                        self.check_type_assignable_to_and_optionally_elaborate(
                            initializer_type,
                            target,
                            node,
                            initializer,
                            None,
                            None,
                        );
                    }
                }
                // check the binding pattern with empty elements
                if need_check_widened_type {
                    if is_array_binding_pattern(self.ast, name) {
                        let undefined_type = self.undefined_type;
                        self.check_iterated_type_or_element_type(
                            IterationUse::DESTRUCTURING,
                            widened_type,
                            undefined_type,
                            node,
                        );
                    } else if self.strict_null_checks {
                        self.check_non_null_non_void_type(widened_type, node);
                    }
                }
            }
            return;
        }
        let symbol = self.get_symbol_of_declaration(node);
        if is_big_int_literal(self.ast, name) {
            self.error(
                name,
                diag::A_bigint_literal_cannot_be_used_as_a_property_name,
                vec![],
            );
        }
        let type_of_symbol = self.get_type_of_symbol(symbol);
        let t = self.convert_auto_to_any(type_of_symbol);
        if node == self.sym(symbol).value_declaration {
            // Node is the primary declaration of the symbol, just validate the initializer
            // Don't validate for-in initializer as it is already an error
            if initializer.is_some()
                && !is_for_in_statement(self.ast, node.parent(self.ast).parent(self.ast))
            {
                let initializer_type = self.check_expression_cached(initializer);
                // SUBMILLI INTERVENTION (O-114): as a pattern's above, a
                // direct `JSON.parse` call's `unknown` is tested against the
                // annotation at run time (`hook_json_slot`), not here; Go:
                // checker/checker.go:checkVariableLikeDeclaration
                if !self.hook_json_slot(node) {
                    self.check_type_assignable_to_and_optionally_elaborate(
                        initializer_type,
                        t,
                        node,
                        initializer,
                        None, /*headMessage*/
                        None,
                    );
                }
                let block_scope_kind =
                    self.get_combined_node_flags_cached(node) & NodeFlags::BLOCK_SCOPED;
                if block_scope_kind == NodeFlags::AWAIT_USING {
                    let global_async_disposable_type =
                        (self.get_global_async_disposable_type.clone())(self);
                    let global_disposable_type = (self.get_global_disposable_type.clone())(self);
                    if global_async_disposable_type != self.empty_object_type
                        && global_disposable_type != self.empty_object_type
                    {
                        let null_type = self.null_type;
                        let undefined_type = self.undefined_type;
                        let optional_disposable_type = self.get_union_type(&[
                            global_async_disposable_type,
                            global_disposable_type,
                            null_type,
                            undefined_type,
                        ]);
                        let widened = self.widen_type_for_variable_like_declaration(
                            initializer_type,
                            node,
                            false,
                        );
                        self.check_type_assignable_to(
                            widened,
                            optional_disposable_type,
                            initializer,
                            Some(diag::The_initializer_of_an_await_using_declaration_must_be_either_an_object_with_a_Symbol_asyncDispose_or_Symbol_dispose_method_or_be_null_or_undefined),
                        );
                    }
                } else if block_scope_kind == NodeFlags::USING {
                    let global_disposable_type = (self.get_global_disposable_type.clone())(self);
                    if global_disposable_type != self.empty_object_type {
                        let null_type = self.null_type;
                        let undefined_type = self.undefined_type;
                        let optional_disposable_type = self.get_union_type(&[
                            global_disposable_type,
                            null_type,
                            undefined_type,
                        ]);
                        let widened_initializer_type = self
                            .widen_type_for_variable_like_declaration(
                                initializer_type,
                                node,
                                false,
                            );
                        // ts#64584, Go N' checker.go:6101 to 6114: suggest
                        // `await using` when the initializer is AsyncDisposable.
                        let mut diags = Vec::new();
                        if !self.check_type_assignable_to_ex(
                            widened_initializer_type,
                            optional_disposable_type,
                            initializer,
                            Some(diag::The_initializer_of_a_using_declaration_must_be_either_an_object_with_a_Symbol_dispose_method_or_be_null_or_undefined),
                            Some(&mut diags),
                        ) {
                            let global_async_disposable_type =
                                self.get_global_async_disposable_type();
                            let optional_async_disposable_type = self.get_union_type(&[
                                global_async_disposable_type,
                                null_type,
                                undefined_type,
                            ]);
                            let mut diagnostic = diags.swap_remove(0);
                            if global_async_disposable_type != self.empty_object_type
                                && self.is_type_assignable_to(
                                    widened_initializer_type,
                                    optional_async_disposable_type,
                                )
                            {
                                diagnostic.add_message_chain(Some(new_diagnostic_chain(
                                    None,
                                    diag::This_initializer_has_a_Symbol_asyncDispose_method_Did_you_mean_to_use_await_using,
                                    args![],
                                )));
                            }
                            self.add_diagnostic(diagnostic);
                        }
                    }
                }
            }
            let declarations = self.sym(symbol).declarations.clone();
            if declarations.len() > 1 {
                let mut some = false;
                for &d in &declarations {
                    if d != node
                        && is_variable_like(self.ast, d)
                        && !self.are_declaration_flags_identical(d, node)
                    {
                        some = true;
                        break;
                    }
                }
                if some {
                    self.error(
                        name,
                        diag::All_declarations_of_0_must_have_identical_modifiers,
                        args![declaration_name_to_string(self.ast, name)],
                    );
                }
            }
        } else {
            // Node is a secondary declaration, check that type is identical to primary declaration and check that
            // initializer is consistent with type associated with the node
            let widened = self.get_widened_type_for_variable_like_declaration(node, false);
            let declaration_type = self.convert_auto_to_any(widened);
            if !self.is_error_type(t)
                && !self.is_error_type(declaration_type)
                && !self.is_type_identical_to(t, declaration_type)
                && !self.sym(symbol).flags.intersects(SymbolFlags::ASSIGNMENT)
            {
                let value_declaration = self.sym(symbol).value_declaration;
                self.error_next_variable_or_property_declaration_must_have_same_type(
                    value_declaration,
                    t,
                    node,
                    declaration_type,
                );
            }
            if initializer.is_some() {
                let initializer_type = self.check_expression_cached(initializer);
                self.check_type_assignable_to_and_optionally_elaborate(
                    initializer_type,
                    declaration_type,
                    node,
                    initializer,
                    None, /*headMessage*/
                    None,
                );
            }
            let value_declaration = self.sym(symbol).value_declaration;
            if value_declaration.is_some()
                && !self.are_declaration_flags_identical(node, value_declaration)
            {
                self.error(
                    name,
                    diag::All_declarations_of_0_must_have_identical_modifiers,
                    args![declaration_name_to_string(self.ast, name)],
                );
            }
        }
        if !is_property_declaration(self.ast, node)
            && !is_property_signature_declaration(self.ast, node)
        {
            // We know we don't have a binding pattern or computed name here
            self.check_exports_on_merged_declarations(node);
            if is_variable_declaration(self.ast, node) || is_binding_element(self.ast, node) {
                self.check_var_declared_names_not_shadowed(node);
            }
            self.check_collisions_for_declaration_name(node, node.name(self.ast));
        }
    }

    // Go: checker/checker.go:6146 errorNextVariableOrPropertyDeclarationMustHaveSameType
    pub fn error_next_variable_or_property_declaration_must_have_same_type(
        &mut self,
        first_declaration: Node,
        first_type: TypeId,
        next_declaration: Node,
        next_type: TypeId,
    ) {
        let next_declaration_name = get_name_of_declaration(self.ast, next_declaration);
        let message = if is_property_declaration(self.ast, next_declaration)
            || is_property_signature_declaration(self.ast, next_declaration)
        {
            diag::Subsequent_property_declarations_must_have_the_same_type_Property_0_must_be_of_type_1_but_here_has_type_2
        } else {
            diag::Subsequent_variable_declarations_must_have_the_same_type_Variable_0_must_be_of_type_1_but_here_has_type_2
        };
        let decl_name = declaration_name_to_string(self.ast, next_declaration_name);
        let first_type_string = self.type_to_string(first_type);
        let next_type_string = self.type_to_string(next_type);
        // PORT: Go calls `c.error` (which adds the diagnostic) and then mutates
        // the returned `*ast.Diagnostic` with `AddRelatedInfo`. Diagnostics are
        // owned values here, so the related info is attached first and the
        // diagnostic is added afterwards. `c.error` is exactly
        // `NewDiagnosticForNode` + `addDiagnostic`, so the result is the same.
        let mut err = new_diagnostic_for_node(
            self.ast,
            next_declaration_name,
            message,
            args![decl_name, first_type_string, next_type_string],
        );
        if first_declaration.is_some() {
            err.add_related_info(Some(create_diagnostic_for_node(
                self.ast,
                first_declaration,
                diag::X_0_was_also_declared_here,
                args![decl_name],
            )));
        }
        self.add_diagnostic(err);
    }

    // Go: checker/checker.go:6158 checkVarDeclaredNamesNotShadowed
    pub fn check_var_declared_names_not_shadowed(&mut self, node: Node) {
        // - ScriptBody : StatementList
        // It is a Syntax Error if any element of the LexicallyDeclaredNames of StatementList
        // also occurs in the VarDeclaredNames of StatementList.

        // - Block : { StatementList }
        // It is a Syntax Error if any element of the LexicallyDeclaredNames of StatementList
        // also occurs in the VarDeclaredNames of StatementList.

        // Variable declarations are hoisted to the top of their function scope. They can shadow
        // block scoped declarations, which bind tighter. this will not be flagged as duplicate definition
        // by the binder as the declaration scope is different.
        // A non-initialized declaration is a no-op as the block declaration will resolve before the var
        // declaration. the problem is if the declaration has an initializer. this will act as a write to the
        // block declared value. this is fine for let, but not const.
        // Only consider declarations with initializers, uninitialized const declarations will not
        // step on a let/const variable.
        // Do not consider const and const declarations, as duplicate block-scoped declarations
        // are handled by the binder.
        // We are only looking for const declarations that step on let\const declarations from a
        // different scope. e.g.:
        //      {
        //          const x = 0; // localDeclarationSymbol obtained after name resolution will correspond to this declaration
        //          const x = 0; // symbol for this declaration will be 'symbol'
        //      }

        // skip block-scoped variables and parameters
        if self
            .get_combined_node_flags_cached(node)
            .intersects(NodeFlags::BLOCK_SCOPED)
            || is_part_of_parameter_declaration(self.ast, node)
        {
            return;
        }
        // NOTE: in ES6 spec initializer is required in variable declarations where name is binding pattern
        // so we'll always treat binding elements as initialized
        let symbol = self.get_symbol_of_declaration(node);
        let name = node.name(self.ast);
        if self
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::FUNCTION_SCOPED_VARIABLE)
        {
            if !is_identifier(self.ast, name) {
                panic!("Identifier expected");
            }
            let local_declaration_symbol = (self.resolve_name.clone())(
                self,
                node,
                name.text(self.ast),
                SymbolFlags::VARIABLE,
                None,  /*nameNotFoundMessage*/
                false, /*isUse*/
                false,
            );
            if local_declaration_symbol.is_some()
                && local_declaration_symbol != symbol
                && self
                    .sym(local_declaration_symbol)
                    .flags
                    .intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE)
            {
                if self
                    .get_declaration_node_flags_from_symbol(local_declaration_symbol)
                    .intersects(NodeFlags::BLOCK_SCOPED)
                {
                    let var_decl_list = find_ancestor_kind(
                        self.ast,
                        self.sym(local_declaration_symbol).value_declaration,
                        SyntaxKind::VariableDeclarationList,
                    );
                    let mut container = Node::NIL;
                    if is_variable_statement(self.ast, var_decl_list.parent(self.ast))
                        && var_decl_list.parent(self.ast).parent(self.ast).is_some()
                    {
                        container = var_decl_list.parent(self.ast).parent(self.ast);
                    }
                    // names of block-scoped and function scoped variables can collide only
                    // if block scoped variable is defined in the function\module\source file scope (because of variable hoisting)
                    let names_share_scope = container.is_some()
                        && (is_block(self.ast, container)
                            && is_function_like(self.ast, container.parent(self.ast))
                            || is_module_block(self.ast, container)
                            || is_module_declaration(self.ast, container)
                            || is_source_file(self.ast, container));
                    // here we know that function scoped variable is "shadowed" by block scoped one
                    // a var declaration can't hoist past a lexical declaration and it results in a SyntaxError at runtime
                    if !names_share_scope {
                        let name = self.symbol_to_string(local_declaration_symbol);
                        self.error(
                            node,
                            diag::Cannot_initialize_outer_scoped_variable_0_in_the_same_scope_as_block_scoped_declaration_1,
                            args![name.clone(), name],
                        );
                    }
                }
            }
        }
    }
}
