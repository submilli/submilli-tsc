//! Iteration types of iterables and generators.
//!
//! PORT: choices that hold across the checker:
//! - Go stored `func` fields on `Checker` (`getGlobalIterableType`,
//!   `getGlobalDisposableType`, `resolveName`, ...) are
//!   `Rc<dyn Fn(&mut Checker, ...) -> ...>` fields and are called as
//!   `(self.field.clone())(self, ...)`.
//! - `c.syncIterationTypesResolver` / `c.asyncIterationTypesResolver` are
//!   `Rc<IterationTypesResolver>`. Functions that take a Go
//!   `*IterationTypesResolver` take `&IterationTypesResolver`.
//! - Nilable `*diagnostics.Message` parameters are `Option<&'static Message>`.
//! - Go `diagnosticOutput *[]*ast.Diagnostic` / `candidatesOutArray
//!   *[]*Signature` are `Option<&mut Vec<Diagnostic>>` /
//!   `Option<&mut Vec<SignatureId>>`.
//! - Go `c.addDeferredDiagnostic(func())` takes `Rc<dyn Fn(&mut Checker)>`.

use crate::diagnostics::Message;
use crate::prelude::*;

// Go: checker/checker.go:511 IterationTypes
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct IterationTypes {
    pub yield_type: TypeId,
    pub return_type: TypeId,
    pub next_type: TypeId,
}

// Go: checker/checker.go:525 IterationTypesResolver
// PORT: Go func fields are `Rc<dyn Fn(&mut Checker, ...)>`. Go
// `*diagnostics.Message` fields are always set by
// `initializeIterationResolvers`, so they are plain `&'static Message`.
#[derive(Clone)]
pub struct IterationTypesResolver {
    pub iterator_symbol_name: String,
    pub get_global_iterator_type: GlobalTypeFn,
    pub get_global_iterable_type: GlobalTypeFn,
    pub get_global_iterable_type_checked: GlobalTypeFn,
    pub get_global_iterable_iterator_type: GlobalTypeFn,
    pub get_global_iterable_iterator_type_checked: GlobalTypeFn,
    pub get_global_iterator_object_type: GlobalTypeFn,
    pub get_global_generator_type: GlobalTypeFn,
    pub get_global_builtin_iterator_types: GlobalTypesFn,
    pub resolve_iteration_type: Rc<dyn Fn(&mut Checker, TypeId, Node) -> TypeId>,
    pub must_have_a_next_method_diagnostic: &'static Message,
    pub must_be_a_method_diagnostic: &'static Message,
    pub must_have_a_value_diagnostic: &'static Message,
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:6292 checkIteratedTypeOrElementType
    pub fn check_iterated_type_or_element_type(
        &mut self,
        use_: IterationUse,
        input_type: TypeId,
        sent_type: TypeId,
        error_node: Node,
    ) -> TypeId {
        if self.is_type_any(input_type) {
            return input_type;
        }
        let t = self.get_iterated_type_or_element_type(
            use_, input_type, sent_type, error_node, true, /*checkAssignability*/
        );
        if t.is_some() {
            return t;
        }
        self.any_type
    }

    // Go: checker/checker.go:6303 getIteratedTypeOrElementType
    pub fn get_iterated_type_or_element_type(
        &mut self,
        use_: IterationUse,
        input_type: TypeId,
        sent_type: TypeId,
        error_node: Node,
        check_assignability: bool,
    ) -> TypeId {
        let allow_async_iterables = use_.intersects(IterationUse::ALLOWS_ASYNC_ITERABLES_FLAG);
        if input_type == self.never_type {
            if error_node.is_some() {
                self.report_type_not_iterable_error(error_node, input_type, allow_async_iterables);
            }
            return TypeId::NIL;
        }
        let iterable_exists =
            (self.get_global_iterable_type.clone())(self) != self.empty_generic_type;
        let possible_out_of_bounds = self.compiler_options.no_unchecked_indexed_access
            == Tristate::True
            && use_.intersects(IterationUse::POSSIBLY_OUT_OF_BOUNDS);
        if iterable_exists || allow_async_iterables {
            let iteration_types = self.get_iteration_types_of_iterable(
                input_type,
                use_,
                if iterable_exists {
                    error_node
                } else {
                    Node::NIL
                },
            );
            if check_assignability {
                if iteration_types.next_type.is_some() {
                    let mut diagnostic: Option<&'static Message> = None;
                    if use_.intersects(IterationUse::FOR_OF_FLAG) {
                        diagnostic = Some(diag::Cannot_iterate_value_because_the_next_method_of_its_iterator_expects_type_1_but_for_of_will_always_send_0);
                    } else if use_.intersects(IterationUse::SPREAD_FLAG) {
                        diagnostic = Some(diag::Cannot_iterate_value_because_the_next_method_of_its_iterator_expects_type_1_but_array_spread_will_always_send_0);
                    } else if use_.intersects(IterationUse::DESTRUCTURING_FLAG) {
                        diagnostic = Some(diag::Cannot_iterate_value_because_the_next_method_of_its_iterator_expects_type_1_but_array_destructuring_will_always_send_0);
                    } else if use_.intersects(IterationUse::YIELD_STAR_FLAG) {
                        diagnostic = Some(diag::Cannot_delegate_iteration_to_value_because_the_next_method_of_its_iterator_expects_type_1_but_the_containing_generator_will_always_send_0);
                    }
                    if diagnostic.is_some() {
                        self.check_type_assignable_to(
                            sent_type,
                            iteration_types.next_type,
                            error_node,
                            diagnostic,
                        );
                    }
                }
            }
            if iteration_types.yield_type.is_some() || iterable_exists {
                if iteration_types.yield_type.is_nil() {
                    return TypeId::NIL;
                }
                if possible_out_of_bounds {
                    return self.include_undefined_in_index_signature(iteration_types.yield_type);
                }
                return iteration_types.yield_type;
            }
        }
        let mut array_type = input_type;
        let mut has_string_constituent = false;
        // If strings are permitted, remove any string-like constituents from the array type.
        // This allows us to find other non-string element types from an array unioned with
        // a string.
        if use_.intersects(IterationUse::ALLOWS_STRING_INPUT_FLAG) {
            if self.ty(array_type).flags.intersects(TypeFlags::UNION) {
                // After we remove all types that are StringLike, we will know if there was a string constituent
                // based on whether the result of filter is a new array.
                let array_types = self.ty(input_type).types_list();
                let filtered_types: Vec<TypeId> = array_types
                    .iter()
                    .copied()
                    .filter(|&t| !self.ty(t).flags.intersects(TypeFlags::STRING_LIKE))
                    .collect();
                // PORT: Go `core.Same(filteredTypes, arrayTypes)` is true exactly when
                // `core.Filter` kept every element (it then returns the input slice).
                if filtered_types.len() != array_types.len() {
                    array_type = self.get_union_type_ex(
                        &filtered_types,
                        UnionReduction::SUBTYPE,
                        None,
                        TypeId::NIL,
                    );
                }
            } else if self.ty(array_type).flags.intersects(TypeFlags::STRING_LIKE) {
                array_type = self.never_type;
            }
            has_string_constituent = array_type != input_type;
            if has_string_constituent {
                // Now that we've removed all the StringLike types, if no constituents remain, then the entire
                // arrayOrStringType was a string.
                if self.ty(array_type).flags.intersects(TypeFlags::NEVER) {
                    if possible_out_of_bounds {
                        let string_type = self.string_type;
                        return self.include_undefined_in_index_signature(string_type);
                    }
                    return self.string_type;
                }
            }
        }
        if !self.is_array_like_type(array_type) {
            if error_node.is_some() {
                // Which error we report depends on whether we allow strings or if there was a
                // string constituent. For example, if the input type is number | string, we
                // want to say that number is not an array type. But if the input was just
                // number and string input is allowed, we want to say that number is not an
                // array type or a string type.
                let allows_strings = use_.intersects(IterationUse::ALLOWS_STRING_INPUT_FLAG)
                    && !has_string_constituent;
                let (default_diagnostic, maybe_missing_await) =
                    self.get_iteration_diagnostic_details(use_, input_type, allows_strings);
                let maybe_missing_await =
                    maybe_missing_await && self.get_awaited_type_of_promise(array_type).is_some();
                let array_type_string = self.type_to_string(array_type);
                self.error_and_maybe_suggest_await(
                    error_node,
                    maybe_missing_await,
                    default_diagnostic,
                    args![array_type_string],
                );
            }
            if has_string_constituent {
                if possible_out_of_bounds {
                    let string_type = self.string_type;
                    return self.include_undefined_in_index_signature(string_type);
                }
                return self.string_type;
            }
            return TypeId::NIL;
        }
        let number_type = self.number_type;
        let array_element_type = self.get_index_type_of_type(array_type, number_type);
        if has_string_constituent && array_element_type.is_some() {
            // This is just an optimization for the case where arrayOrStringType is string | string[]
            if self
                .ty(array_element_type)
                .flags
                .intersects(TypeFlags::STRING_LIKE)
                && self.compiler_options.no_unchecked_indexed_access != Tristate::True
            {
                return self.string_type;
            }
            let string_type = self.string_type;
            if possible_out_of_bounds {
                let undefined_type = self.undefined_type;
                return self.get_union_type_ex(
                    &[array_element_type, string_type, undefined_type],
                    UnionReduction::SUBTYPE,
                    None,
                    TypeId::NIL,
                );
            }
            return self.get_union_type_ex(
                &[array_element_type, string_type],
                UnionReduction::SUBTYPE,
                None,
                TypeId::NIL,
            );
        }
        if use_.intersects(IterationUse::POSSIBLY_OUT_OF_BOUNDS) {
            return self.include_undefined_in_index_signature(array_element_type);
        }
        array_element_type
    }

    // Gets the requested "iteration type" from a type that is either `Iterable`-like, `Iterator`-like,
    // `IterableIterator`-like, or `Generator`-like (for a non-async generator); or `AsyncIterable`-like,
    // `AsyncIterator`-like, `AsyncIterableIterator`-like, or `AsyncGenerator`-like (for an async generator).
    // Go: checker/checker.go:6413 getIterationTypeOfGeneratorFunctionReturnType
    pub fn get_iteration_type_of_generator_function_return_type(
        &mut self,
        type_kind: IterationTypeKind,
        return_type: TypeId,
        is_async_generator: bool,
    ) -> TypeId {
        if self.is_type_any(return_type) {
            return TypeId::NIL;
        }
        let iteration_types = self
            .get_iteration_types_of_generator_function_return_type(return_type, is_async_generator);
        iteration_types.get_type(type_kind)
    }

    // Go: checker/checker.go:6421 getIterationTypesOfGeneratorFunctionReturnType
    pub fn get_iteration_types_of_generator_function_return_type(
        &mut self,
        t: TypeId,
        is_async_generator: bool,
    ) -> IterationTypes {
        if self.is_type_any(t) {
            return IterationTypes {
                yield_type: self.any_type,
                return_type: self.any_type,
                next_type: self.any_type,
            };
        }
        let use_ = if is_async_generator {
            IterationUse::ASYNC_GENERATOR_RETURN_TYPE
        } else {
            IterationUse::GENERATOR_RETURN_TYPE
        };
        let resolver = if is_async_generator {
            self.async_iteration_types_resolver.clone()
        } else {
            self.sync_iteration_types_resolver.clone()
        };
        let result = self.get_iteration_types_of_iterable(t, use_, Node::NIL /*errorNode*/);
        if result.has_types() {
            return result;
        }
        self.get_iteration_types_of_iterator(
            t,
            &resolver,
            Node::NIL, /*errorNode*/
            None,      /*diagnosticOutput*/
        )
    }

    // Gets the requested "iteration type" from an `Iterable`-like or `AsyncIterable`-like type.
    // Go: checker/checker.go:6435 getIterationTypeOfIterable
    pub fn get_iteration_type_of_iterable(
        &mut self,
        use_: IterationUse,
        type_kind: IterationTypeKind,
        input_type: TypeId,
        error_node: Node,
    ) -> TypeId {
        if self.is_type_any(input_type) {
            return TypeId::NIL;
        }
        let iteration_types = self.get_iteration_types_of_iterable(input_type, use_, error_node);
        iteration_types.get_type(type_kind)
    }

    // Gets the *yield*, *return*, and *next* types from an `Iterable`-like or `AsyncIterable`-like type.
    //
    // At every level that involves analyzing return types of signatures, we union the return types of all the signatures.
    //
    // Another thing to note is that at any step of this process, we could run into a dead end,
    // meaning either the property is missing, or we run into the anyType. If either of these things
    // happens, we return a default `IterationTypes{}` to signal that we could not find the iteration type.
    // If a property is missing, and the previous step did not result in `any`, then we also give an error
    // if the caller requested it. Then the caller can decide what to do in the case where there is no
    // iterated type.
    //
    // For a **for-of** statement, `yield*` (in a normal generator), spread, array
    // destructuring, or normal generator we will only ever look for a `[Symbol.iterator]()`
    // method.
    //
    // For an async generator we will only ever look at the `[Symbol.asyncIterator]()` method.
    //
    // For a **for-await-of** statement or a `yield*` in an async generator we will look for
    // the `[Symbol.asyncIterator]()` method first, and then the `[Symbol.iterator]()` method.
    // Go: checker/checker.go:6462 getIterationTypesOfIterable
    pub fn get_iteration_types_of_iterable(
        &mut self,
        t: TypeId,
        use_: IterationUse,
        error_node: Node,
    ) -> IterationTypes {
        let t = self.get_reduced_type(t);
        if self.is_type_any(t) {
            return IterationTypes {
                yield_type: self.any_type,
                return_type: self.any_type,
                next_type: self.any_type,
            };
        }
        let key = IterationTypesKey {
            type_id: self.ty(t).id,
            // SUBMILLI INTERVENTION (O-95): `submilli` mode keys a spread
            // apart from the other uses, which the named protocol does not
            // iterate (`hook_iteration_cache_flags`); Go:
            // checker/checker.go:getIterationTypesOfIterable
            use_: use_ & self.hook_iteration_cache_flags(),
        };
        // If we are reporting errors and encounter a cached `noIterationTypes`, we should ignore the cached value and continue as if nothing was cached.
        // In addition, we should not cache any new results for this call.
        let mut no_cache = false;
        if let Some(cached) = self.iteration_types_cache.get(&key).cloned() {
            if error_node.is_nil() || cached.has_types() {
                return cached;
            }
            no_cache = true;
        }
        let result = self.get_iteration_types_of_iterable_worker(t, use_, error_node, no_cache);
        if !no_cache {
            self.iteration_types_cache.insert(key, result.clone());
        }
        result
    }

    // Go: checker/checker.go:6484 getIterationTypesOfIterableWorker
    pub fn get_iteration_types_of_iterable_worker(
        &mut self,
        t: TypeId,
        use_: IterationUse,
        error_node: Node,
        no_cache: bool,
    ) -> IterationTypes {
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            let types = self.ty(t).types_list();
            // SUBMILLI INTERVENTION (O-95): a `for…of` of a union of an
            // `Iterator<T>` and another iterable is iterated by no one
            // protocol, which `submilli` mode's named protocol rejects as
            // upstream's does (`hook_mixed_iteration_protocols`, row
            // `named-iterator-protocol`); Go:
            // checker/checker.go:getIterationTypesOfIterableWorker
            let mixed = self.hook_mixed_iteration_protocols(&types, use_);
            let mut all_iteration_types: Vec<IterationTypes> = Vec::with_capacity(types.len());
            for constituent in types {
                let iteration_types = self.get_iteration_types_of_iterable_worker(
                    constituent,
                    use_,
                    Node::NIL,
                    no_cache,
                );
                if mixed || !iteration_types.has_types() {
                    if error_node.is_some() {
                        self.add_deferred_diagnostic(Rc::new(move |c: &mut Checker| {
                            c.report_type_not_iterable_error(
                                error_node,
                                t,
                                use_.intersects(IterationUse::ALLOWS_ASYNC_ITERABLES_FLAG),
                            );
                        }));
                    }
                    return IterationTypes::default();
                }
                all_iteration_types.push(iteration_types);
            }
            return self.combine_iteration_types(&all_iteration_types);
        }
        let mut diags: Vec<Diagnostic> = Vec::new();
        if use_.intersects(IterationUse::ALLOWS_ASYNC_ITERABLES_FLAG) {
            let resolver = self.async_iteration_types_resolver.clone();
            let iteration_types = self.get_iteration_types_of_iterable_fast(t, &resolver);
            if iteration_types.has_types() {
                if use_.intersects(IterationUse::FOR_OF_FLAG) {
                    return self.get_async_from_sync_iteration_types(iteration_types, error_node);
                }
                return iteration_types;
            }
            let iteration_types = self.get_iteration_types_of_iterable_slow(
                t,
                &resolver,
                error_node,
                Some(&mut diags),
            );
            if iteration_types.has_types() {
                if !diags.is_empty() {
                    for d in diags {
                        self.add_diagnostic(d);
                    }
                }
                return iteration_types;
            }
        }
        if use_.intersects(IterationUse::ALLOWS_SYNC_ITERABLES_FLAG) {
            let resolver = self.sync_iteration_types_resolver.clone();
            let iteration_types = self.get_iteration_types_of_iterable_fast(t, &resolver);
            if iteration_types.has_types() {
                if use_.intersects(IterationUse::ALLOWS_ASYNC_ITERABLES_FLAG) {
                    return self.get_async_from_sync_iteration_types(iteration_types, error_node);
                }
                return iteration_types;
            }
            let iteration_types = self.get_iteration_types_of_iterable_slow(
                t,
                &resolver,
                error_node,
                Some(&mut diags),
            );
            if iteration_types.has_types() {
                if !diags.is_empty() {
                    for d in diags {
                        self.add_diagnostic(d);
                    }
                }
                if use_.intersects(IterationUse::ALLOWS_ASYNC_ITERABLES_FLAG) {
                    return self.get_async_from_sync_iteration_types(iteration_types, error_node);
                }
                return iteration_types;
            }
            // SUBMILLI INTERVENTION (O-95): a `for…of` or a spread of a
            // value the pin finds no iterator of iterates by the prelude's
            // named protocol in `submilli` mode
            // (`hook_named_iterator_protocol`, row
            // `named-iterator-protocol`), with the pin's handling of a
            // result above; Go: checker/checker.go:getIterationTypesOfIterableWorker
            let iteration_types = self.hook_named_iterator_protocol(t, use_, &resolver, error_node);
            if iteration_types.has_types() {
                if use_.intersects(IterationUse::ALLOWS_ASYNC_ITERABLES_FLAG) {
                    return self.get_async_from_sync_iteration_types(iteration_types, error_node);
                }
                return iteration_types;
            }
        }
        if error_node.is_some() {
            // We defer the diagnostic because TypeToString may attempt to resolve symbols that are already being
            // resolved, possibly causing circularities.
            self.add_deferred_diagnostic(Rc::new(move |c: &mut Checker| {
                let diagnostic = c.report_type_not_iterable_error(
                    error_node,
                    t,
                    use_.intersects(IterationUse::ALLOWS_ASYNC_ITERABLES_FLAG),
                );
                c.add_related_info_to_reported_diagnostic(&diagnostic, diags.clone());
            }));
        }
        IterationTypes::default()
    }

    // PORT: Go appends related info to the `*ast.Diagnostic` that
    // `reportTypeNotIterableError` returned: the stored one (#4825: it can be an
    // equal one added before). `reported` is a clone of it, so `lookup` finds
    // the stored diagnostic (or an identical one). If the diagnostic was
    // discarded (`addDiagnostic` drops it at the maximum serialization level,
    // which is the same here as when it was added), Go changes a diagnostic that
    // is not stored, so nothing is done.
    fn add_related_info_to_reported_diagnostic(
        &mut self,
        reported: &Diagnostic,
        related: Vec<Diagnostic>,
    ) {
        if self.serialization_level >= MAX_SERIALIZATION_LEVEL {
            return;
        }
        if let Some(stored) = self.diagnostics.lookup(self.ast, reported) {
            for d in related {
                stored.add_related_info(Some(d));
            }
        }
    }

    // Go: checker/checker.go:6554 getIterationTypesOfIterableFast
    pub fn get_iteration_types_of_iterable_fast(
        &mut self,
        t: TypeId,
        r: &IterationTypesResolver,
    ) -> IterationTypes {
        // As an optimization, if the type is an instantiation of the following global type, then
        // just grab its related type arguments:
        // - `Iterable<T, TReturn, TNext>` or `AsyncIterable<T, TReturn, TNext>`
        // - `IteratorObject<T, TReturn, TNext>` or `AsyncIteratorObject<T, TReturn, TNext>`
        // - `IterableIterator<T, TReturn, TNext>` or `AsyncIterableIterator<T, TReturn, TNext>`
        // - `Generator<T, TReturn, TNext>` or `AsyncGenerator<T, TReturn, TNext>`
        let global_iterable_type = (r.get_global_iterable_type)(self);
        let mut matches = self.is_reference_to_type(t, global_iterable_type);
        if !matches {
            let global_iterator_object_type = (r.get_global_iterator_object_type)(self);
            matches = self.is_reference_to_type(t, global_iterator_object_type);
        }
        if !matches {
            let global_iterable_iterator_type = (r.get_global_iterable_iterator_type)(self);
            matches = self.is_reference_to_type(t, global_iterable_iterator_type);
        }
        if !matches {
            let global_generator_type = (r.get_global_generator_type)(self);
            matches = self.is_reference_to_type(t, global_generator_type);
        }
        if matches {
            let type_arguments = self.get_type_arguments(t);
            let (yield_type, return_type, next_type) =
                (type_arguments[0], type_arguments[1], type_arguments[2]);
            return r.get_resolved_iteration_types(self, yield_type, return_type, next_type);
        }
        // As an optimization, if the type is an instantiation of one of the following global types, then
        // just grab the related type argument:
        // - `ArrayIterator<T>`
        // - `MapIterator<T>`
        // - `SetIterator<T>`
        // - `StringIterator<T>`
        // - `ReadableStreamAsyncIterator<T>`
        let builtin_iterator_types = (r.get_global_builtin_iterator_types)(self);
        if self.is_reference_to_some_type(t, &builtin_iterator_types) {
            let yield_type = self.get_type_arguments(t)[0];
            let return_type = self.get_builtin_iterator_return_type();
            let unknown_type = self.unknown_type;
            return r.get_resolved_iteration_types(self, yield_type, return_type, unknown_type);
        }
        IterationTypes::default()
    }
}

impl IterationTypesResolver {
    // Go: checker/checker.go:6581 IterationTypesResolver.getResolvedIterationTypes
    pub fn get_resolved_iteration_types(
        &self,
        c: &mut Checker,
        yield_type: TypeId,
        return_type: TypeId,
        next_type: TypeId,
    ) -> IterationTypes {
        let resolved_yield =
            (self.resolve_iteration_type)(c, yield_type, Node::NIL /*errorNode*/);
        let resolved_return =
            (self.resolve_iteration_type)(c, return_type, Node::NIL /*errorNode*/);
        IterationTypes {
            yield_type: if resolved_yield.is_some() {
                resolved_yield
            } else {
                yield_type
            },
            return_type: if resolved_return.is_some() {
                resolved_return
            } else {
                return_type
            },
            next_type,
        }
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:6589 isReferenceToType
    pub fn is_reference_to_type(&self, t: TypeId, target: TypeId) -> bool {
        t.is_some()
            && self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE)
            && self.ty(t).target() == target
    }

    // Go: checker/checker.go:6593 isReferenceToSomeType
    pub fn is_reference_to_some_type(&self, t: TypeId, targets: &[TypeId]) -> bool {
        t.is_some()
            && self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE)
            && targets.contains(&self.ty(t).target())
    }

    // Go: checker/checker.go:6597 getBuiltinIteratorReturnType
    pub fn get_builtin_iterator_return_type(&self) -> TypeId {
        if self.strict_builtin_iterator_return {
            self.undefined_type
        } else {
            self.any_type
        }
    }
}

impl IterationTypes {
    // Go: checker/checker.go:6601 IterationTypes.hasTypes
    pub fn has_types(&self) -> bool {
        self.yield_type.is_some() || self.return_type.is_some() || self.next_type.is_some()
    }

    // Go: checker/checker.go:6605 IterationTypes.getType
    pub fn get_type(&self, type_kind: IterationTypeKind) -> TypeId {
        match type_kind {
            IterationTypeKind::YIELD => self.yield_type,
            IterationTypeKind::RETURN => self.return_type,
            IterationTypeKind::NEXT => self.next_type,
            _ => panic!("Unhandled case in getType(IterationTypeKind)"),
        }
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:6617 combineIterationTypes
    pub fn combine_iteration_types(
        &mut self,
        iteration_types: &[IterationTypes],
    ) -> IterationTypes {
        IterationTypes {
            yield_type: self.get_iteration_type_union(iteration_types, |t| t.yield_type),
            return_type: self.get_iteration_type_union(iteration_types, |t| t.return_type),
            next_type: self.get_iteration_type_union(iteration_types, |t| t.next_type),
        }
    }

    // Go: checker/checker.go:6625 getIterationTypeUnion
    pub fn get_iteration_type_union(
        &mut self,
        iteration_types: &[IterationTypes],
        f: impl Fn(&IterationTypes) -> TypeId,
    ) -> TypeId {
        let types: Vec<TypeId> = iteration_types
            .iter()
            .map(|t| f(t))
            .filter(|t| t.is_some())
            .collect();
        if types.is_empty() {
            return TypeId::NIL;
        }
        self.get_union_type(&types)
    }

    // Go: checker/checker.go:6633 getAsyncFromSyncIterationTypes
    pub fn get_async_from_sync_iteration_types(
        &mut self,
        iteration_types: IterationTypes,
        error_node: Node,
    ) -> IterationTypes {
        if !iteration_types.has_types()
            || iteration_types.yield_type == self.any_type
                && iteration_types.return_type == self.any_type
                && iteration_types.next_type == self.any_type
        {
            return iteration_types;
        }
        // if we're requesting diagnostics, report errors for a missing `Awaited<T>`.
        if error_node.is_some() {
            (self.get_global_awaited_symbol.clone())(self);
        }
        let awaited_yield =
            self.get_awaited_type_ex(iteration_types.yield_type, error_node, None, args![]);
        let awaited_return =
            self.get_awaited_type_ex(iteration_types.return_type, error_node, None, args![]);
        IterationTypes {
            yield_type: if awaited_yield.is_some() {
                awaited_yield
            } else {
                self.any_type
            },
            return_type: if awaited_return.is_some() {
                awaited_return
            } else {
                self.any_type
            },
            next_type: iteration_types.next_type,
        }
    }

    // Gets the *yield*, *return*, and *next* types of an `Iterable`-like or `AsyncIterable`-like
    // type from its members.
    //
    // If we successfully found the *yield*, *return*, and *next* types, an `IterationTypes` with non-nil
    // members is returned. Otherwise, a default `IterationTypes{}` is returned.
    //
    // NOTE: You probably don't want to call this directly and should be calling
    // `getIterationTypesOfIterable` instead.
    // Go: checker/checker.go:6657 getIterationTypesOfIterableSlow
    pub fn get_iteration_types_of_iterable_slow(
        &mut self,
        t: TypeId,
        r: &IterationTypesResolver,
        error_node: Node,
        diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> IterationTypes {
        let property_name = self.get_property_name_for_known_symbol_name(&r.iterator_symbol_name);
        let method = self.get_property_of_type(t, &self.ast.names.intern(&property_name));
        if method.is_some() && !self.sym(method).flags.intersects(SymbolFlags::OPTIONAL) {
            let method_type = self.get_type_of_symbol(method);
            if self.is_type_any(method_type) {
                return IterationTypes {
                    yield_type: self.any_type,
                    return_type: self.any_type,
                    next_type: self.any_type,
                };
            }
            let all_signatures = self
                .get_signatures_of_type(method_type, SignatureKind::CALL)
                .to_vec();
            let valid_signatures: Vec<SignatureId> = all_signatures
                .iter()
                .copied()
                .filter(|&sig| self.get_min_argument_count(sig) == 0)
                .collect();
            if !valid_signatures.is_empty() {
                let return_types: Vec<TypeId> = valid_signatures
                    .iter()
                    .map(|&sig| self.get_return_type_of_signature(sig))
                    .collect();
                let iterator_type = self.get_intersection_type(&return_types);
                return self.get_iteration_types_of_iterator_worker(
                    iterator_type,
                    r,
                    error_node,
                    diagnostic_output,
                );
            }
            if error_node.is_some() && !all_signatures.is_empty() {
                let global_iterable_type_checked = (r.get_global_iterable_type_checked)(self);
                self.check_type_assignable_to_ex(
                    t,
                    global_iterable_type_checked,
                    error_node,
                    None,
                    diagnostic_output,
                );
            }
        }
        IterationTypes::default()
    }

    // Gets the *yield*, *return*, and *next* types from an `Iterator`-like or `AsyncIterator`-like type.
    //
    // If we successfully found the *yield*, *return*, and *next* types, an `IterationTypes` with non-nil
    // members is returned. Otherwise, a default `IterationTypes{}` is returned.
    // Go: checker/checker.go:6682 getIterationTypesOfIterator
    pub fn get_iteration_types_of_iterator(
        &mut self,
        t: TypeId,
        r: &IterationTypesResolver,
        error_node: Node,
        diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> IterationTypes {
        self.get_iteration_types_of_iterator_worker(t, r, error_node, diagnostic_output)
    }

    // Gets the *yield*, *return*, and *next* types from an `Iterator`-like or `AsyncIterator`-like type.
    //
    // If we successfully found the *yield*, *return*, and *next* types, an `IterationTypes` with non-nil
    // members is returned. Otherwise, a default `IterationTypes{}` is returned.
    //
    // NOTE: You probably don't want to call this directly and should be calling `getIterationTypesOfIterator` instead.
    // Go: checker/checker.go:6692 getIterationTypesOfIteratorWorker
    pub fn get_iteration_types_of_iterator_worker(
        &mut self,
        t: TypeId,
        r: &IterationTypesResolver,
        error_node: Node,
        diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> IterationTypes {
        if self.is_type_any(t) {
            return IterationTypes {
                yield_type: self.any_type,
                return_type: self.any_type,
                next_type: self.any_type,
            };
        }
        let iteration_types = self.get_iteration_types_of_iterator_fast(t, r);
        if iteration_types.has_types() {
            return iteration_types;
        }
        self.get_iteration_types_of_iterator_slow(t, r, error_node, diagnostic_output)
    }

    // Go: checker/checker.go:6703 getIterationTypesOfIteratorFast
    pub fn get_iteration_types_of_iterator_fast(
        &mut self,
        t: TypeId,
        r: &IterationTypesResolver,
    ) -> IterationTypes {
        // As an optimization, if the type is an instantiation of the following global type, then
        // just grab its related type arguments:
        // - `Iterable<T, TReturn, TNext>` or `AsyncIterable<T, TReturn, TNext>`
        // - `IteratorObject<T, TReturn, TNext>` or `AsyncIteratorObject<T, TReturn, TNext>`
        // - `IterableIterator<T, TReturn, TNext>` or `AsyncIterableIterator<T, TReturn, TNext>`
        // - `Generator<T, TReturn, TNext>` or `AsyncGenerator<T, TReturn, TNext>`
        let global_iterator_type = (r.get_global_iterator_type)(self);
        let mut matches = self.is_reference_to_type(t, global_iterator_type);
        if !matches {
            let global_iterator_object_type = (r.get_global_iterator_object_type)(self);
            matches = self.is_reference_to_type(t, global_iterator_object_type);
        }
        if !matches {
            let global_iterable_iterator_type = (r.get_global_iterable_iterator_type)(self);
            matches = self.is_reference_to_type(t, global_iterable_iterator_type);
        }
        if !matches {
            let global_generator_type = (r.get_global_generator_type)(self);
            matches = self.is_reference_to_type(t, global_generator_type);
        }
        if matches {
            let type_arguments = self.get_type_arguments(t);
            let (yield_type, return_type, next_type) =
                (type_arguments[0], type_arguments[1], type_arguments[2]);
            return r.get_resolved_iteration_types(self, yield_type, return_type, next_type);
        }
        // As an optimization, if the type is an instantiation of one of the following global types, then
        // just grab the related type argument:
        // - `ArrayIterator<T>`
        // - `MapIterator<T>`
        // - `SetIterator<T>`
        // - `StringIterator<T>`
        // - `ReadableStreamAsyncIterator<T>`
        let builtin_iterator_types = (r.get_global_builtin_iterator_types)(self);
        if self.is_reference_to_some_type(t, &builtin_iterator_types) {
            let yield_type = self.get_type_arguments(t)[0];
            let return_type = self.get_builtin_iterator_return_type();
            let unknown_type = self.unknown_type;
            return r.get_resolved_iteration_types(self, yield_type, return_type, unknown_type);
        }
        IterationTypes::default()
    }

    // Go: checker/checker.go:6730 getIterationTypesOfIteratorSlow
    pub fn get_iteration_types_of_iterator_slow(
        &mut self,
        t: TypeId,
        r: &IterationTypesResolver,
        error_node: Node,
        mut diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> IterationTypes {
        let next = self.get_iteration_types_of_method(
            t,
            r,
            "next",
            error_node,
            diagnostic_output.as_deref_mut(),
        );
        let return_ = self.get_iteration_types_of_method(
            t,
            r,
            "return",
            error_node,
            diagnostic_output.as_deref_mut(),
        );
        let throw = self.get_iteration_types_of_method(
            t,
            r,
            "throw",
            error_node,
            diagnostic_output.as_deref_mut(),
        );
        self.combine_iteration_types(&[next, return_, throw])
    }

    // Go: checker/checker.go:6738 getIterationTypesOfMethod
    pub fn get_iteration_types_of_method(
        &mut self,
        t: TypeId,
        resolver: &IterationTypesResolver,
        method_name: &str,
        error_node: Node,
        mut diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> IterationTypes {
        let method = self.get_property_of_type(t, &self.ast.names.intern(method_name));
        // Ignore 'return' or 'throw' if they are missing.
        if method.is_nil() && method_name != "next" {
            return IterationTypes::default();
        }
        let mut method_type = TypeId::NIL;
        if method.is_some()
            && !(method_name == "next" && self.sym(method).flags.intersects(SymbolFlags::OPTIONAL))
        {
            if method_name == "next" {
                method_type = self.get_type_of_symbol(method);
            } else {
                let method_symbol_type = self.get_type_of_symbol(method);
                method_type =
                    self.get_type_with_facts(method_symbol_type, TypeFacts::NE_UNDEFINED_OR_NULL);
            }
        }
        if self.is_type_any(method_type) {
            return IterationTypes {
                yield_type: self.any_type,
                return_type: self.any_type,
                next_type: self.any_type,
            };
        }
        // Both async and non-async iterators *must* have a `next` method.
        let mut method_signatures: Vec<SignatureId> = Vec::new();
        if method_type.is_some() {
            method_signatures = self
                .get_signatures_of_type(method_type, SignatureKind::CALL)
                .to_vec();
        }
        if method_signatures.is_empty() {
            if error_node.is_some() {
                let diagnostic = if method_name == "next" {
                    resolver.must_have_a_next_method_diagnostic
                } else {
                    resolver.must_be_a_method_diagnostic
                };
                self.report_diagnostic(
                    new_diagnostic_for_node(self.ast, error_node, diagnostic, args![method_name]),
                    diagnostic_output,
                );
            }
            return IterationTypes::default();
        }
        // If the method signature comes exclusively from the global iterator or generator type,
        // create iteration types from its type arguments like `getIterationTypesOfIteratorFast`
        // does (so as to remove `undefined` from the next and return types). We arrive here when
        // a contextual type for a generator was not a direct reference to one of those global types,
        // but looking up `methodType` referred to one of them (and nothing else). E.g., in
        // `interface SpecialIterator extends Iterator<number> {}`, `SpecialIterator` is not a
        // reference to `Iterator`, but its `next` member derives exclusively from `Iterator`.
        if method_signatures.len() == 1 && self.ty(method_type).symbol.is_some() {
            let global_generator_type = (resolver.get_global_generator_type)(self);
            let global_iterator_type = (resolver.get_global_iterator_type)(self);
            let method_type_symbol = self.ty(method_type).symbol;
            let global_generator_symbol = self.ty(global_generator_type).symbol;
            let is_generator_method = global_generator_symbol.is_some()
                && self.symbols.get_text(
                    &self.ast.names,
                    self.sym(global_generator_symbol).members,
                    method_name,
                ) == method_type_symbol;
            let global_iterator_symbol = self.ty(global_iterator_type).symbol;
            let is_iterator_method = !is_generator_method
                && global_iterator_symbol.is_some()
                && self.symbols.get_text(
                    &self.ast.names,
                    self.sym(global_iterator_symbol).members,
                    method_name,
                ) == method_type_symbol;
            if is_generator_method || is_iterator_method {
                let global_type = if is_generator_method {
                    global_generator_type
                } else {
                    global_iterator_type
                };
                let type_parameters = self
                    .ty(global_type)
                    .as_interface_type()
                    .type_parameters()
                    .to_vec();
                let mapper = self.ty(method_type).mapper();
                let mut next_type = TypeId::NIL;
                if method_name == "next" {
                    next_type = self.get_mapped_type(type_parameters[2], mapper);
                }
                let yield_type = self.get_mapped_type(type_parameters[0], mapper);
                let return_type = self.get_mapped_type(type_parameters[1], mapper);
                return IterationTypes {
                    yield_type,
                    return_type,
                    next_type,
                };
            }
        }
        // Extract the first parameter and return type of each signature.
        let mut method_parameter_types: Vec<TypeId> = Vec::new();
        let mut method_return_types: Vec<TypeId> = Vec::new();
        for &signature in &method_signatures {
            if method_name != "throw" && !self.sig(signature).parameters.is_empty() {
                let parameter_type = self.get_type_at_position(signature, 0);
                method_parameter_types.push(parameter_type);
            }
            let return_type = self.get_return_type_of_signature(signature);
            method_return_types.push(return_type);
        }
        // Resolve the *next* or *return* type from the first parameter of a `next()` or
        // `return()` method, respectively.
        let mut return_types: Vec<TypeId> = Vec::new();
        let mut next_type = TypeId::NIL;
        if method_name != "throw" {
            // PORT: Go `methodParameterTypes != nil` is true exactly when at least one
            // element was appended.
            let method_parameter_type = if !method_parameter_types.is_empty() {
                self.get_union_type(&method_parameter_types)
            } else {
                self.unknown_type
            };
            if method_name == "next" {
                // The value of `next(value)` is *not* awaited by async generators
                next_type = method_parameter_type;
            } else if method_name == "return" {
                // The value of `return(value)` *is* awaited by async generators
                let resolved =
                    (resolver.resolve_iteration_type)(self, method_parameter_type, error_node);
                let resolved_method_parameter_type = if resolved.is_some() {
                    resolved
                } else {
                    self.any_type
                };
                return_types.push(resolved_method_parameter_type);
            }
        }
        // Resolve the *yield* and *return* types from the return type of the method (i.e. `IteratorResult`)
        let yield_type;
        // PORT: Go `methodReturnTypes != nil` is true exactly when at least one
        // element was appended.
        let method_return_type = if !method_return_types.is_empty() {
            self.get_intersection_type(&method_return_types)
        } else {
            self.never_type
        };
        let resolved = (resolver.resolve_iteration_type)(self, method_return_type, error_node);
        let resolved_method_return_type = if resolved.is_some() {
            resolved
        } else {
            self.any_type
        };
        let iteration_types =
            self.get_iteration_types_of_iterator_result(resolved_method_return_type);
        if !iteration_types.has_types() {
            if error_node.is_some() {
                self.report_diagnostic(
                    new_diagnostic_for_node(
                        self.ast,
                        error_node,
                        resolver.must_have_a_value_diagnostic,
                        args![method_name],
                    ),
                    diagnostic_output.as_deref_mut(),
                );
            }
            yield_type = self.any_type;
            return_types.push(self.any_type);
        } else {
            yield_type = iteration_types.yield_type;
            return_types.push(iteration_types.return_type);
        }
        let union_return_type = self.get_union_type(&return_types);
        IterationTypes {
            yield_type,
            return_type: union_return_type,
            next_type,
        }
    }
    // Gets the *yield* and *return* types of an `IteratorResult`-like type.
    //
    // If we are unable to determine a *yield* or a *return* type, `noIterationTypes` is
    // returned to indicate to the caller that it should handle the error. Otherwise, an
    // `IterationTypes` record is returned.
    // Go: checker/checker.go:6846 getIterationTypesOfIteratorResult
    pub fn get_iteration_types_of_iterator_result(&mut self, t: TypeId) -> IterationTypes {
        if self.is_type_any(t) {
            return IterationTypes {
                yield_type: self.any_type,
                return_type: self.any_type,
                next_type: self.any_type,
            };
        }
        // As an optimization, if the type is an instantiation of one of the global `IteratorYieldResult<T>`
        // or `IteratorReturnResult<TReturn>` types, then just grab its type argument.
        // PORT: Go `c.getGlobalIteratorYieldResultType` is a stored func field
        // (`Rc<dyn Fn(&mut Checker) -> TypeId>`).
        let get_global_iterator_yield_result_type =
            self.get_global_iterator_yield_result_type.clone();
        let global_yield = get_global_iterator_yield_result_type(self);
        if self.is_reference_to_type(t, global_yield) {
            let arg = self.get_type_arguments(t)[0];
            return IterationTypes {
                yield_type: arg,
                return_type: TypeId::NIL,
                next_type: TypeId::NIL,
            };
        }
        let get_global_iterator_return_result_type =
            self.get_global_iterator_return_result_type.clone();
        let global_return = get_global_iterator_return_result_type(self);
        if self.is_reference_to_type(t, global_return) {
            let arg = self.get_type_arguments(t)[0];
            return IterationTypes {
                yield_type: TypeId::NIL,
                return_type: arg,
                next_type: TypeId::NIL,
            };
        }
        // Choose any constituents that can produce the requested iteration type.
        let yield_iterator_result = self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.is_yield_iterator_result(t)
        });
        let mut yield_type = TypeId::NIL;
        if yield_iterator_result != self.never_type {
            yield_type = self.get_type_of_property_of_type(
                yield_iterator_result,
                &Name::VALUE, /* as __String */
            );
        }
        let return_iterator_result = self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.is_return_iterator_result(t)
        });
        let mut return_type = TypeId::NIL;
        if return_iterator_result != self.never_type {
            return_type = self.get_type_of_property_of_type(
                return_iterator_result,
                &Name::VALUE, /* as __String */
            );
        }
        if yield_type.is_nil() && return_type.is_nil() {
            return IterationTypes {
                yield_type: TypeId::NIL,
                return_type: TypeId::NIL,
                next_type: TypeId::NIL,
            };
        }
        // From https://tc39.github.io/ecma262/#sec-iteratorresult-interface
        // > ... If the iterator does not have a return value, `value` is `undefined`. In that case, the
        // > `value` property may be absent from the conforming object if it does not inherit an explicit
        // > `value` property.
        let return_type = if return_type.is_some() {
            return_type
        } else {
            self.void_type
        };
        IterationTypes {
            yield_type,
            return_type,
            next_type: TypeId::NIL,
        }
    }

    // Go: checker/checker.go:6879 isYieldIteratorResult
    pub fn is_yield_iterator_result(&mut self, t: TypeId) -> bool {
        self.is_iterator_result(t, IterationTypeKind::YIELD)
    }

    // Go: checker/checker.go:6883 isReturnIteratorResult
    pub fn is_return_iterator_result(&mut self, t: TypeId) -> bool {
        self.is_iterator_result(t, IterationTypeKind::RETURN)
    }

    // Go: checker/checker.go:6887 isIteratorResult
    pub fn is_iterator_result(&mut self, t: TypeId, kind: IterationTypeKind) -> bool {
        // From https://tc39.github.io/ecma262/#sec-iteratorresult-interface:
        // > [done] is the result status of an iterator `next` method call. If the end of the iterator was reached `done` is `true`.
        // > If the end was not reached `done` is `false` and a value is available.
        // > If a `done` property (either own or inherited) does not exist, it is consider to have the value `false`.
        let done = self.get_type_of_property_of_type(t, &Name::DONE);
        let done_type = if done.is_some() {
            done
        } else {
            self.false_type
        };
        let source = if kind == IterationTypeKind::YIELD {
            self.false_type
        } else {
            self.true_type
        };
        self.is_type_assignable_to(source, done_type)
    }

    // Go: checker/checker.go:6896 reportTypeNotIterableError
    pub fn report_type_not_iterable_error(
        &mut self,
        error_node: Node,
        t: TypeId,
        allow_async_iterables: bool,
    ) -> Diagnostic {
        let message: &'static crate::diagnostics::Message = if allow_async_iterables {
            diag::Type_0_must_have_a_Symbol_asyncIterator_method_that_returns_an_async_iterator
        } else {
            diag::Type_0_must_have_a_Symbol_iterator_method_that_returns_an_iterator
        };
        let suggest_await = self.get_awaited_type_of_promise(t).is_some()
            || (!allow_async_iterables
                && is_for_of_statement(self.ast, error_node.parent(self.ast))
                && error_node.parent(self.ast).expression(self.ast) == error_node
                && {
                    let get_global_async_iterable_type =
                        self.get_global_async_iterable_type.clone();
                    get_global_async_iterable_type(self) != self.empty_generic_type
                }
                && {
                    let get_global_async_iterable_type =
                        self.get_global_async_iterable_type.clone();
                    let global = get_global_async_iterable_type(self);
                    let any = self.any_type;
                    let target =
                        self.create_type_from_generic_global_type(global, &[any, any, any]);
                    self.is_type_assignable_to(t, target)
                });
        let type_string = self.type_to_string_exported(t);
        self.error_and_maybe_suggest_await(error_node, suggest_await, message, args![type_string])
    }

    // Go: checker/checker.go:6911 getIterationDiagnosticDetails
    pub fn get_iteration_diagnostic_details(
        &mut self,
        use_: IterationUse,
        input_type: TypeId,
        allows_strings: bool,
    ) -> (&'static crate::diagnostics::Message, bool) {
        let yield_type = self.get_iteration_type_of_iterable(
            use_,
            IterationTypeKind::YIELD,
            input_type,
            Node::NIL, /*errorNode*/
        );
        if yield_type.is_some() {
            return (diag::Type_0_can_only_be_iterated_through_when_using_the_downlevelIteration_flag_or_with_a_target_of_es2015_or_higher, false);
        }
        let input_symbol = self.ty(input_type).symbol;
        if input_symbol.is_some()
            && is_es2015_or_later_iterable(self.ast.names.text(&self.sym(input_symbol).name))
        {
            return (diag::Type_0_can_only_be_iterated_through_when_using_the_downlevelIteration_flag_or_with_a_target_of_es2015_or_higher, true);
        }
        if allows_strings {
            return (diag::Type_0_is_not_an_array_type_or_a_string_type, true);
        }
        (diag::Type_0_is_not_an_array_type, true)
    }
}

// Go: checker/checker.go:6925 isES2015OrLaterIterable
pub fn is_es2015_or_later_iterable(n: &str) -> bool {
    matches!(
        n,
        "Float32Array"
            | "Float64Array"
            | "Int16Array"
            | "Int32Array"
            | "Int8Array"
            | "NodeList"
            | "Uint16Array"
            | "Uint32Array"
            | "Uint8Array"
            | "Uint8ClampedArray"
    )
}
