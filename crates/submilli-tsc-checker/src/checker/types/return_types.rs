//! Return types of signatures and bodies, promise and generator return types, and
//! inferred type predicates.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:20437 getReturnTypeOfSignature
    pub fn get_return_type_of_signature(&mut self, sig: SignatureId) -> TypeId {
        if self.sig(sig).resolved_return_type.is_some() {
            return self.sig(sig).resolved_return_type;
        }
        if !self.push_type_resolution(
            TypeSystemEntity::Signature(sig),
            TypeSystemPropertyName::RESOLVED_RETURN_TYPE,
        ) {
            return self.error_type;
        }
        let target = self.sig(sig).target;
        let mapper = self.sig(sig).mapper;
        let composite = self.sig(sig).composite.clone();
        let declaration = self.sig(sig).declaration;
        let mut t: TypeId;
        if target.is_some() {
            let target_return_type = self.get_return_type_of_signature(target);
            t = self.instantiate_type(target_return_type, mapper);
        } else if let Some(composite) = composite {
            let mut return_types = Vec::with_capacity(composite.signatures.len());
            for &s in &composite.signatures {
                return_types.push(self.get_return_type_of_signature(s));
            }
            let combined = self.get_union_or_intersection_type(
                &return_types,
                composite.is_union,
                UnionReduction::SUBTYPE,
            );
            t = self.instantiate_type(combined, mapper);
        } else {
            t = self.get_return_type_from_annotation(declaration);
            if t.is_nil() {
                if !node_is_missing(self.ast, declaration.body(self.ast)) {
                    t = self.get_return_type_from_body(declaration, CheckMode::NORMAL);
                    // SUBMILLI INTERVENTION (D-1525): a function that returns
                    // what a key read of the value of `Object.assign` returns
                    // no value of its own type (`hook_returned_by_itself`, row
                    // `object-assign-record-source`, O-596); Go:
                    // checker/checker.go:getReturnTypeOfSignature
                    t = self.hook_returned_by_itself(declaration, t);
                } else {
                    t = self.any_type;
                }
            }
        }
        let flags = self.sig(sig).flags;
        if flags.intersects(SignatureFlags::IS_INNER_CALL_CHAIN) {
            t = self.add_optional_type_marker(t);
        } else if flags.intersects(SignatureFlags::IS_OUTER_CALL_CHAIN) {
            t = self.get_optional_type(t, false /*isProperty*/);
        }
        if !self.pop_type_resolution() {
            if declaration.is_some() {
                let type_node = declaration.type_(self.ast);
                if type_node.is_some() {
                    self.error(
                        type_node,
                        diag::Return_type_annotation_circularly_references_itself,
                        args![],
                    );
                } else if self.no_implicit_any {
                    let name = get_name_of_declaration(self.ast, declaration);
                    if name.is_some() {
                        self.error(
                            name,
                            diag::X_0_implicitly_has_return_type_any_because_it_does_not_have_a_return_type_annotation_and_is_referenced_directly_or_indirectly_in_one_of_its_return_expressions,
                            args![declaration_name_to_string(self.ast, name)],
                        );
                    } else {
                        self.error(
                            declaration,
                            diag::Function_implicitly_has_return_type_any_because_it_does_not_have_a_return_type_annotation_and_is_referenced_directly_or_indirectly_in_one_of_its_return_expressions,
                            args![],
                        );
                    }
                }
            }
            t = self.any_type;
        }
        if self.sig(sig).resolved_return_type.is_nil() {
            self.sig_mut(sig).resolved_return_type = t;
        }
        self.sig(sig).resolved_return_type
    }

    // Go: checker/checker.go:20487 getNonCircularReturnTypeOfSignature
    pub fn get_non_circular_return_type_of_signature(&mut self, sig: SignatureId) -> TypeId {
        if self.is_resolving_return_type_of_signature(sig) {
            return self.any_type;
        }
        self.get_return_type_of_signature(sig)
    }

    // Go: checker/checker.go:20494 getReturnTypeFromAnnotation
    pub fn get_return_type_from_annotation(&mut self, declaration: Node) -> TypeId {
        if is_constructor_declaration(self.ast, declaration) {
            let merged = self.get_merged_symbol(declaration.parent(self.ast).symbol(self.ast));
            return self.get_declared_type_of_class_or_interface(merged);
        }
        let return_type = declaration.type_(self.ast);
        if return_type.is_some() {
            return self.get_type_from_type_node(return_type);
        }
        if is_get_accessor_declaration(self.ast, declaration) && self.has_bindable_name(declaration)
        {
            let symbol = self.get_symbol_of_declaration(declaration);
            let set_accessor =
                get_declaration_of_kind(self.ast, &self.symbols, symbol, SyntaxKind::SetAccessor);
            return self.get_annotated_accessor_type(set_accessor);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:20534 getAnnotatedAccessorType
    pub fn get_annotated_accessor_type(&mut self, accessor: Node) -> TypeId {
        let node = self.get_annotated_accessor_type_node(accessor);
        if node.is_some() {
            return self.get_type_from_type_node(node);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:20542 getAnnotatedAccessorTypeNode
    pub fn get_annotated_accessor_type_node(&self, accessor: Node) -> Node {
        if accessor.is_some() {
            match accessor.kind(self.ast) {
                SyntaxKind::GetAccessor | SyntaxKind::PropertyDeclaration => {
                    return accessor.type_(self.ast);
                }
                SyntaxKind::SetAccessor => {
                    return get_effective_set_accessor_type_annotation_node(self.ast, accessor);
                }
                _ => {}
            }
        }
        Node::NIL
    }
}

// Go: checker/checker.go:20554 getEffectiveSetAccessorTypeAnnotationNode
pub fn get_effective_set_accessor_type_annotation_node(ast: &Ast, node: Node) -> Node {
    let param = get_set_accessor_value_parameter(ast, node);
    if param.is_some() {
        return param.type_(ast);
    }
    Node::NIL
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:20562 getReturnTypeFromBody
    pub fn get_return_type_from_body(&mut self, fn_: Node, check_mode: CheckMode) -> TypeId {
        let body = fn_.body(self.ast);
        if body.is_nil() {
            return self.error_type;
        }
        let function_flags = get_function_flags(self.ast, fn_);
        let is_async = function_flags.intersects(FunctionFlags::ASYNC);
        let is_generator = function_flags.intersects(FunctionFlags::GENERATOR);
        let mut return_type = TypeId::NIL;
        let mut yield_type = TypeId::NIL;
        let mut next_type = TypeId::NIL;
        let mut fallback_return_type = self.void_type;
        if !is_block(self.ast, body) {
            return_type = self.check_expression_cached_ex(
                body,
                check_mode.without(CheckMode::SKIP_GENERIC_FUNCTIONS),
            );
            if self.is_const_context(body) {
                return_type = self.get_regular_type_of_literal_type(return_type);
            }
            if is_async {
                // From within an async function you can return either a non-promise value or a promise. Any
                // Promise/A+ compatible implementation will always assimilate any foreign promise, so the
                // return type of the body should be unwrapped to its awaited type, which we will wrap in
                // the native Promise<T> type later in this function.
                let awaited = self.check_awaited_type(
                    return_type,
                    false, /*withAlias*/
                    fn_,   /*errorNode*/
                    diag::The_return_type_of_an_async_function_must_either_be_a_valid_promise_or_must_not_contain_a_callable_then_member,
                );
                return_type = self.unwrap_awaited_type(awaited);
            }
        } else if is_generator {
            let (return_types, is_never_returning) =
                self.check_and_aggregate_return_expression_types(fn_, check_mode);
            if is_never_returning {
                fallback_return_type = self.never_type;
            } else if !return_types.is_empty() {
                return_type = self.get_union_type_ex(
                    &return_types,
                    UnionReduction::SUBTYPE,
                    None,
                    TypeId::NIL,
                );
            }
            let (yield_types, next_types) =
                self.check_and_aggregate_yield_operand_types(fn_, check_mode);
            if !yield_types.is_empty() {
                yield_type = self.get_union_type_ex(
                    &yield_types,
                    UnionReduction::SUBTYPE,
                    None,
                    TypeId::NIL,
                );
            }
            if !next_types.is_empty() {
                next_type = self.get_intersection_type(&next_types);
            }
        } else {
            let (types, is_never_returning) =
                self.check_and_aggregate_return_expression_types(fn_, check_mode);
            if is_never_returning {
                // For an async function, the return type will not be never, but rather a Promise for never.
                if function_flags.intersects(FunctionFlags::ASYNC) {
                    let never_type = self.never_type;
                    return self.create_promise_return_type(fn_, never_type);
                }
                // Normal function
                return self.never_type;
            }
            if types.is_empty() {
                // For an async function, the return type will not be void/undefined, but rather a Promise for void/undefined.
                let contextual_return_type =
                    self.get_contextual_return_type(fn_, ContextFlags::NONE);
                let return_type: TypeId;
                let mut has_undefined = false;
                if contextual_return_type.is_some() {
                    let unwrapped = self.unwrap_return_type(contextual_return_type, function_flags);
                    let void_type = self.void_type;
                    let t = type_or_else(unwrapped, void_type);
                    has_undefined = self.some_type(t, &mut |c: &mut Checker, t: TypeId| {
                        c.ty(t).flags.intersects(TypeFlags::UNDEFINED)
                    });
                }
                if has_undefined {
                    return_type = self.undefined_type;
                } else {
                    return_type = self.void_type;
                }
                if function_flags.intersects(FunctionFlags::ASYNC) {
                    return self.create_promise_return_type(fn_, return_type);
                }
                // Normal function
                return return_type;
            }
            // Return a union of the return expression types.
            // SUBMILLI INTERVENTION (D-1392): what this union drops is noted
            // at the function, whose returns are its operands, and not at
            // the node that asked for its return type first (`uniting_returns`,
            // `profile::absorbed`); Go: checker/checker.go:getReturnTypeFromBody
            return_type = self.uniting_returns(fn_, |c| {
                c.get_union_type_ex(&types, UnionReduction::SUBTYPE, None, TypeId::NIL)
            });
        }
        if return_type.is_some() || yield_type.is_some() || next_type.is_some() {
            if yield_type.is_some() {
                self.report_errors_from_widening(fn_, yield_type, WideningKind::GENERATOR_YIELD);
            }
            if return_type.is_some() {
                self.report_errors_from_widening(fn_, return_type, WideningKind::FUNCTION_RETURN);
            }
            if next_type.is_some() {
                self.report_errors_from_widening(fn_, next_type, WideningKind::GENERATOR_NEXT);
            }
            if return_type.is_some() && self.is_unit_type(return_type)
                || yield_type.is_some() && self.is_unit_type(yield_type)
                || next_type.is_some() && self.is_unit_type(next_type)
            {
                let contextual_signature =
                    self.get_contextual_signature_for_function_like_declaration(fn_);
                let mut contextual_type = TypeId::NIL;
                if contextual_signature.is_nil() {
                    // No contextual type
                } else if contextual_signature == self.get_signature_from_declaration(fn_) {
                    if !is_generator {
                        contextual_type = return_type;
                    }
                } else {
                    let sig_return_type = self.get_return_type_of_signature(contextual_signature);
                    contextual_type =
                        self.instantiate_contextual_type(sig_return_type, fn_, ContextFlags::NONE);
                }
                if is_generator {
                    yield_type = self
                        .get_widened_literal_like_type_for_contextual_iteration_type_if_needed(
                            yield_type,
                            contextual_type,
                            IterationTypeKind::YIELD,
                            is_async,
                        );
                    return_type = self
                        .get_widened_literal_like_type_for_contextual_iteration_type_if_needed(
                            return_type,
                            contextual_type,
                            IterationTypeKind::RETURN,
                            is_async,
                        );
                    next_type = self
                        .get_widened_literal_like_type_for_contextual_iteration_type_if_needed(
                            next_type,
                            contextual_type,
                            IterationTypeKind::NEXT,
                            is_async,
                        );
                } else {
                    return_type = self
                        .get_widened_literal_like_type_for_contextual_return_type_if_needed(
                            return_type,
                            contextual_type,
                            is_async,
                        );
                }
            }
            if yield_type.is_some() {
                yield_type = self.get_widened_type(yield_type);
            }
            if return_type.is_some() {
                return_type = self.get_widened_type(return_type);
            }
            if next_type.is_some() {
                next_type = self.get_widened_type(next_type);
            }
        }
        if return_type.is_nil() {
            return_type = fallback_return_type;
        }
        if is_generator {
            if yield_type.is_nil() {
                yield_type = self.never_type;
            }
            if next_type.is_nil() {
                next_type = self.get_contextual_iteration_type(IterationTypeKind::NEXT, fn_);
                if next_type.is_nil() {
                    next_type = self.unknown_type;
                }
            }
            return self.create_generator_type(yield_type, return_type, next_type, is_async);
        }
        // From within an async function you can return either a non-promise value or a promise. Any
        // Promise/A+ compatible implementation will always assimilate any foreign promise, so the
        // return type of the body is awaited type of the body, wrapped in a native Promise<T> type.
        if is_async {
            return self.create_promise_type(return_type);
        }
        return_type
    }

    // Returns the aggregated list of return types, plus a bool indicating a never-returning function.
    // Go: checker/checker.go:20695 checkAndAggregateReturnExpressionTypes
    pub fn check_and_aggregate_return_expression_types(
        &mut self,
        fn_: Node,
        check_mode: CheckMode,
    ) -> (Vec<TypeId>, bool) {
        let function_flags = get_function_flags(self.ast, fn_);
        let mut aggregated_types: Vec<TypeId> = Vec::new();
        let mut has_return_with_no_expression = self.function_has_implicit_return(fn_);
        let mut has_return_of_type_never = false;
        for_each_return_statement(
            self.ast,
            fn_.body(self.ast),
            &mut |return_statement: Node| -> bool {
                let mut expr = return_statement.expression(self.ast);
                if expr.is_nil() {
                    has_return_with_no_expression = true;
                    return false;
                }
                expr = skip_parentheses(self.ast, expr);
                // Bare calls to this same function don't contribute to inference
                // and `return await` is also safe to unwrap here
                if function_flags.intersects(FunctionFlags::ASYNC)
                    && is_await_expression(self.ast, expr)
                {
                    expr = skip_parentheses(self.ast, expr.expression(self.ast));
                }
                // PORT: the Go `&&` chain is split so each call runs only when Go would run it.
                let mut is_bare_self_call = false;
                if is_call_expression(self.ast, expr)
                    && is_identifier(self.ast, expr.expression(self.ast))
                {
                    let callee_type = self.check_expression_cached(expr.expression(self.ast));
                    let merged = self.get_merged_symbol(fn_.symbol(self.ast));
                    if self.ty(callee_type).symbol == merged
                        && (!is_function_expression_or_arrow_function(
                            self.ast,
                            self.sym(fn_.symbol(self.ast)).value_declaration,
                        ) || self.is_constant_reference(expr.expression(self.ast)))
                    {
                        is_bare_self_call = true;
                    }
                }
                if is_bare_self_call {
                    has_return_of_type_never = true;
                    return false;
                }
                // SUBMILLI INTERVENTION (D-230): the function's return
                // type comes from this check where the pin keeps it, so
                // the typed facts' record of the returned expression is
                // pinned to it (`Checker::pinning`: the same call, the
                // same type); Go:
                // checker.go:checkAndAggregateReturnExpressionTypes
                let mut t = self.pinning(expr, |checker| {
                    checker.check_expression_cached_ex(
                        expr,
                        check_mode.without(CheckMode::SKIP_GENERIC_FUNCTIONS),
                    )
                });
                if function_flags.intersects(FunctionFlags::ASYNC) {
                    // From within an async function you can return either a non-promise value or a promise. Any
                    // Promise/A+ compatible implementation will always assimilate any foreign promise, so the
                    // return type of the body should be unwrapped to its awaited type, which should be wrapped in
                    // the native Promise<T> type by the caller.
                    let awaited = self.check_awaited_type(
                    t,
                    false, /*withAlias*/
                    fn_,
                    diag::The_return_type_of_an_async_function_must_either_be_a_valid_promise_or_must_not_contain_a_callable_then_member,
                );
                    t = self.unwrap_awaited_type(awaited);
                }
                if self.ty(t).flags.intersects(TypeFlags::NEVER) {
                    has_return_of_type_never = true;
                }
                if self.is_const_context(expr) {
                    t = self.get_regular_type_of_literal_type(t);
                }
                append_if_unique(&mut aggregated_types, t);
                false
            },
        );
        if aggregated_types.is_empty()
            && !has_return_with_no_expression
            && (has_return_of_type_never || may_return_never(self.ast, fn_))
        {
            return (Vec::new(), true);
        }
        if self.strict_null_checks && !aggregated_types.is_empty() && has_return_with_no_expression
        {
            let undefined_type = self.undefined_type;
            append_if_unique(&mut aggregated_types, undefined_type);
        }
        (aggregated_types, false)
    }

    // Go: checker/checker.go:20743 functionHasImplicitReturn
    pub fn function_has_implicit_return(&mut self, fn_: Node) -> bool {
        let end_flow_node = fn_.end_flow_node(self.ast);
        end_flow_node.is_some() && self.is_reachable_flow_node(end_flow_node)
    }
}

// Go: checker/checker.go:20748 mayReturnNever
pub fn may_return_never(ast: &Ast, fn_: Node) -> bool {
    match fn_.kind(ast) {
        SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction => return true,
        SyntaxKind::MethodDeclaration => return is_object_literal_expression(ast, fn_.parent(ast)),
        _ => {}
    }
    false
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:20758 checkAndAggregateYieldOperandTypes
    pub fn check_and_aggregate_yield_operand_types(
        &mut self,
        fn_: Node,
        check_mode: CheckMode,
    ) -> (Vec<TypeId>, Vec<TypeId>) {
        let mut yield_types: Vec<TypeId> = Vec::new();
        let mut next_types: Vec<TypeId> = Vec::new();
        let is_async = get_function_flags(self.ast, fn_).intersects(FunctionFlags::ASYNC);
        for_each_yield_expression(
            self.ast,
            fn_.body(self.ast),
            &mut |yield_expr: Node| -> bool {
                let mut yield_expr_type = self.undefined_widening_type;
                if yield_expr.expression(self.ast).is_some() {
                    yield_expr_type = self.check_expression_ex(
                        yield_expr.expression(self.ast),
                        check_mode.without(CheckMode::SKIP_GENERIC_FUNCTIONS),
                    );
                }
                if yield_expr.expression(self.ast).is_some()
                    && self.is_const_context(yield_expr.expression(self.ast))
                {
                    yield_expr_type = self.get_regular_type_of_literal_type(yield_expr_type);
                }
                let any_type = self.any_type;
                let yielded = self.get_yielded_type_of_yield_expression(
                    yield_expr,
                    yield_expr_type,
                    any_type,
                    is_async,
                );
                append_if_unique(&mut yield_types, yielded);
                let next_type: TypeId;
                if yield_expr.asterisk_token(self.ast).is_some() {
                    let use_ = if is_async {
                        IterationUse::ASYNC_YIELD_STAR
                    } else {
                        IterationUse::YIELD_STAR
                    };
                    let iteration_types = self.get_iteration_types_of_iterable(
                        yield_expr_type,
                        use_,
                        yield_expr.expression(self.ast),
                    );
                    next_type = iteration_types.next_type;
                } else {
                    next_type = self.get_contextual_type(yield_expr, ContextFlags::NONE);
                }
                if next_type.is_some() {
                    append_if_unique(&mut next_types, next_type);
                }
                false
            },
        );
        (yield_types, next_types)
    }

    // Go: checker/checker.go:20784 createPromiseType
    pub fn create_promise_type(&mut self, promised_type: TypeId) -> TypeId {
        // creates a `Promise<T>` type where `T` is the promisedType argument
        let get_global_promise_type_checked = self.get_global_promise_type_checked.clone();
        let global_promise_type = get_global_promise_type_checked(self);
        if global_promise_type != self.empty_generic_type {
            // if the promised type is itself a promise, get the underlying type; otherwise, fallback to the promised type
            // Unwrap an `Awaited<T>` to `T` to improve inference.
            let unwrapped = self.unwrap_awaited_type(promised_type);
            let awaited = self.get_awaited_type_no_alias(unwrapped);
            let promised_type = type_or_else(awaited, self.unknown_type);
            return self.create_type_reference(global_promise_type, &[promised_type]);
        }
        self.unknown_type
    }

    // Go: checker/checker.go:20796 createPromiseLikeType
    pub fn create_promise_like_type(&mut self, promised_type: TypeId) -> TypeId {
        // creates a `PromiseLike<T>` type where `T` is the promisedType argument
        let get_global_promise_like_type = self.get_global_promise_like_type.clone();
        let global_promise_like_type = get_global_promise_like_type(self);
        if global_promise_like_type != self.empty_generic_type {
            // if the promised type is itself a promise, get the underlying type; otherwise, fallback to the promised type
            // Unwrap an `Awaited<T>` to `T` to improve inference.
            let unwrapped = self.unwrap_awaited_type(promised_type);
            let awaited = self.get_awaited_type_no_alias(unwrapped);
            let promised_type = type_or_else(awaited, self.unknown_type);
            return self.create_type_reference(global_promise_like_type, &[promised_type]);
        }
        self.unknown_type
    }

    // Go: checker/checker.go:20808 createPromiseReturnType
    pub fn create_promise_return_type(&mut self, fn_: Node, promised_type: TypeId) -> TypeId {
        let promise_type = self.create_promise_type(promised_type);
        if promise_type == self.unknown_type {
            let message: &'static Message = if is_import_call(self.ast, fn_) {
                diag::A_dynamic_import_call_returns_a_Promise_Make_sure_you_have_a_declaration_for_Promise_or_include_ES2015_in_your_lib_option
            } else {
                diag::An_async_function_or_method_must_return_a_Promise_Make_sure_you_have_a_declaration_for_Promise_or_include_ES2015_in_your_lib_option
            };
            self.error(fn_, message, args![]);
            return self.error_type;
        }
        let get_global_promise_constructor_symbol =
            self.get_global_promise_constructor_symbol.clone();
        if get_global_promise_constructor_symbol(self).is_nil() {
            let message: &'static Message = if is_import_call(self.ast, fn_) {
                diag::A_dynamic_import_call_in_ES5_requires_the_Promise_constructor_Make_sure_you_have_a_declaration_for_the_Promise_constructor_or_include_ES2015_in_your_lib_option
            } else {
                diag::An_async_function_or_method_in_ES5_requires_the_Promise_constructor_Make_sure_you_have_a_declaration_for_the_Promise_constructor_or_include_ES2015_in_your_lib_option
            };
            self.error(fn_, message, args![]);
        }
        promise_type
    }

    // Go: checker/checker.go:20824 unwrapReturnType
    pub fn unwrap_return_type(
        &mut self,
        return_type: TypeId,
        function_flags: FunctionFlags,
    ) -> TypeId {
        let is_generator = function_flags.intersects(FunctionFlags::GENERATOR);
        let is_async = function_flags.intersects(FunctionFlags::ASYNC);
        if is_generator {
            let return_iteration_type = self.get_iteration_type_of_generator_function_return_type(
                IterationTypeKind::RETURN,
                return_type,
                is_async,
            );
            if return_iteration_type.is_nil() {
                return self.error_type;
            }
            if is_async {
                let unwrapped = self.unwrap_awaited_type(return_iteration_type);
                return self.get_awaited_type_no_alias(unwrapped);
            }
            return return_iteration_type;
        }
        if is_async {
            let awaited = self.get_awaited_type_no_alias(return_type);
            return type_or_else(awaited, self.error_type);
        }
        return_type
    }

    // Go: checker/checker.go:20843 getWidenedLiteralLikeTypeForContextualReturnTypeIfNeeded
    pub fn get_widened_literal_like_type_for_contextual_return_type_if_needed(
        &mut self,
        t: TypeId,
        contextual_signature_return_type: TypeId,
        is_async: bool,
    ) -> TypeId {
        let mut t = t;
        if t.is_some() && self.is_unit_type(t) {
            let mut contextual_type = TypeId::NIL;
            if contextual_signature_return_type.is_nil() {
                // No contextual type
            } else if is_async {
                contextual_type =
                    self.get_promised_type_of_promise(contextual_signature_return_type);
            } else {
                contextual_type = contextual_signature_return_type;
            }
            t = self.get_widened_literal_like_type_for_contextual_type(t, contextual_type);
        }
        t
    }

    // Go: checker/checker.go:20859 getWidenedLiteralLikeTypeForContextualIterationTypeIfNeeded
    pub fn get_widened_literal_like_type_for_contextual_iteration_type_if_needed(
        &mut self,
        t: TypeId,
        contextual_signature_return_type: TypeId,
        kind: IterationTypeKind,
        is_async_generator: bool,
    ) -> TypeId {
        let mut t = t;
        if t.is_some() && self.is_unit_type(t) {
            let mut contextual_type = TypeId::NIL;
            if contextual_signature_return_type.is_some() {
                contextual_type = self.get_iteration_type_of_generator_function_return_type(
                    kind,
                    contextual_signature_return_type,
                    is_async_generator,
                );
            }
            t = self.get_widened_literal_like_type_for_contextual_type(t, contextual_type);
        }
        t
    }

    // Go: checker/checker.go:20870 createGeneratorType
    pub fn create_generator_type(
        &mut self,
        yield_type: TypeId,
        return_type: TypeId,
        next_type: TypeId,
        is_async_generator: bool,
    ) -> TypeId {
        let resolver = if is_async_generator {
            self.async_iteration_types_resolver.clone()
        } else {
            self.sync_iteration_types_resolver.clone()
        };
        let global_generator_type = (resolver.get_global_generator_type)(self);
        let resolved_yield =
            (resolver.resolve_iteration_type)(self, yield_type, Node::NIL /*errorNode*/);
        let yield_type = type_or_else(resolved_yield, self.unknown_type);
        let resolved_return =
            (resolver.resolve_iteration_type)(self, return_type, Node::NIL /*errorNode*/);
        let return_type = type_or_else(resolved_return, self.unknown_type);
        if global_generator_type == self.empty_generic_type {
            // Fall back to the global IterableIterator type.
            let global_iterable_iterator_type = (resolver.get_global_iterable_iterator_type)(self);
            if global_iterable_iterator_type != self.empty_generic_type {
                return self.create_type_from_generic_global_type(
                    global_iterable_iterator_type,
                    &[yield_type, return_type, next_type],
                );
            }
            // The global Generator type doesn't exist, so report an error
            (resolver.get_global_iterable_iterator_type_checked)(self);
            return self.empty_object_type;
        }
        self.create_type_from_generic_global_type(
            global_generator_type,
            &[yield_type, return_type, next_type],
        )
    }

    // Go: checker/checker.go:20971 getTypePredicateFromBody
    pub fn get_type_predicate_from_body(&mut self, fn_: Node) -> TypePredicateId {
        match fn_.kind(self.ast) {
            SyntaxKind::Constructor | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                return TypePredicateId::NIL;
            }
            _ => {}
        }
        let function_flags = get_function_flags(self.ast, fn_);
        if function_flags != FunctionFlags::NORMAL {
            return TypePredicateId::NIL;
        }
        // Only attempt to infer a type predicate if there's exactly one return.
        let mut single_return = Node::NIL;
        let body = fn_.body(self.ast);
        if body.is_some() && !is_block(self.ast, body) {
            // arrow function
            single_return = body;
        } else {
            let bailed_early =
                for_each_return_statement(self.ast, body, |return_statement: Node| {
                    if single_return.is_some() || return_statement.expression(self.ast).is_nil() {
                        return true;
                    }
                    single_return = return_statement.expression(self.ast);
                    false
                });
            if bailed_early || single_return.is_nil() || self.function_has_implicit_return(fn_) {
                return TypePredicateId::NIL;
            }
        }
        self.check_if_expression_refines_any_parameter(fn_, single_return)
    }

    // Go: checker/checker.go:21001 checkIfExpressionRefinesAnyParameter
    pub fn check_if_expression_refines_any_parameter(
        &mut self,
        fn_: Node,
        expr: Node,
    ) -> TypePredicateId {
        let expr = skip_parentheses(self.ast, expr);
        let return_type = self.check_expression_cached(expr);
        if !self.ty(return_type).flags.intersects(TypeFlags::BOOLEAN) {
            return TypePredicateId::NIL;
        }
        for (i, param) in fn_.parameters(self.ast).iter().enumerate() {
            let init_type = self.get_type_of_symbol(param.symbol(self.ast));
            if init_type.is_nil()
                || self.ty(init_type).flags.intersects(TypeFlags::BOOLEAN)
                || !is_identifier(self.ast, param.name(self.ast))
                || self.is_symbol_assigned(param.symbol(self.ast))
                || is_rest_parameter(self.ast, param)
            {
                // Refining "x: boolean" to "x is true" or "x is false" isn't useful.
                continue;
            }
            let true_type = self.check_if_expression_refines_parameter(fn_, expr, param, init_type);
            if true_type.is_some() {
                return self.new_type_predicate(
                    TypePredicateKind::IDENTIFIER,
                    param.name(self.ast).text(self.ast),
                    i as i32,
                    true_type,
                );
            }
        }
        TypePredicateId::NIL
    }

    // Go: checker/checker.go:21021 checkIfExpressionRefinesParameter
    pub fn check_if_expression_refines_parameter(
        &mut self,
        fn_: Node,
        expr: Node,
        param: Node,
        init_type: TypeId,
    ) -> TypeId {
        let mut antecedent = get_flow_node_of_node(self.ast, expr);
        if antecedent.is_nil() && is_return_statement(self.ast, expr.parent(self.ast)) {
            antecedent = get_flow_node_of_node(self.ast, expr.parent(self.ast));
        }
        // PORT: Go allocates synthetic `&ast.FlowNode{...}` values here. Binder
        // flow nodes are read-only `&'static` data, so the checker creates
        // them through `new_synthetic_flow_node` (see contract gaps).
        if antecedent.is_nil() {
            antecedent = self.new_synthetic_flow_node(FlowFlags::START, Node::NIL, FlowNodeId::NIL);
        }
        let true_condition =
            self.new_synthetic_flow_node(FlowFlags::TRUE_CONDITION, expr, antecedent);
        // SUBMILLI INTERVENTION (O-190): in `submilli` mode a walk of its own,
        // to which a value's truth is TypeScript's (`flow_type_of_predicate`,
        // row `empty-object-route-truthiness`, D-1209); Go:
        // checker/checker.go:checkIfExpressionRefinesParameter
        let true_type = self.flow_type_of_predicate(
            param.name(self.ast),
            (init_type, init_type),
            fn_,
            true_condition,
        );
        // SUBMILLI INTERVENTION (O-190): nor where the test refines nothing but
        // to TypeScript, as `!y` of a `Record<string, unknown>`, whose type is
        // `false` to it (`hook_refines_to_nothing`, row
        // `empty-object-route-truthiness`, D-1209); Go:
        // checker/checker.go:checkIfExpressionRefinesParameter
        if true_type == init_type
            || self.hook_refines_to_nothing(true_type, param, init_type, (fn_, true_condition))
        {
            return TypeId::NIL;
        }
        // "x is T" means that x is T if and only if it returns true. If it returns false then x is not T.
        // This means that if the function is called with an argument of type trueType, there can't be anything left in the `else` branch. It must reduce to `never`.
        let false_condition =
            self.new_synthetic_flow_node(FlowFlags::FALSE_CONDITION, expr, antecedent);
        // SUBMILLI INTERVENTION (O-190): as above; Go:
        // checker/checker.go:checkIfExpressionRefinesParameter
        let false_flow_type = self.flow_type_of_predicate(
            param.name(self.ast),
            (init_type, true_type),
            fn_,
            false_condition,
        );
        let false_subtype = self.get_reduced_type(false_flow_type);
        if self.ty(false_subtype).flags.intersects(TypeFlags::NEVER) {
            return true_type;
        }
        TypeId::NIL
    }
}
