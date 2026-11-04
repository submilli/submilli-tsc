//! Promised and awaited types.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:29543 GetPromisedTypeOfPromise
    pub fn get_promised_type_of_promise(&mut self, t: TypeId) -> TypeId {
        self.get_promised_type_of_promise_ex(t, Node::NIL, None)
    }

    // Gets the "promised type" of a promise.
    // @param type The type of the promise.
    // @remarks The "promised type" of a type is the type of the "value" parameter of the "onfulfilled" callback.
    // Go: checker/checker.go:29550 getPromisedTypeOfPromiseEx
    // PORT: Go `thisTypeForErrorOut **Type` (nil-able out pointer) becomes
    // `Option<&mut TypeId>`.
    pub fn get_promised_type_of_promise_ex(
        &mut self,
        t: TypeId,
        error_node: Node,
        this_type_for_error_out: Option<&mut TypeId>,
    ) -> TypeId {
        //  { // type
        //      then( // thenFunction
        //          onfulfilled: ( // onfulfilledParameterType
        //              value: T // valueParameterType
        //          ) => any
        //      ): any;
        //  }
        if self.is_type_any(t) {
            return TypeId::NIL;
        }
        let key = CachedTypeKey {
            kind: CachedTypeKind::PROMISED_TYPE_OF_PROMISE,
            type_id: t,
        };
        if let Some(&cached) = self.cached_types.get(&key) {
            if cached.is_some() {
                return cached;
            }
        }
        let global_promise_type = self.get_global_promise_type();
        if self.is_reference_to_type(t, global_promise_type) {
            let result = self.type_arguments_of(t)[0];
            self.cached_types.insert(key, result);
            return result;
        }
        // primitives with a `{ then() }` won't be unwrapped/adopted.
        let base = self.get_base_constraint_or_type(t);
        if self.all_types_assignable_to_kind(base, TypeFlags::PRIMITIVE | TypeFlags::NEVER) {
            return TypeId::NIL;
        }
        let then_function = self.get_type_of_property_of_type(t, &Name::THEN);
        // TODO: GH#18217
        if self.is_type_any(then_function) {
            return TypeId::NIL;
        }
        let mut then_signatures = SharedList::default();
        if then_function.is_some() {
            then_signatures = self.get_signatures_of_type(then_function, SignatureKind::CALL);
        }
        if then_signatures.is_empty() {
            if error_node.is_some() {
                self.error(error_node, diag::A_promise_must_have_a_then_method, args![]);
            }
            return TypeId::NIL;
        }
        let mut this_type_for_error = TypeId::NIL;
        let mut candidates: Vec<SignatureId> = Vec::new();
        for then_signature in then_signatures {
            let this_type = self.get_this_type_of_signature(then_signature);
            if this_type.is_some() && this_type != self.void_type && {
                let relation = self.subtype_relation.clone();
                !self.is_type_related_to(t, this_type, &relation)
            } {
                this_type_for_error = this_type;
            } else {
                candidates.push(then_signature);
            }
        }
        if candidates.is_empty() {
            debug_assert!(this_type_for_error.is_some());
            if let Some(out) = this_type_for_error_out {
                *out = this_type_for_error;
            }
            if error_node.is_some() {
                let type_string = self.type_to_string(t);
                let this_type_string = self.type_to_string(this_type_for_error);
                self.error(
                    error_node,
                    diag::The_this_context_of_type_0_is_not_assignable_to_method_s_this_of_type_1,
                    args![type_string, this_type_string],
                );
            }
            return TypeId::NIL;
        }
        let mut first_parameter_types: Vec<TypeId> = Vec::with_capacity(candidates.len());
        for &candidate in &candidates {
            first_parameter_types.push(self.get_type_of_first_parameter_of_signature(candidate));
        }
        let union = self.get_union_type(&first_parameter_types);
        let onfulfilled_parameter_type =
            self.get_type_with_facts(union, TypeFacts::NE_UNDEFINED_OR_NULL);
        if self.is_type_any(onfulfilled_parameter_type) {
            return TypeId::NIL;
        }
        let onfulfilled_parameter_signatures =
            self.get_signatures_of_type(onfulfilled_parameter_type, SignatureKind::CALL);
        if onfulfilled_parameter_signatures.is_empty() {
            if error_node.is_some() {
                self.error(
                    error_node,
                    diag::The_first_parameter_of_the_then_method_of_a_promise_must_be_a_callback,
                    args![],
                );
            }
            return TypeId::NIL;
        }
        let mut value_types: Vec<TypeId> =
            Vec::with_capacity(onfulfilled_parameter_signatures.len());
        for &signature in &onfulfilled_parameter_signatures {
            value_types.push(self.get_type_of_first_parameter_of_signature(signature));
        }
        let result =
            self.get_union_type_ex(&value_types, UnionReduction::SUBTYPE, None, TypeId::NIL);
        self.cached_types.insert(key, result);
        result
    }

    // Go: checker/checker.go:31876 checkAwaitedType
    // Gets the "awaited type" of a type.
    // @param type The type to await.
    // @param withAlias When `true`, wraps the "awaited type" in `Awaited<T>` if needed.
    // @remarks The "awaited type" of an expression is its "promised type" if the expression is a
    // Promise-like type; otherwise, it is the type of the expression. This is used to reflect
    // The runtime behavior of the `await` keyword.
    pub fn check_awaited_type(
        &mut self,
        t: TypeId,
        with_alias: bool,
        error_node: Node,
        diagnostic_message: &'static Message,
    ) -> TypeId {
        let awaited_type = if with_alias {
            self.get_awaited_type_ex(t, error_node, Some(diagnostic_message), Vec::new())
        } else {
            self.get_awaited_type_no_alias_ex(t, error_node, Some(diagnostic_message), Vec::new())
        };
        if awaited_type.is_some() {
            return awaited_type;
        }
        self.error_type
    }

    // Go: checker/checker.go:31897 getAwaitedType
    // Gets the "awaited type" of a type.
    //
    // The "awaited type" of an expression is its "promised type" if the expression is a
    // Promise-like type; otherwise, it is the type of the expression. If the "promised
    // type" is itself a Promise-like, the "promised type" is recursively unwrapped until a
    // non-promise type is found.
    //
    // This is used to reflect the runtime behavior of the `await` keyword.
    pub fn get_awaited_type(&mut self, t: TypeId) -> TypeId {
        self.get_awaited_type_ex(t, Node::NIL, None, Vec::new())
    }

    // Go: checker/checker.go:31901 getAwaitedTypeEx
    pub fn get_awaited_type_ex(
        &mut self,
        t: TypeId,
        error_node: Node,
        diagnostic_message: Option<&'static Message>,
        args: Vec<String>,
    ) -> TypeId {
        let awaited_type =
            self.get_awaited_type_no_alias_ex(t, error_node, diagnostic_message, args);
        if awaited_type.is_some() {
            return self.create_awaited_type_if_needed(awaited_type);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:31910 getAwaitedTypeNoAlias
    // Gets the "awaited type" of a type without introducing an `Awaited<T>` wrapper.
    pub fn get_awaited_type_no_alias(&mut self, t: TypeId) -> TypeId {
        self.get_awaited_type_no_alias_ex(t, Node::NIL, None, Vec::new())
    }

    // Go: checker/checker.go:31914 getAwaitedTypeNoAliasEx
    pub fn get_awaited_type_no_alias_ex(
        &mut self,
        t: TypeId,
        error_node: Node,
        diagnostic_message: Option<&'static Message>,
        args: Vec<String>,
    ) -> TypeId {
        if self.is_type_any(t) {
            return t;
        }
        // If this is already an `Awaited<T>`, just return it. This avoids `Awaited<Awaited<T>>` in higher-order
        if self.is_awaited_type_instantiation(t) {
            return t;
        }
        // If we've already cached an awaited type, return a possible `Awaited<T>` for it.
        let key = CachedTypeKey {
            kind: CachedTypeKind::AWAITED_TYPE,
            type_id: t,
        };
        if let Some(&awaited_type) = self.cached_types.get(&key) {
            if awaited_type.is_some() {
                return awaited_type;
            }
        }
        // For a union, get a union of the awaited types of each constituent.
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            if self.awaited_type_stack.contains(&t) {
                if error_node.is_some() {
                    self.error(
                        error_node,
                        diag::Type_is_referenced_directly_or_indirectly_in_the_fulfillment_callback_of_its_own_then_method,
                        args![],
                    );
                }
                return TypeId::NIL;
            }
            self.awaited_type_stack.push(t);
            let mapped = self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.get_awaited_type_no_alias_ex(t, error_node, diagnostic_message, args.clone())
            });
            self.awaited_type_stack.pop();
            self.cached_types.insert(key, mapped);
            return mapped;
        }
        // If `type` is generic and should be wrapped in `Awaited<T>`, return it.
        if self.is_awaited_type_needed(t) {
            self.cached_types.insert(key, t);
            return t;
        }
        let mut this_type_for_error = TypeId::NIL;
        let promised_type = self.get_promised_type_of_promise_ex(
            t,
            Node::NIL, /*errorNode*/
            Some(&mut this_type_for_error),
        );
        if promised_type.is_some() {
            if t == promised_type || self.awaited_type_stack.contains(&promised_type) {
                // Verify that we don't have a bad actor in the form of a promise whose
                // promised type is the same as the promise type, or a mutually recursive
                // promise. If so, we return undefined as we cannot guess the shape. If this
                // were the actual case in the JavaScript, this Promise would never resolve.
                //
                // An example of a bad actor with a singly-recursive promise type might
                // be:
                //
                //  interface BadPromise {
                //      then(
                //          onfulfilled: (value: BadPromise) => any,
                //          onrejected: (error: any) => any): BadPromise;
                //  }
                //
                // The above interface will pass the PromiseLike check, and return a
                // promised type of `BadPromise`. Since this is a self reference, we
                // don't want to keep recursing ad infinitum.
                //
                // An example of a bad actor in the form of a mutually-recursive
                // promise type might be:
                //
                //  interface BadPromiseA {
                //      then(
                //          onfulfilled: (value: BadPromiseB) => any,
                //          onrejected: (error: any) => any): BadPromiseB;
                //  }
                //
                //  interface BadPromiseB {
                //      then(
                //          onfulfilled: (value: BadPromiseA) => any,
                //          onrejected: (error: any) => any): BadPromiseA;
                //  }
                //
                if error_node.is_some() {
                    self.error(
                        error_node,
                        diag::Type_is_referenced_directly_or_indirectly_in_the_fulfillment_callback_of_its_own_then_method,
                        args![],
                    );
                }
                return TypeId::NIL;
            }
            // Keep track of the type we're about to unwrap to avoid bad recursive promise types.
            // See the comments above for more information.
            self.awaited_type_stack.push(t);
            let awaited_type = self.get_awaited_type_no_alias_ex(
                promised_type,
                error_node,
                diagnostic_message,
                args,
            );
            self.awaited_type_stack.pop();
            if awaited_type.is_nil() {
                return TypeId::NIL;
            }
            self.cached_types.insert(key, awaited_type);
            return awaited_type;
        }
        // The type was not a promise, so it could not be unwrapped any further.
        // As long as the type does not have a callable "then" property, it is
        // safe to return the type; otherwise, an error is reported and we return
        // undefined.
        //
        // An example of a non-promise "thenable" might be:
        //
        //  await { then(): void {} }
        //
        // The "thenable" does not match the minimal definition for a promise. When
        // a Promise/A+-compatible or ES6 promise tries to adopt this value, the promise
        // will never settle. We treat this as an error to help flag an early indicator
        // of a runtime problem. If the user wants to return this value from an async
        // function, they would need to wrap it in some other value. If they want it to
        // be treated as a promise, they can cast to <any>.
        if self.is_thenable_type(t) {
            if error_node.is_some() {
                let mut diagnostic: Option<Diagnostic> = None;
                if this_type_for_error.is_some() {
                    let type_string = self.type_to_string_exported(t);
                    let this_string = self.type_to_string_exported(this_type_for_error);
                    diagnostic = Some(new_diagnostic_for_node(self.ast,
                        error_node,
                        diag::The_this_context_of_type_0_is_not_assignable_to_method_s_this_of_type_1,
                        args![type_string, this_string],
                    ));
                }
                // PORT: Go passes a possibly nil message; callers that pass an error node always pass one.
                let message =
                    diagnostic_message.expect("diagnostic message required with error node");
                self.add_diagnostic(new_diagnostic_chain_for_node(
                    self.ast, diagnostic, error_node, message, args,
                ));
            }
            return TypeId::NIL;
        }
        self.cached_types.insert(key, t);
        t
    }

    // Go: checker/checker.go:32028 isAwaitedTypeInstantiation
    pub fn is_awaited_type_instantiation(&mut self, t: TypeId) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::CONDITIONAL) {
            let resolver = self.get_global_awaited_symbol_or_nil.clone();
            let awaited_symbol = resolver(self);
            if awaited_symbol.is_nil() {
                return false;
            }
            return match &self.ty(t).alias {
                Some(alias) => alias.symbol == awaited_symbol && alias.type_arguments.len() == 1,
                None => false,
            };
        }
        false
    }

    // Go: checker/checker.go:32036 isAwaitedTypeNeeded
    pub fn is_awaited_type_needed(&mut self, t: TypeId) -> bool {
        // If this is already an `Awaited<T>`, we shouldn't wrap it. This helps to avoid `Awaited<Awaited<T>>` in higher-order.
        if self.is_type_any(t) || self.is_awaited_type_instantiation(t) {
            return false;
        }
        // We only need `Awaited<T>` if `T` contains possibly non-primitive types.
        if self.is_generic_object_type(t) {
            let base_constraint = self.get_base_constraint_of_type(t);
            // We only need `Awaited<T>` if `T` is a type variable that has no base constraint, or the base constraint of `T` is `any`, `unknown`, `{}`, `object`,
            // or is promise-like.
            if base_constraint.is_some() {
                return self
                    .ty(base_constraint)
                    .flags
                    .intersects(TypeFlags::ANY_OR_UNKNOWN)
                    || self.is_empty_object_type(base_constraint)
                    || self.some_type(base_constraint, &mut |c: &mut Checker, t: TypeId| {
                        c.is_thenable_type(t)
                    });
            }
            return self.maybe_type_of_kind(t, TypeFlags::TYPE_VARIABLE);
        }
        false
    }

    // Go: checker/checker.go:32054 createAwaitedTypeIfNeeded
    pub fn create_awaited_type_if_needed(&mut self, t: TypeId) -> TypeId {
        // We wrap type `T` in `Awaited<T>` based on the following conditions:
        // - `T` is not already an `Awaited<U>`, and
        // - `T` is generic, and
        // - One of the following applies:
        //   - `T` has no base constraint, or
        //   - The base constraint of `T` is `any`, `unknown`, `object`, or `{}`, or
        //   - The base constraint of `T` is an object type with a callable `then` method.
        if self.is_awaited_type_needed(t) {
            let awaited_type = self.try_create_awaited_type(t);
            if awaited_type.is_some() {
                return awaited_type;
            }
        }
        t
    }

    // Go: checker/checker.go:32071 tryCreateAwaitedType
    pub fn try_create_awaited_type(&mut self, t: TypeId) -> TypeId {
        // Nothing to do if `Awaited<T>` doesn't exist
        let resolver = self.get_global_awaited_symbol.clone();
        let awaited_symbol = resolver(self);
        if awaited_symbol.is_some() {
            // Unwrap unions that may contain `Awaited<T>`, otherwise its possible to manufacture an `Awaited<Awaited<T> | U>` where
            // an `Awaited<T | U>` would suffice.
            let unwrapped = self.unwrap_awaited_type(t);
            return self.get_type_alias_instantiation(awaited_symbol, &[unwrapped], None);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:32083 unwrapAwaitedType
    // For a generic `Awaited<T>`, gets `T`.
    pub fn unwrap_awaited_type(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            return self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.unwrap_awaited_type(t)
            });
        } else if self.is_awaited_type_instantiation(t) {
            return self
                .ty(t)
                .alias
                .as_ref()
                .expect("awaited alias")
                .type_arguments[0];
        }
        t
    }

    // Go: checker/checker.go:32093 isThenableType
    pub fn is_thenable_type(&mut self, t: TypeId) -> bool {
        let constraint = self.get_base_constraint_or_type(t);
        if self.all_types_assignable_to_kind(constraint, TypeFlags::PRIMITIVE | TypeFlags::NEVER) {
            // primitive types cannot be considered "thenable" since they are not objects.
            return false;
        }
        let then_function = self.get_type_of_property_of_type(t, &Name::THEN);
        if then_function.is_nil() {
            return false;
        }
        let then_type = self.get_type_with_facts(then_function, TypeFacts::NE_UNDEFINED_OR_NULL);
        self.get_signatures_of_type(then_type, SignatureKind::CALL)
            .len()
            != 0
    }

    // Go: checker/checker.go:32102 getAwaitedTypeOfPromise
    pub fn get_awaited_type_of_promise(&mut self, t: TypeId) -> TypeId {
        self.get_awaited_type_of_promise_ex(t, Node::NIL, None, Vec::new())
    }

    // Go: checker/checker.go:32106 getAwaitedTypeOfPromiseEx
    pub fn get_awaited_type_of_promise_ex(
        &mut self,
        t: TypeId,
        error_node: Node,
        diagnostic_message: Option<&'static Message>,
        args: Vec<String>,
    ) -> TypeId {
        let promised_type = self.get_promised_type_of_promise_ex(t, error_node, None);
        if promised_type.is_some() {
            return self.get_awaited_type_ex(promised_type, error_node, diagnostic_message, args);
        }
        TypeId::NIL
    }
}
