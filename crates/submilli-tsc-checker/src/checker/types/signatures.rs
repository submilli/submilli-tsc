//! Signatures from declarations, and their instantiation, erasure and base forms.

use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:19729 getSignatureInstantiation
    pub fn get_signature_instantiation(
        &mut self,
        sig: SignatureId,
        type_arguments: &[TypeId],
        inferred_type_parameters: &[TypeId],
        // PORT: slice identity of `inferred_type_parameters`
        // (`InferenceContext::inferred_type_parameters_origin`; 0 when empty).
        inferred_type_parameters_origin: u32,
    ) -> SignatureId {
        let type_parameters = self.sig(sig).type_parameters.clone();
        let min_type_argument_count = self.get_min_type_argument_count(&type_parameters);
        let filled = self.fill_missing_type_arguments(
            type_arguments,
            &type_parameters,
            min_type_argument_count,
        );
        let instantiated_signature =
            self.get_signature_instantiation_without_filling_in_type_arguments(sig, &filled);
        if !inferred_type_parameters.is_empty() {
            let return_type = self.get_return_type_of_signature(instantiated_signature);
            let return_signature = self.get_single_call_or_construct_signature(return_type);
            if return_signature.is_some() {
                let new_return_signature = self.clone_signature(return_signature);
                let r = self.sig_mut(new_return_signature);
                r.type_parameters = inferred_type_parameters.to_vec();
                r.type_parameters_origin = inferred_type_parameters_origin;
                let new_return_type = self.get_or_create_type_from_signature(new_return_signature);
                let instantiated_mapper = self.sig(instantiated_signature).mapper;
                self.ty_mut(new_return_type).as_object_type_mut().mapper = instantiated_mapper;
                let new_instantiated_signature = self.clone_signature(instantiated_signature);
                self.sig_mut(new_instantiated_signature)
                    .resolved_return_type = new_return_type;
                return new_instantiated_signature;
            }
        }
        instantiated_signature
    }

    // Go: checker/checker.go:19746 cloneSignature
    pub fn clone_signature(&mut self, sig: SignatureId) -> SignatureId {
        let s = self.sig(sig);
        let flags = s.flags & SignatureFlags::PROPAGATING_FLAGS;
        let declaration = s.declaration;
        let type_parameters = s.type_parameters.clone();
        let this_parameter = s.this_parameter;
        let parameters = s.parameters.clone();
        let min_argument_count = s.min_argument_count;
        let target = s.target;
        let mapper = s.mapper;
        let composite = s.composite.clone();
        let result = self.new_signature(
            flags,
            declaration,
            &type_parameters,
            this_parameter,
            &parameters,
            TypeId::NIL,
            TypePredicateId::NIL,
            min_argument_count,
        );
        // Go shares the type parameter slice with the clone.
        let origin = self.share_type_parameters_origin(sig);
        let r = self.sig_mut(result);
        r.target = target;
        r.mapper = mapper;
        r.composite = composite;
        r.type_parameters_origin = origin;
        result
    }

    // Go: checker/checker.go:19754 getSignatureInstantiationWithoutFillingInTypeArguments
    pub fn get_signature_instantiation_without_filling_in_type_arguments(
        &mut self,
        sig: SignatureId,
        type_arguments: &[TypeId],
    ) -> SignatureId {
        let key = CachedSignatureKey {
            sig,
            key: get_type_list_key(type_arguments),
        };
        let mut instantiation = self
            .cached_signatures
            .get(&key)
            .copied()
            .unwrap_or_default();
        if instantiation.is_nil() {
            instantiation = self.create_signature_instantiation(sig, type_arguments);
            self.cached_signatures.insert(key, instantiation);
        }
        instantiation
    }

    // Go: checker/checker.go:19764 createSignatureInstantiation
    pub fn create_signature_instantiation(
        &mut self,
        sig: SignatureId,
        type_arguments: &[TypeId],
    ) -> SignatureId {
        let mapper = self.create_signature_type_mapper(sig, type_arguments);
        self.instantiate_signature_ex(sig, mapper, true /*eraseTypeParameters*/)
    }

    // Go: checker/checker.go:19768 createSignatureTypeMapper
    pub fn create_signature_type_mapper(
        &mut self,
        sig: SignatureId,
        type_arguments: &[TypeId],
    ) -> MapperId {
        let type_parameters = self.get_type_parameters_for_mapper(sig);
        self.new_type_mapper(&type_parameters, type_arguments)
    }

    // Go: checker/checker.go:19772 getTypeParametersForMapper
    pub fn get_type_parameters_for_mapper(&mut self, sig: SignatureId) -> Vec<TypeId> {
        let type_parameters = self.sig(sig).type_parameters.clone();
        let mut result = Vec::with_capacity(type_parameters.len());
        for tp in type_parameters {
            let mapper = self.ty(tp).mapper();
            result.push(self.instantiate_type(tp, mapper));
        }
        result
    }

    // Go: checker/checker.go:19777 getSingleCallSignature
    // If type has a single call signature and no other members, return that signature. Otherwise, return nil.
    pub fn get_single_call_signature(&mut self, t: TypeId) -> SignatureId {
        self.get_single_signature(t, SignatureKind::CALL, false /*allowMembers*/)
    }

    // Go: checker/checker.go:19781 getSingleCallOrConstructSignature
    pub fn get_single_call_or_construct_signature(&mut self, t: TypeId) -> SignatureId {
        let call_sig =
            self.get_single_signature(t, SignatureKind::CALL, false /*allowMembers*/);
        if call_sig.is_some() {
            return call_sig;
        }
        self.get_single_signature(t, SignatureKind::CONSTRUCT, false /*allowMembers*/)
    }

    // Go: checker/checker.go:19789 getSingleSignature
    pub fn get_single_signature(
        &mut self,
        t: TypeId,
        kind: SignatureKind,
        allow_members: bool,
    ) -> SignatureId {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::OBJECT) {
            // PERF: a resolved type reads its members here; the rest is out
            // of line.
            if !ty.object_flags.intersects(ObjectFlags::MEMBERS_RESOLVED) {
                return self.get_single_signature_of_unresolved(t, kind, allow_members);
            }
            return Self::single_signature_of_resolved(
                ty.as_structured_type(),
                kind,
                allow_members,
            );
        }
        SignatureId::NIL
    }

    /// `get_single_signature` of an object type whose members are not
    /// resolved.
    #[inline(never)]
    fn get_single_signature_of_unresolved(
        &mut self,
        t: TypeId,
        kind: SignatureKind,
        allow_members: bool,
    ) -> SignatureId {
        let resolved = self.resolve_structured_type_members(t);
        Self::single_signature_of_resolved(resolved, kind, allow_members)
    }

    /// The object type case of `get_single_signature` on resolved members.
    #[inline(always)]
    fn single_signature_of_resolved(
        resolved: &StructuredType,
        kind: SignatureKind,
        allow_members: bool,
    ) -> SignatureId {
        if allow_members || resolved.properties.is_empty() && resolved.index_infos().is_empty() {
            if kind == SignatureKind::CALL
                && resolved.call_signatures().len() == 1
                && resolved.construct_signatures().is_empty()
            {
                return resolved.call_signatures()[0];
            }
            if kind == SignatureKind::CONSTRUCT
                && resolved.construct_signatures().len() == 1
                && resolved.call_signatures().is_empty()
            {
                return resolved.construct_signatures()[0];
            }
        }
        SignatureId::NIL
    }

    // Go: checker/checker.go:19804 getOrCreateTypeFromSignature
    pub fn get_or_create_type_from_signature(&mut self, sig: SignatureId) -> TypeId {
        // There are two ways to declare a construct signature, one is by declaring a class constructor
        // using the constructor keyword, and the other is declaring a bare construct signature in an
        // object type literal or interface (using the new keyword). Each way of declaring a constructor
        // will result in a different declaration kind.
        if self.sig(sig).isolated_signature_type.is_nil() {
            let declaration = self.sig(sig).declaration;
            let kind = if declaration.is_some() {
                declaration.kind(self.ast)
            } else {
                SyntaxKind::Unknown
            };
            // If declaration is undefined, it is likely to be the signature of the default constructor.
            let is_constructor = kind == SyntaxKind::Unknown
                || kind == SyntaxKind::Constructor
                || kind == SyntaxKind::ConstructSignature
                || kind == SyntaxKind::ConstructorType;

            let symbol = if declaration.is_some() {
                declaration.symbol(self.ast)
            } else {
                SymbolId::NIL
            };
            let t = self.new_object_type(
                ObjectFlags::ANONYMOUS | ObjectFlags::SINGLE_SIGNATURE_TYPE,
                symbol,
            );
            if is_constructor {
                self.set_structured_type_members(t, SymbolTable::NIL, &[], &[sig], &[]);
            } else {
                self.set_structured_type_members(t, SymbolTable::NIL, &[sig], &[], &[]);
            }
            self.sig_mut(sig).isolated_signature_type = t;
        }
        self.sig(sig).isolated_signature_type
    }

    // Go: checker/checker.go:19832 getErasedSignature
    pub fn get_erased_signature(&mut self, signature: SignatureId) -> SignatureId {
        if self.sig(signature).type_parameters.is_empty() {
            return signature;
        }
        let key = CachedSignatureKey {
            sig: signature,
            key: *SIGNATURE_KEY_ERASED,
        };
        let mut erased = self
            .cached_signatures
            .get(&key)
            .copied()
            .unwrap_or_default();
        if erased.is_nil() {
            let type_parameters = self.sig(signature).type_parameters.clone();
            let any_type = self.any_type;
            let mapper = self.new_array_to_single_type_mapper(&type_parameters, any_type);
            erased =
                self.instantiate_signature_ex(signature, mapper, true /*eraseTypeParameters*/);
            self.cached_signatures.insert(key, erased);
        }
        erased
    }

    // Go: checker/checker.go:19845 getCanonicalSignature
    pub fn get_canonical_signature(&mut self, signature: SignatureId) -> SignatureId {
        if self.sig(signature).type_parameters.is_empty() {
            return signature;
        }
        let key = CachedSignatureKey {
            sig: signature,
            key: *SIGNATURE_KEY_CANONICAL,
        };
        let mut canonical = self
            .cached_signatures
            .get(&key)
            .copied()
            .unwrap_or_default();
        if canonical.is_nil() {
            canonical = self.create_canonical_signature(signature);
            self.cached_signatures.insert(key, canonical);
        }
        canonical
    }

    // Go: checker/checker.go:19858 createCanonicalSignature
    pub fn create_canonical_signature(&mut self, signature: SignatureId) -> SignatureId {
        // Create an instantiation of the signature where each unconstrained type parameter is replaced with
        // its original. When a generic class or interface is instantiated, each generic method in the class or
        // interface is instantiated with a fresh set of cloned type parameters (which we need to handle scenarios
        // where different generations of the same type parameter are in scope). This leads to a lot of new type
        // identities, and potentially a lot of work comparing those identities, so here we create an instantiation
        // that uses the original type identities for all unconstrained type parameters.
        let type_parameters = self.sig(signature).type_parameters.clone();
        let mut type_arguments = Vec::with_capacity(type_parameters.len());
        for tp in type_parameters {
            let target = self.ty(tp).target();
            if target.is_some() && self.get_constraint_of_type_parameter(target).is_nil() {
                type_arguments.push(target);
            } else {
                type_arguments.push(tp);
            }
        }
        self.get_signature_instantiation(
            signature,
            &type_arguments,
            &[], /*inferredTypeParameters*/
            0,
        )
    }

    // Go: checker/checker.go:19874 getBaseSignature
    pub fn get_base_signature(&mut self, signature: SignatureId) -> SignatureId {
        if self.sig(signature).type_parameters.is_empty() {
            return signature;
        }
        let key = CachedSignatureKey {
            sig: signature,
            key: *SIGNATURE_KEY_BASE,
        };
        if let Some(&cached) = self.cached_signatures.get(&key) {
            if cached.is_some() {
                return cached;
            }
        }
        // PORT: copied only on a cache miss, like `get_erased_signature`.
        // PERF: the type parameters, the constraints and the passes use
        // stack lists (`base_constraints` and `scratch` swap after each
        // pass). The calls and their order are Go's; each mapper still keeps
        // its own `SharedList` copy.
        let type_parameters: SmallVec<[TypeId; 8]> = self
            .sig(signature)
            .type_parameters
            .iter()
            .copied()
            .collect();
        let mut constraints: SmallVec<[TypeId; 8]> = SmallVec::with_capacity(type_parameters.len());
        for &tp in &type_parameters {
            let constraint = self.get_constraint_of_type_parameter(tp);
            constraints.push(if constraint.is_some() {
                constraint
            } else {
                self.unknown_type
            });
        }
        let base_constraint_mapper = self.new_type_mapper(&type_parameters, &constraints);
        let mut base_constraints: SmallVec<[TypeId; 8]> = SmallVec::new();
        self.instantiate_types_into(
            &type_parameters,
            base_constraint_mapper,
            &mut base_constraints,
        );
        let mut scratch: SmallVec<[TypeId; 8]> = SmallVec::new();
        // Run the immediate constraint mapper N-1 times so non-circular interdependent type parameters
        // resolve to their external dependencies without adding an extra expansion step for self-recursive constraints.
        for _ in 0..type_parameters.len() - 1 {
            self.instantiate_types_into(&base_constraints, base_constraint_mapper, &mut scratch);
            std::mem::swap(&mut base_constraints, &mut scratch);
        }
        // and then apply a type eraser to remove any remaining circularly dependent type parameters
        let any_type = self.any_type;
        let eraser = self.new_array_to_single_type_mapper(&type_parameters, any_type);
        self.instantiate_types_into(&base_constraints, eraser, &mut scratch);
        std::mem::swap(&mut base_constraints, &mut scratch);
        let mapper = self.new_type_mapper(&type_parameters, &base_constraints);
        let result =
            self.instantiate_signature_ex(signature, mapper, true /*eraseTypeParameters*/);
        self.cached_signatures.insert(key, result);
        result
    }

    // Go: checker/checker.go:19902 instantiateSignatureInContextOf
    // Instantiate a generic signature in the context of a non-generic signature (section 3.8.5 in TypeScript spec)
    pub fn instantiate_signature_in_context_of(
        &mut self,
        signature: SignatureId,
        contextual_signature: SignatureId,
        inference_context: InferenceContextId,
        compare_types: Option<TypeComparer>,
    ) -> SignatureId {
        let type_parameters = self.get_type_parameters_for_mapper(signature);
        let context = self.new_inference_context(
            &type_parameters,
            signature,
            InferenceFlags::NONE,
            compare_types,
        );
        // We clone the inferenceContext to avoid fixing. For example, when the source signature is <T>(x: T) => T[] and
        // the contextual signature is (...args: A) => B, we want to infer the element type of A's constraint (say 'any')
        // for T but leave it possible to later infer '[any]' back to A.
        let rest_type = self.get_effective_rest_type(contextual_signature);
        let mut mapper = MapperId::NIL;
        if inference_context.is_some() {
            if rest_type.is_some()
                && self
                    .ty(rest_type)
                    .flags
                    .intersects(TypeFlags::TYPE_PARAMETER)
            {
                mapper = self.inference_context(inference_context).non_fixing_mapper;
            } else {
                mapper = self.inference_context(inference_context).mapper;
            }
        }
        let source_signature = if mapper.is_some() {
            self.instantiate_signature(contextual_signature, mapper)
        } else {
            contextual_signature
        };
        self.apply_to_parameter_types(
            source_signature,
            signature,
            &mut |c: &mut Checker, source: TypeId, target: TypeId| {
                // Type parameters from outer context referenced by source type are fixed by instantiation of the source type
                c.infer_types(context, source, target, InferencePriority::NONE, false);
            },
        );
        if inference_context.is_nil() {
            self.apply_to_return_types(
                contextual_signature,
                signature,
                &mut |c: &mut Checker, source: TypeId, target: TypeId| {
                    c.infer_types(
                        context,
                        source,
                        target,
                        InferencePriority::RETURN_TYPE,
                        false,
                    );
                },
            );
        }
        let inferred_types = self.get_inferred_types(context);
        self.get_signature_instantiation(
            signature,
            &inferred_types,
            &[], /*inferredTypeParameters*/
            0,
        )
    }

    // Go: checker/checker.go:20242 getSignaturesOfSymbol
    pub fn get_signatures_of_symbol(&mut self, symbol: SymbolId) -> Vec<SignatureId> {
        if symbol.is_nil() {
            return Vec::new();
        }
        let mut result: Vec<SignatureId> = Vec::new();
        let declarations = self.sym(symbol).declarations.clone();
        for (i, &decl) in declarations.iter().enumerate() {
            if !is_function_like(self.ast, decl) {
                continue;
            }
            // Don't include signature if node is the implementation of an overloaded function. A node is considered
            // an implementation node if it has a body and the previous node is of the same kind and immediately
            // precedes the implementation node (i.e. has the same parent and ends where the implementation starts).
            if i > 0 && decl.body(self.ast).is_some() {
                let previous = declarations[i - 1];
                if decl.parent(self.ast) == previous.parent(self.ast)
                    && decl.kind(self.ast) == previous.kind(self.ast)
                    && decl.pos(self.ast) == previous.end(self.ast)
                {
                    continue;
                }
            }
            let sig = self.get_signature_from_declaration(decl);
            result.push(sig);
        }
        result
    }

    // Go: checker/checker.go:20272 getSignatureFromDeclaration
    pub fn get_signature_from_declaration(&mut self, declaration: Node) -> SignatureId {
        let resolved = self.signature_links.get(declaration).resolved_signature;
        if resolved.is_some() {
            return resolved;
        }
        // PORT: Go `declaration.Parameters()` dereferences nil for a node
        // that is not function-like (the API can pass any node). The port's
        // nil list reads as empty, so it would make and register a
        // signature. Nothing before Go's first read has a side effect.
        let parameter_list = declaration.parameter_list(self.ast);
        if parameter_list.is_nil() {
            // Go loads `FunctionLikeData().Parameters` of the nil data (offset 0x18): addr=0x18
            // (ast.go:200).
            crate::core::go_nil_dereference_at(0x18);
        }
        // PERF: chkport1 item 5. Go reads `declaration.Parameters()`,
        // `declaration.Kind` and `param.Symbol()` as plain fields. Here each
        // one is an AST store read, so they are read once: `params` for the
        // untyped test, the loop and `hasRestParameter`, `kind` for the kind
        // tests (`ast.IsXxx(declaration)`).
        let params = parameter_list.nodes(self.ast);
        let kind = declaration.kind(self.ast);
        let mut parameters: Vec<SymbolId> = Vec::new();
        let mut flags = SignatureFlags::NONE;
        let mut this_parameter = SymbolId::NIL;
        let mut min_argument_count: i32 = 0;
        let mut has_this_parameter = false;
        let iife = get_immediately_invoked_function_expression(self.ast, declaration);
        for (i, param) in params.iter().enumerate() {
            let param_node_symbol = param.symbol(self.ast);
            let mut param_symbol = param_node_symbol;
            let type_node = param.type_(self.ast);
            // Include parameter symbol instead of property symbol in the signature
            if param_symbol.is_some()
                && self
                    .sym(param_symbol)
                    .flags
                    .intersects(SymbolFlags::PROPERTY)
                && !is_binding_pattern(self.ast, param.name(self.ast))
            {
                let name = self.sym(param_symbol).name.clone();
                let resolve_name = self.resolve_name.clone();
                let resolved_symbol = resolve_name(
                    self,
                    param,
                    self.ast.names.text(&name),
                    SymbolFlags::VALUE,
                    None,  /*nameNotFoundMessage*/
                    false, /*isUse*/
                    false, /*excludeGlobals*/
                );
                param_symbol = resolved_symbol;
            }
            if i == 0 && self.sym(param_symbol).name == Name::THIS {
                has_this_parameter = true;
                this_parameter = param_node_symbol;
            } else {
                parameters.push(param_symbol);
            }
            if type_node.is_some() && type_node.kind(self.ast) == SyntaxKind::LiteralType {
                flags |= SignatureFlags::HAS_LITERAL_TYPES;
            }
            // Record a new minimum argument count if this is not an optional parameter
            let is_optional_parameter = is_optional_declaration(self.ast, param)
                || param.initializer(self.ast).is_some()
                || is_rest_parameter(self.ast, param)
                || iife.is_some()
                    && parameters.len() > iife.arguments(self.ast).len()
                    && type_node.is_nil();
            if !is_optional_parameter {
                min_argument_count = parameters.len() as i32;
            }
        }
        // If only one accessor includes a this-type annotation, the other behaves as if it had the same type annotation
        if (kind == SyntaxKind::GetAccessor || kind == SyntaxKind::SetAccessor)
            && self.has_bindable_name(declaration)
            && (!has_this_parameter || this_parameter.is_nil())
        {
            let other_kind = if kind == SyntaxKind::GetAccessor {
                SyntaxKind::SetAccessor
            } else {
                SyntaxKind::GetAccessor
            };
            let symbol = self.get_symbol_of_declaration(declaration);
            let other = get_declaration_of_kind(self.ast, &self.symbols, symbol, other_kind);
            if other.is_some() {
                this_parameter = self.get_annotated_accessor_this_parameter(other);
            }
        }
        let mut class_type = TypeId::NIL;
        if kind == SyntaxKind::Constructor {
            let merged = self.get_merged_symbol(declaration.parent(self.ast).symbol(self.ast));
            class_type = self.get_declared_type_of_class_or_interface(merged);
        }
        let (type_parameters, type_parameters_origin) = if class_type.is_some() {
            let type_parameters = self
                .ty(class_type)
                .as_interface_type()
                .local_type_parameters()
                .to_vec();
            (
                type_parameters,
                self.class_type_parameters_origin(class_type),
            )
        } else {
            self.get_type_parameters_from_declaration_ex(declaration)
        };
        // Go `hasRestParameter(declaration)` on the list read above.
        if params
            .last()
            .is_some_and(|n| is_rest_parameter(self.ast, n))
        {
            flags |= SignatureFlags::HAS_REST_PARAMETER;
        }
        if kind == SyntaxKind::ConstructorType
            || kind == SyntaxKind::Constructor
            || kind == SyntaxKind::ConstructSignature
        {
            flags |= SignatureFlags::CONSTRUCT;
        }
        if kind == SyntaxKind::ConstructorType
            && has_syntactic_modifier(self.ast, declaration, ModifierFlags::ABSTRACT)
            || kind == SyntaxKind::Constructor
                && has_syntactic_modifier(
                    self.ast,
                    declaration.parent(self.ast),
                    ModifierFlags::ABSTRACT,
                )
        {
            flags |= SignatureFlags::ABSTRACT;
        }
        let sig = self.new_signature(
            flags,
            declaration,
            &type_parameters,
            this_parameter,
            &parameters,
            TypeId::NIL,          /*resolvedReturnType*/
            TypePredicateId::NIL, /*resolvedTypePredicate*/
            min_argument_count,
        );
        self.sig_mut(sig).type_parameters_origin = type_parameters_origin;
        self.signature_links.get(declaration).resolved_signature = sig;
        sig
    }

    // Go: checker/checker.go:20348 getTypeParametersFromDeclaration
    pub fn get_type_parameters_from_declaration(&mut self, declaration: Node) -> Vec<TypeId> {
        self.get_type_parameters_from_declaration_ex(declaration).0
    }

    // PORT: `getTypeParametersFromDeclaration` plus the slice identity of
    // the result (`Signature::type_parameters_origin`): Go returns the
    // full signature's own slice, or a new one.
    pub fn get_type_parameters_from_declaration_ex(
        &mut self,
        declaration: Node,
    ) -> (Vec<TypeId>, u32) {
        let mut result: Vec<TypeId> = Vec::new();
        for node in declaration.type_parameters(self.ast).iter() {
            let t = self.get_declared_type_of_type_parameter(node.symbol(self.ast));
            append_if_unique(&mut result, t);
        }
        (result, 0)
    }

    // Go: checker/checker.go:20359 getAnnotatedAccessorThisParameter
    pub fn get_annotated_accessor_this_parameter(&mut self, accessor: Node) -> SymbolId {
        let parameter = self.get_accessor_this_parameter(accessor);
        if parameter.is_some() {
            return parameter.symbol(self.ast);
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:20367 getAccessorThisParameter
    pub fn get_accessor_this_parameter(&self, accessor: Node) -> Node {
        let expected = if is_get_accessor_declaration(self.ast, accessor) {
            1
        } else {
            2
        };
        if accessor.parameters(self.ast).len() == expected {
            return get_this_parameter(self.ast, accessor);
        }
        Node::NIL
    }

    // Go: checker/checker.go:28337 expandSignatureParametersWithTupleMembers
    // PORT: restType is a *TypeReference in Go; it is passed as its TypeId.
    pub fn expand_signature_parameters_with_tuple_members(
        &mut self,
        signature: SignatureId,
        rest_type: TypeId,
        rest_index: i32,
        rest_symbol: SymbolId,
    ) -> Vec<SymbolId> {
        let element_types = self.get_type_arguments(rest_type);
        let element_infos = self.target_tuple_type(rest_type).element_infos.clone();
        let associated_names =
            self.get_uniq_associated_names_from_tuple_type(rest_type, rest_symbol);
        let mut expanded: Vec<SymbolId> =
            Vec::with_capacity(rest_index as usize + element_types.len());
        expanded.extend_from_slice(&self.sig(signature).parameters[..rest_index as usize]);
        for (i, &t) in element_types.iter().enumerate() {
            let flags = element_infos[i].flags;
            let mut check_flags = CheckFlags::NONE;
            if flags.intersects(ElementFlags::VARIABLE) {
                check_flags = CheckFlags::REST_PARAMETER;
            } else if flags.intersects(ElementFlags::OPTIONAL) {
                check_flags = CheckFlags::OPTIONAL_PARAMETER;
            }
            let symbol = self.new_symbol_ex(
                SymbolFlags::FUNCTION_SCOPED_VARIABLE,
                self.ast.names.intern(&associated_names[i]),
                check_flags,
            );
            let resolved_type = if flags.intersects(ElementFlags::REST) {
                self.create_array_type(t)
            } else {
                t
            };
            self.value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type = resolved_type;
            expanded.push(symbol);
        }
        expanded
    }

    // Go: checker/checker.go:28363 getUniqAssociatedNamesFromTupleType
    // PORT: t is a *TypeReference in Go; it is passed as its TypeId.
    pub fn get_uniq_associated_names_from_tuple_type(
        &mut self,
        t: TypeId,
        rest_symbol: SymbolId,
    ) -> Vec<String> {
        let element_infos = self.target_tuple_type(t).element_infos.clone();
        let mut names: Vec<String> = vec![String::new(); element_infos.len()];
        let mut counters: FxHashMap<String, i32> = FxHashMap::default();
        for (i, info) in element_infos.iter().enumerate() {
            names[i] = self.get_tuple_element_label(*info, rest_symbol, i as i32);
            // count duplicates using negative values
            *counters.entry(names[i].clone()).or_insert(0) -= 1;
        }
        for i in 0..names.len() {
            let name = names[i].clone();
            if counters.get(&name).copied().unwrap_or(0) == -1 {
                continue;
            }
            loop {
                let counter = counters.entry(name.clone()).or_insert(0);
                if *counter < 0 {
                    // switch to a positive suffix counter
                    *counter = 0;
                }
                *counter += 1;
                let candidate_name = format!("{}_{}", name, *counter);
                if counters.get(&candidate_name).copied().unwrap_or(0) == 0 {
                    names[i] = candidate_name;
                    break;
                }
            }
        }
        names
    }
}

// Go: checker/checker.go:28392 hasRestParameter
pub fn has_rest_parameter(ast: &Ast, signature: Node) -> bool {
    let last = signature.parameters(ast).last().unwrap_or(Node::NIL);
    last.is_some() && is_rest_parameter(ast, last)
}

// Go: checker/checker.go:28397 isRestParameter
pub fn is_rest_parameter(ast: &Ast, param: Node) -> bool {
    param.dot_dot_dot_token(ast).is_some()
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:28401 getNameFromIndexInfo
    // PORT: a Checker method because it reads the IndexInfo arena.
    pub fn get_name_from_index_info(&self, info: IndexInfoId) -> String {
        let declaration = self.index_info(info).declaration;
        if declaration.is_some() {
            return declaration_name_to_string(
                self.ast,
                declaration.parameters(self.ast).to_vec()[0].name(self.ast),
            );
        }
        "x".to_string()
    }
    // Go: checker/checker.go:29625 getTypeOfFirstParameterOfSignature
    pub fn get_type_of_first_parameter_of_signature(&mut self, signature: SignatureId) -> TypeId {
        let never_type = self.never_type;
        self.get_type_of_first_parameter_of_signature_with_fallback(signature, never_type)
    }

    // Go: checker/checker.go:29629 getTypeOfFirstParameterOfSignatureWithFallback
    pub fn get_type_of_first_parameter_of_signature_with_fallback(
        &mut self,
        signature: SignatureId,
        fallback_type: TypeId,
    ) -> TypeId {
        if !self.sig(signature).parameters.is_empty() {
            return self.get_type_at_position(signature, 0);
        }
        fallback_type
    }
}
