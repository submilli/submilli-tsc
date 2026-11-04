//! Private identifiers, `super`, templates, regular expressions, parentheses, meta
//! properties, spreads and `yield`.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:8035 checkPrivateIdentifierExpression
    pub fn check_private_identifier_expression(&mut self, node: Node) -> TypeId {
        self.check_grammar_private_identifier_expression(node);
        let symbol = self.get_symbol_for_private_identifier_expression(node);
        if symbol.is_some() {
            self.mark_property_as_referenced(
                symbol,
                Node::NIL, /*nodeForCheckWriteOnly*/
                false,     /*isSelfTypeAccess*/
            );
        }
        self.any_type
    }

    // Go: checker/checker.go:8044 getSymbolForPrivateIdentifierExpression
    pub fn get_symbol_for_private_identifier_expression(&mut self, node: Node) -> SymbolId {
        if self.symbol_node_links.get(node).resolved_symbol.is_nil() {
            let resolved =
                self.lookup_symbol_for_private_identifier_declaration(node.text(self.ast), node);
            self.symbol_node_links.get(node).resolved_symbol = resolved;
        }
        self.symbol_node_links.get(node).resolved_symbol
    }

    // Go: checker/checker.go:8052 checkSuperExpression
    pub fn check_super_expression(&mut self, node: Node) -> TypeId {
        let is_call_expression = is_call_expression(self.ast, node.parent(self.ast))
            && node.parent(self.ast).expression(self.ast) == node;
        let immediate_container =
            get_super_container(self.ast, node, true /*stopOnFunctions*/);
        let mut container = immediate_container;

        // adjust the container reference in case if super is used inside arrow functions with arbitrarily deep nesting
        if !is_call_expression {
            while container.is_some() && is_arrow_function(self.ast, container) {
                container = get_super_container(self.ast, container, true /*stopOnFunctions*/);
            }
        }

        let is_legal_usage_of_super_expression = |container: Node| -> bool {
            if is_call_expression {
                // TS 1.0 SPEC (April 2014): 4.8.1
                // Super calls are only permitted in constructors of derived classes
                return is_constructor_declaration(self.ast, container);
            }
            // TS 1.0 SPEC (April 2014)
            // 'super' property access is allowed
            // - In a constructor, instance member function, instance member accessor, or instance member variable initializer where this references a derived class instance
            // - In a static member function or static member accessor

            // topmost container must be something that is directly nested in the class declaration\object literal expression
            if is_class_like(self.ast, container.parent(self.ast))
                || is_object_literal_expression(self.ast, container.parent(self.ast))
            {
                if is_static(self.ast, container) {
                    return node_kind_is(
                        self.ast,
                        container,
                        &[
                            SyntaxKind::MethodDeclaration,
                            SyntaxKind::MethodSignature,
                            SyntaxKind::GetAccessor,
                            SyntaxKind::SetAccessor,
                            SyntaxKind::PropertyDeclaration,
                            SyntaxKind::ClassStaticBlockDeclaration,
                        ],
                    );
                }
                return node_kind_is(
                    self.ast,
                    container,
                    &[
                        SyntaxKind::MethodDeclaration,
                        SyntaxKind::MethodSignature,
                        SyntaxKind::GetAccessor,
                        SyntaxKind::SetAccessor,
                        SyntaxKind::PropertyDeclaration,
                        SyntaxKind::PropertySignature,
                        SyntaxKind::Constructor,
                    ],
                );
            }
            false
        };

        if container.is_nil() || !is_legal_usage_of_super_expression(container) {
            // issue more specific error if super is used in computed property name
            // class A { foo() { return "1" }}
            // class B {
            //     [super.foo()]() {}
            // }
            let current = find_ancestor_or_quit(self.ast, node, |n: Node| {
                if n == container {
                    return FindAncestorResult::FIND_ANCESTOR_QUIT;
                }
                if is_computed_property_name(self.ast, n) {
                    return FindAncestorResult::FIND_ANCESTOR_TRUE;
                }
                FindAncestorResult::FIND_ANCESTOR_FALSE
            });
            if current.is_some() && is_computed_property_name(self.ast, current) {
                self.error(
                    node,
                    diag::X_super_cannot_be_referenced_in_a_computed_property_name,
                    args![],
                );
            } else if is_call_expression {
                self.error(
                    node,
                    diag::Super_calls_are_not_permitted_outside_constructors_or_in_nested_functions_inside_constructors,
                    args![],
                );
            } else if container.is_nil()
                || container.parent(self.ast).is_nil()
                || !(is_class_like(self.ast, container.parent(self.ast))
                    || is_object_literal_expression(self.ast, container.parent(self.ast)))
            {
                self.error(
                    node,
                    diag::X_super_can_only_be_referenced_in_members_of_derived_classes_or_object_literal_expressions,
                    args![],
                );
            } else {
                self.error(
                    node,
                    diag::X_super_property_access_is_permitted_only_in_a_constructor_member_function_or_member_accessor_of_a_derived_class,
                    args![],
                );
            }
            return self.error_type;
        }
        if !is_call_expression && is_constructor_declaration(self.ast, immediate_container) {
            self.check_this_before_super(
                node,
                container,
                diag::X_super_must_be_called_before_accessing_a_property_of_super_in_the_constructor_of_a_derived_class,
            );
        }
        if container.parent(self.ast).kind(self.ast) == SyntaxKind::ObjectLiteralExpression {
            // for object literal assume that type of 'super' is 'any'
            return self.any_type;
        }
        // at this point the only legal case for parent is ClassLikeDeclaration
        let class_like_declaration = container.parent(self.ast);
        if get_class_extends_heritage_element(self.ast, class_like_declaration).is_nil() {
            self.error(
                node,
                diag::X_super_can_only_be_referenced_in_a_derived_class,
                args![],
            );
            return self.error_type;
        }
        if self.class_declaration_extends_null(class_like_declaration) {
            if is_call_expression {
                return self.error_type;
            }
            return self.null_widening_type;
        }
        let class_symbol = self.get_symbol_of_declaration(class_like_declaration);
        let class_type = self.get_declared_type_of_symbol(class_symbol);
        let mut base_class_type = TypeId::NIL;
        if class_type.is_some() {
            let base_types = self.get_base_types(class_type);
            base_class_type = base_types.first().copied().unwrap_or(TypeId::NIL);
        }
        if base_class_type.is_nil() {
            return self.error_type;
        }
        if is_constructor_declaration(self.ast, container)
            && self.is_in_constructor_argument_initializer(node, container)
        {
            // issue custom error message for super property access in constructor arguments (to be aligned with old compiler)
            self.error(
                node,
                diag::X_super_cannot_be_referenced_in_constructor_arguments,
                args![],
            );
            return self.error_type;
        }
        if is_static(self.ast, container) || is_call_expression {
            return self.get_base_constructor_type_of_class(class_type);
        }
        let this_type = self.ty(class_type).as_interface_type().this_type;
        self.get_type_with_this_argument(base_class_type, this_type, false)
    }

    // Go: checker/checker.go:8162 isInConstructorArgumentInitializer
    pub fn is_in_constructor_argument_initializer(
        &mut self,
        node: Node,
        constructor_decl: Node,
    ) -> bool {
        find_ancestor_or_quit(self.ast, node, |n: Node| {
            if is_function_like_declaration(self.ast, n) {
                return FindAncestorResult::FIND_ANCESTOR_QUIT;
            }
            if is_parameter_declaration(self.ast, n) && n.parent(self.ast) == constructor_decl {
                return FindAncestorResult::FIND_ANCESTOR_TRUE;
            }
            FindAncestorResult::FIND_ANCESTOR_FALSE
        })
        .is_some()
    }

    // Go: checker/checker.go:8174 checkTemplateExpression
    pub fn check_template_expression(&mut self, node: Node) -> TypeId {
        let template_spans = node.template_spans(self.ast).nodes(self.ast).to_vec();
        let length = template_spans.len();
        let mut texts: Vec<String> = vec![String::new(); length + 1];
        let mut types: Vec<TypeId> = vec![TypeId::NIL; length];
        texts[0] = node.head(self.ast).text(self.ast).to_string();
        for (i, &span) in template_spans.iter().enumerate() {
            let t = self.check_expression(span.expression(self.ast));
            if self.maybe_type_of_kind_considering_base_constraint(t, TypeFlags::ES_SYMBOL_LIKE) {
                self.error(
                    span.expression(self.ast),
                    diag::Implicit_conversion_of_a_symbol_to_a_string_will_fail_at_runtime_Consider_wrapping_this_expression_in_String,
                    args![],
                );
            }
            texts[i + 1] = span.literal(self.ast).text(self.ast).to_string();
            types[i] = if self.is_type_assignable_to(t, self.template_constraint_type) {
                t
            } else {
                self.string_type
            };
        }
        let mut evaluated: Option<LiteralValue> = None;
        if !is_tagged_template_expression(self.ast, node.parent(self.ast)) {
            let ev = self.evaluate.clone();
            evaluated = ev(self, node, node).value;
        }
        if let Some(value) = evaluated {
            // Go: `evaluated.(string)` type assertion; panics on any other value.
            let text = match value {
                LiteralValue::String(s) => s,
                _ => panic!("interface conversion: interface {{}} is not string"),
            };
            let t = self.get_string_literal_type(&text);
            return self.get_fresh_type_of_literal_type(t);
        }
        if self.is_const_context(node) || self.is_template_literal_context(node) || {
            let contextual_type = self.get_contextual_type(node, ContextFlags::NONE);
            let t = if contextual_type.is_some() {
                contextual_type
            } else {
                self.unknown_type
            };
            self.some_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.is_template_literal_contextual_type(t)
            })
        } {
            return self.get_template_literal_type(&texts, &types);
        }
        self.string_type
    }

    // Go: checker/checker.go:8201 isTemplateLiteralContext
    pub fn is_template_literal_context(&mut self, node: Node) -> bool {
        let parent = node.parent(self.ast);
        is_parenthesized_expression(self.ast, parent) && self.is_template_literal_context(parent)
            || is_element_access_expression(self.ast, parent)
                && parent.argument_expression(self.ast) == node
    }

    // Go: checker/checker.go:8206 isTemplateLiteralContextualType
    pub fn is_template_literal_contextual_type(&mut self, t: TypeId) -> bool {
        let flags = self.ty(t).flags;
        flags.intersects(TypeFlags::STRING_LITERAL | TypeFlags::TEMPLATE_LITERAL)
            || flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE) && {
                let constraint = self.get_base_constraint_of_type(t);
                let constraint = if constraint.is_some() {
                    constraint
                } else {
                    self.unknown_type
                };
                self.maybe_type_of_kind(constraint, TypeFlags::STRING_LIKE)
            }
    }

    // Go: checker/checker.go:8210 checkRegularExpressionLiteral
    pub fn check_regular_expression_literal(&mut self, node: Node) -> TypeId {
        if !self
            .node_links
            .get(node)
            .flags
            .intersects(NodeCheckFlags::TYPE_CHECKED)
        {
            self.node_links.get(node).flags |= NodeCheckFlags::TYPE_CHECKED;
            self.check_grammar_regular_expression_literal(node);
        }
        self.global_reg_exp_type
    }

    // Go: checker/checker.go:10265 checkParenthesizedExpression
    pub fn check_parenthesized_expression(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        self.check_expression_ex(node.expression(self.ast), check_mode)
    }

    // Go: checker/checker.go:10984 checkMetaProperty
    pub fn check_meta_property(&mut self, node: Node) -> TypeId {
        self.check_grammar_meta_property(node);
        match node.keyword_token(self.ast) {
            SyntaxKind::NewKeyword => {
                return self.check_new_target_meta_property(node);
            }
            SyntaxKind::ImportKeyword => {
                // ts#63915, Go N' checker.go:10993: `import.defer` and `import.source`
                if is_import_phase_meta_property(self.ast, node) {
                    if is_call_expression(self.ast, node.parent(self.ast)) {
                        debug_assert!(
                            node.parent(self.ast).expression(self.ast) != node,
                            "Trying to get the type of a phase import meta-property in its call"
                        );
                    }
                    return self.error_type;
                }
                return self.check_import_meta_property(node);
            }
            _ => {}
        }
        panic!("Unhandled case in checkMetaProperty");
    }

    // Go: checker/checker.go:11001 checkNewTargetMetaProperty
    pub fn check_new_target_meta_property(&mut self, node: Node) -> TypeId {
        let container = get_new_target_container(self.ast, node);
        if container.is_nil() {
            self.error(
                node,
                diag::Meta_property_0_is_only_allowed_in_the_body_of_a_function_declaration_function_expression_or_constructor,
                args!["new.target"],
            );
            return self.error_type;
        }
        if is_constructor_declaration(self.ast, container) {
            let symbol = self.get_symbol_of_declaration(container.parent(self.ast));
            return self.get_type_of_symbol(symbol);
        }
        let symbol = self.get_symbol_of_declaration(container);
        self.get_type_of_symbol(symbol)
    }

    // Go: checker/checker.go:11015 checkImportMetaProperty
    pub fn check_import_meta_property(&mut self, node: Node) -> TypeId {
        let file = get_source_file_of_node(self.ast, node);
        debug_assert!(
            file.flags(self.ast)
                .intersects(NodeFlags::POSSIBLY_CONTAINS_IMPORT_META),
            "Containing file is missing import meta node flag."
        );
        if node.name(self.ast).text(self.ast) == "meta" {
            return self.get_global_import_meta_type();
        }
        self.error_type
    }

    // Go: checker/checker.go:11032 checkMetaPropertyKeyword
    pub fn check_meta_property_keyword(&mut self, node: Node) -> TypeId {
        // !!! This is effectively a helper for GetSymbolAtLocation and GetTypeAtLocation
        self.error_type
    }

    // Go: checker/checker.go:11180 checkSpreadExpression
    pub fn check_spread_expression(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        let array_or_iterable_type =
            self.check_expression_ex(node.expression(self.ast), check_mode);
        let undefined_type = self.undefined_type;
        self.check_iterated_type_or_element_type(
            IterationUse::SPREAD,
            array_or_iterable_type,
            undefined_type,
            node.expression(self.ast),
        )
    }

    // Go: checker/checker.go:11185 checkYieldExpression
    pub fn check_yield_expression(&mut self, node: Node) -> TypeId {
        self.check_grammar_yield_expression(node);
        // Always check the operand so its identifiers are resolved even when the yield is
        // outside a generator, keeping diagnostics stable regardless of traversal order.
        let yield_expression_type;
        if node.expression(self.ast).is_some() {
            yield_expression_type = self.check_expression(node.expression(self.ast));
        } else {
            yield_expression_type = self.undefined_widening_type;
        }
        let fn_ = get_containing_function(self.ast, node);
        if fn_.is_nil() {
            return self.any_type;
        }
        let function_flags = get_function_flags(self.ast, fn_);
        if !function_flags.intersects(FunctionFlags::GENERATOR) {
            // If the user's code is syntactically correct, the func should always have a star. After all, we are in a yield context.
            return self.any_type;
        }
        let is_async = function_flags.intersects(FunctionFlags::ASYNC);
        // There is no point in doing an assignability check if the function
        // has no explicit return type because the return type is directly computed
        // from the yield expressions.
        let mut return_type = self.get_return_type_from_annotation(fn_);
        if return_type.is_some() && self.ty(return_type).flags.intersects(TypeFlags::UNION) {
            return_type = self.filter_type(return_type, &mut |c: &mut Checker, t: TypeId| {
                c.check_generator_instantiation_assignability_to_return_type(
                    t,
                    function_flags,
                    Node::NIL, /*errorNode*/
                )
            });
        }
        let mut iteration_types = IterationTypes::default();
        if return_type.is_some() {
            iteration_types =
                self.get_iteration_types_of_generator_function_return_type(return_type, is_async);
        }
        let signature_yield_type = if iteration_types.yield_type.is_some() {
            iteration_types.yield_type
        } else {
            self.any_type
        };
        let signature_next_type = if iteration_types.next_type.is_some() {
            iteration_types.next_type
        } else {
            self.any_type
        };
        let yielded_type = self.get_yielded_type_of_yield_expression(
            node,
            yield_expression_type,
            signature_next_type,
            is_async,
        );
        if return_type.is_some() && yielded_type.is_some() {
            let error_node = if node.expression(self.ast).is_some() {
                node.expression(self.ast)
            } else {
                node
            };
            self.check_type_assignable_to_and_optionally_elaborate(
                yielded_type,
                signature_yield_type,
                error_node,
                node.expression(self.ast),
                None,
                None,
            );
        }
        if node.asterisk_token(self.ast).is_some() {
            let use_ = if is_async {
                IterationUse::ASYNC_YIELD_STAR
            } else {
                IterationUse::YIELD_STAR
            };
            let t = self.get_iteration_type_of_iterable(
                use_,
                IterationTypeKind::RETURN,
                yield_expression_type,
                node.expression(self.ast),
            );
            return if t.is_some() { t } else { self.any_type };
        }
        if return_type.is_some() {
            let t = self.get_iteration_type_of_generator_function_return_type(
                IterationTypeKind::NEXT,
                return_type,
                is_async,
            );
            return if t.is_some() { t } else { self.any_type };
        }
        let mut t = self.get_contextual_iteration_type(IterationTypeKind::NEXT, fn_);
        if t.is_nil() {
            t = self.any_type;
            if self.no_implicit_any && !expression_result_is_unused(self.ast, node) {
                let contextual_type = self.get_contextual_type(node, ContextFlags::NONE);
                if contextual_type.is_nil() || self.is_type_any(contextual_type) {
                    self.error(
                        node,
                        diag::X_yield_expression_implicitly_results_in_an_any_type_because_its_containing_generator_lacks_a_return_type_annotation,
                        args![],
                    );
                }
            }
        }
        t
    }

    // Go: checker/checker.go:11251 getYieldedTypeOfYieldExpression
    pub fn get_yielded_type_of_yield_expression(
        &mut self,
        node: Node,
        expression_type: TypeId,
        sent_type: TypeId,
        is_async: bool,
    ) -> TypeId {
        let error_node = if node.expression(self.ast).is_some() {
            node.expression(self.ast)
        } else {
            node
        };
        let is_yield_star = node.asterisk_token(self.ast).is_some();
        // A `yield*` expression effectively yields everything that its operand yields
        let mut yielded_type = expression_type;
        if is_yield_star {
            yielded_type = self.check_iterated_type_or_element_type(
                if is_async {
                    IterationUse::ASYNC_YIELD_STAR
                } else {
                    IterationUse::YIELD_STAR
                },
                expression_type,
                sent_type,
                error_node,
            );
        }
        if !is_async {
            return yielded_type;
        }
        let message: &'static Message = if is_yield_star {
            diag::Type_of_iterated_elements_of_a_yield_Asterisk_operand_must_either_be_a_valid_promise_or_must_not_contain_a_callable_then_member
        } else {
            diag::Type_of_yield_operand_in_an_async_generator_must_either_be_a_valid_promise_or_must_not_contain_a_callable_then_member
        };
        self.get_awaited_type_ex(yielded_type, error_node, Some(message), args![])
    }
}
