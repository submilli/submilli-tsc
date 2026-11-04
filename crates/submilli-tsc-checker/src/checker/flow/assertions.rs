//! Assertion signatures and the type predicates that a call applies to a
//! reference, with dotted names and explicit types of symbols.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/flow.go:2047 getEffectsSignature
    pub fn get_effects_signature(&mut self, node: Node) -> SignatureId {
        let mut signature = self.signature_links.get(node).effects_signature;
        if signature.is_nil() {
            // A call expression parented by an expression statement is a potential assertion. Other call
            // expressions are potential type predicate function calls. In order to avoid triggering
            // circularities in control flow analysis, we use getTypeOfDottedName when resolving the call
            // target expression of an assertion.
            let mut func_type = TypeId::NIL;
            if is_binary_expression(self.ast, node) {
                let right_type = self.check_non_null_expression(node.right(self.ast));
                func_type = self.get_symbol_has_instance_method_of_object_type(right_type);
            } else if is_expression_statement(self.ast, node.parent(self.ast)) {
                func_type = self
                    .get_type_of_dotted_name(node.expression(self.ast), None /*diagnostic*/);
            } else if node.expression(self.ast).kind(self.ast) != SyntaxKind::SuperKeyword {
                if is_optional_chain(self.ast, node) {
                    let expr_type = self.check_expression(node.expression(self.ast));
                    let optional_type =
                        self.get_optional_expression_type(expr_type, node.expression(self.ast));
                    func_type = self.check_non_null_type(optional_type, node.expression(self.ast));
                } else {
                    func_type = self.check_non_null_expression(node.expression(self.ast));
                }
            }
            let mut apparent_type = TypeId::NIL;
            if func_type.is_some() {
                apparent_type = self.get_apparent_type(func_type);
            }
            let target = if apparent_type.is_some() {
                apparent_type
            } else {
                self.unknown_type
            };
            let signatures = self.get_signatures_of_type(target, SignatureKind::CALL);
            if signatures.len() == 1 && self.sig(signatures[0]).type_parameters.is_empty() {
                signature = signatures[0];
            } else if signatures
                .iter()
                .any(|&s| self.has_type_predicate_or_never_return_type(s))
            {
                signature = self.get_resolved_signature(node, None, CheckMode::NORMAL);
            }
            if !(signature.is_some() && self.has_type_predicate_or_never_return_type(signature)) {
                signature = self.unknown_signature;
            }
            self.signature_links.get(node).effects_signature = signature;
        }
        if signature == self.unknown_signature {
            return SignatureId::NIL;
        }
        signature
    }

    /**
     * Get the type of the `[Symbol.hasInstance]` method of an object type.
     */
    // Go: checker/flow.go:2093 getSymbolHasInstanceMethodOfObjectType
    pub fn get_symbol_has_instance_method_of_object_type(&mut self, t: TypeId) -> TypeId {
        let has_instance_property_name =
            self.get_property_name_for_known_symbol_name("hasInstance");
        if self.all_types_assignable_to_kind(t, TypeFlags::NON_PRIMITIVE) {
            let has_instance_property =
                self.get_property_of_type(t, &self.ast.names.intern(&has_instance_property_name));
            if has_instance_property.is_some() {
                let has_instance_property_type = self.get_type_of_symbol(has_instance_property);
                if has_instance_property_type.is_some()
                    && !self
                        .get_signatures_of_type(has_instance_property_type, SignatureKind::CALL)
                        .is_empty()
                {
                    return has_instance_property_type;
                }
            }
        }
        TypeId::NIL
    }

    // Go: checker/flow.go:2107 getPropertyNameForKnownSymbolName
    pub fn get_property_name_for_known_symbol_name(&mut self, symbol_name: &str) -> String {
        let get_ctor = self.get_global_es_symbol_constructor_symbol_or_nil.clone();
        let ctor_type = get_ctor(self);
        if ctor_type.is_some() {
            let ctor_symbol_type = self.get_type_of_symbol(ctor_type);
            let unique_type = self.get_type_of_property_of_type(
                ctor_symbol_type,
                &self.ast.names.intern(symbol_name),
            );
            if unique_type.is_some() && self.is_type_usable_as_property_name(unique_type) {
                return self.get_property_name_from_type(unique_type);
            }
        }
        format!("{}@{}", INTERNAL_SYMBOL_NAME_PREFIX, symbol_name)
    }

    // We require the dotted function name in an assertion expression to be comprised of identifiers
    // that reference function, method, class or value module symbols; or variable, property or
    // parameter symbols with declarations that have explicit type annotations. Such references are
    // resolvable with no possibility of triggering circularities in control flow analysis.
    // Go: checker/flow.go:2122 getTypeOfDottedName
    // PORT: Go passes the `*ast.Diagnostic` that `c.error` returned, so
    // `getExplicitTypeOfSymbol` can add related info to the stored diagnostic.
    // The stored `&mut Diagnostic` cannot be kept across the checker calls here,
    // so `diagnostic` collects that related info (`None` is Go nil), and the
    // caller adds it to the stored diagnostic (see `check_call_expression`).
    pub fn get_type_of_dotted_name(
        &mut self,
        node: Node,
        mut diagnostic: Option<&mut Vec<Diagnostic>>,
    ) -> TypeId {
        if !node
            .flags(self.ast)
            .intersects(NodeFlags::IN_WITH_STATEMENT)
        {
            match node.kind(self.ast) {
                SyntaxKind::Identifier => {
                    let resolved = self.get_resolved_symbol(node);
                    let symbol = self.get_export_symbol_of_value_symbol_if_exported(resolved);
                    return self.get_explicit_type_of_symbol(symbol, diagnostic);
                }
                SyntaxKind::ThisKeyword => {
                    return self.get_explicit_this_type(node);
                }
                SyntaxKind::SuperKeyword => {
                    return self.check_super_expression(node);
                }
                SyntaxKind::PropertyAccessExpression => {
                    let t = self.get_type_of_dotted_name(
                        node.expression(self.ast),
                        diagnostic.as_deref_mut(),
                    );
                    if t.is_some() {
                        let name = node.name(self.ast);
                        let mut prop = SymbolId::NIL;
                        if is_private_identifier(self.ast, name) {
                            let t_symbol = self.ty(t).symbol;
                            if t_symbol.is_some() {
                                let prop_name = self
                                    .private_identifier_symbol_name(t_symbol, name.text(self.ast));
                                prop = self
                                    .get_property_of_type(t, &self.ast.names.intern(&prop_name));
                            }
                        } else {
                            // PERF: namekeys1. By the name's id, as
                            // `check_property_access_expression`.
                            prop = self.get_property_of_type(t, &name.text_name(self.ast));
                        }
                        if prop.is_some() {
                            return self.get_explicit_type_of_symbol(prop, diagnostic);
                        }
                    }
                }
                SyntaxKind::ParenthesizedExpression => {
                    return self.get_type_of_dotted_name(node.expression(self.ast), diagnostic);
                }
                _ => {}
            }
        }
        TypeId::NIL
    }

    // Go: checker/flow.go:2155 getExplicitTypeOfSymbol
    // PORT: `diagnostic` collects the related info (see `get_type_of_dotted_name`).
    pub fn get_explicit_type_of_symbol(
        &mut self,
        symbol: SymbolId,
        diagnostic: Option<&mut Vec<Diagnostic>>,
    ) -> TypeId {
        let symbol = self.resolve_symbol(symbol);
        if !self.resolving_explicit_type_of_symbol.insert(symbol) {
            return TypeId::NIL;
        }
        // PORT: Go `defer c.resolvingExplicitTypeOfSymbol.Delete(symbol)`. The
        // body is in `get_explicit_type_of_symbol_worker`, so every return path
        // deletes the symbol here. A panic skips the delete, as it skips the
        // pops of the other checker stacks (`type_resolutions`).
        let result = self.get_explicit_type_of_symbol_worker(symbol, diagnostic);
        self.resolving_explicit_type_of_symbol.remove(&symbol);
        result
    }

    // PORT: Rust-only: the part of Go `getExplicitTypeOfSymbol` after the
    // `resolvingExplicitTypeOfSymbol` guard. `symbol` is already resolved.
    fn get_explicit_type_of_symbol_worker(
        &mut self,
        symbol: SymbolId,
        mut diagnostic: Option<&mut Vec<Diagnostic>>,
    ) -> TypeId {
        let flags = self.sym(symbol).flags;
        if flags.intersects(
            SymbolFlags::FUNCTION
                | SymbolFlags::METHOD
                | SymbolFlags::CLASS
                | SymbolFlags::VALUE_MODULE,
        ) {
            return self.get_type_of_symbol(symbol);
        }
        if flags.intersects(SymbolFlags::VARIABLE | SymbolFlags::PROPERTY) {
            if self.sym(symbol).check_flags.intersects(CheckFlags::MAPPED) {
                let origin = self.mapped_symbol_links.get(symbol).synthetic_origin;
                if origin.is_some()
                    && self
                        .get_explicit_type_of_symbol(origin, diagnostic.as_deref_mut())
                        .is_some()
                {
                    return self.get_type_of_symbol(symbol);
                }
            }
            let declaration = self.sym(symbol).value_declaration;
            if declaration.is_some() {
                if self.is_declaration_with_explicit_type_annotation(declaration) {
                    return self.get_type_of_symbol(symbol);
                }
                if is_variable_declaration(self.ast, declaration)
                    && is_for_of_statement(self.ast, declaration.parent(self.ast).parent(self.ast))
                {
                    let statement = declaration.parent(self.ast).parent(self.ast);
                    let expression_type = self.get_type_of_dotted_name(
                        statement.expression(self.ast),
                        None, /*diagnostic*/
                    );
                    if expression_type.is_some() {
                        let use_ = if statement.await_modifier(self.ast).is_some() {
                            IterationUse::FOR_AWAIT_OF
                        } else {
                            IterationUse::FOR_OF
                        };
                        let undefined_type = self.undefined_type;
                        return self.check_iterated_type_or_element_type(
                            use_,
                            expression_type,
                            undefined_type,
                            Node::NIL, /*errorNode*/
                        );
                    }
                }
                if let Some(diagnostic) = diagnostic {
                    let symbol_name = self.symbol_to_string(symbol);
                    let related = create_diagnostic_for_node(
                        self.ast,
                        declaration,
                        diag::X_0_needs_an_explicit_type_annotation,
                        args![symbol_name],
                    );
                    diagnostic.push(related);
                }
            }
        }
        TypeId::NIL
    }

    // Go: checker/flow.go:2197 isDeclarationWithExplicitTypeAnnotation
    pub fn is_declaration_with_explicit_type_annotation(&mut self, node: Node) -> bool {
        (is_variable_declaration(self.ast, node)
            || is_property_declaration(self.ast, node)
            || is_property_signature_declaration(self.ast, node)
            || is_parameter_declaration(self.ast, node))
            && node.type_(self.ast).is_some()
            || self.is_expando_property_function_with_return_type_annotation(node)
    }

    // Go: checker/flow.go:2202 isExpandoPropertyFunctionWithReturnTypeAnnotation
    pub fn is_expando_property_function_with_return_type_annotation(&mut self, node: Node) -> bool {
        if is_binary_expression(self.ast, node) {
            let expr = node.right(self.ast);
            if is_function_like(self.ast, expr) && expr.type_(self.ast).is_some() {
                return true;
            }
        }
        false
    }

    // Go: checker/flow.go:2211 hasTypePredicateOrNeverReturnType
    pub fn has_type_predicate_or_never_return_type(&mut self, sig: SignatureId) -> bool {
        if self.get_type_predicate_of_signature(sig).is_some() {
            return true;
        }
        let declaration = self.sig(sig).declaration;
        if declaration.is_some() {
            let mut return_type = self.get_return_type_from_annotation(declaration);
            if return_type.is_nil() {
                return_type = self.unknown_type;
            }
            return self.ty(return_type).flags.intersects(TypeFlags::NEVER);
        }
        false
    }

    // Go: checker/flow.go:2215 getExplicitThisType
    pub fn get_explicit_this_type(&mut self, node: Node) -> TypeId {
        let container = get_this_container(
            self.ast, node, false, /*includeArrowFunctions*/
            false, /*includeClassComputedPropertyName*/
        );
        if is_function_like(self.ast, container) {
            let signature = self.get_signature_from_declaration(container);
            let this_parameter = self.sig(signature).this_parameter;
            if this_parameter.is_some() {
                return self.get_explicit_type_of_symbol(this_parameter, None);
            }
        }
        if container.parent(self.ast).is_some()
            && is_class_like(self.ast, container.parent(self.ast))
        {
            let symbol = self.get_symbol_of_declaration(container.parent(self.ast));
            if is_static(self.ast, container) {
                return self.get_type_of_symbol(symbol);
            } else {
                let declared = self.get_declared_type_of_symbol(symbol);
                return self.ty(declared).as_interface_type().this_type;
            }
        }
        TypeId::NIL
    }

    // Go: checker/flow.go:2451 getTypePredicateArgument
    pub fn get_type_predicate_argument(
        &mut self,
        predicate: TypePredicateId,
        call_expression: Node,
    ) -> Node {
        let kind = self.pred(predicate).kind;
        let parameter_index = self.pred(predicate).parameter_index;
        if kind == TypePredicateKind::IDENTIFIER || kind == TypePredicateKind::ASSERTS_IDENTIFIER {
            let arguments = call_expression.arguments(self.ast);
            if parameter_index >= 0 && (parameter_index as usize) < arguments.len() {
                return arguments.get(parameter_index as usize);
            }
        } else {
            let invoked_expression =
                skip_parentheses(self.ast, call_expression.expression(self.ast));
            if is_access_expression(self.ast, invoked_expression) {
                return skip_parentheses(self.ast, invoked_expression.expression(self.ast));
            }
        }
        Node::NIL
    }
}
