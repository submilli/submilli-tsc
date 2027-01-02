//! Conditional types: resolution, tail recursion and conditional flow constraints.

use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:24872 getConditionalType
    pub fn get_conditional_type(
        &mut self,
        root: Rc<RefCell<ConditionalRoot>>,
        mapper: MapperId,
        for_constraint: bool,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        let mut root = root;
        let mut mapper = mapper;
        let mut alias = alias;
        let mut result: TypeId;
        let mut extra_types: Vec<TypeId> = Vec::new();
        let mut tail_count = 0;
        // We loop here for an immediately nested conditional type in the false position, effectively treating
        // types of the form 'A extends B ? X : C extends D ? Y : E extends F ? Z : ...' as a single construct for
        // purposes of resolution. We also loop here when resolution of a conditional type ends in resolution of
        // another (or, through recursion, possibly the same) conditional type. In the potentially tail-recursive
        // cases we increment the tail recursion counter and stop after 1000 iterations.
        loop {
            if tail_count == 1000 {
                // constvar1: `ConstTypeVariableMemo` (a guard that Go's model does not need).
                self.const_type_variable_memo.mark += 1;
                let current_node = self.current_node;
                self.error(
                    current_node,
                    diag::Type_instantiation_is_excessively_deep_and_possibly_infinite,
                    args![],
                );
                return self.error_type;
            }
            let (root_node, root_check_type, root_extends_type, root_infer_type_parameters) = {
                let r = root.borrow();
                (
                    r.node,
                    r.check_type,
                    r.extends_type,
                    r.infer_type_parameters.clone(),
                )
            };
            let actual_check_type = self.get_actual_type_variable(root_check_type);
            let check_type = self.instantiate_type(actual_check_type, mapper);
            let extends_type = self.instantiate_type(root_extends_type, mapper);
            if check_type == self.error_type || extends_type == self.error_type {
                return self.error_type;
            }
            if check_type == self.wildcard_type || extends_type == self.wildcard_type {
                return self.wildcard_type;
            }
            let check_type_node = skip_type_parentheses(self.ast, root_node.check_type(self.ast));
            let extends_type_node =
                skip_type_parentheses(self.ast, root_node.extends_type(self.ast));
            // When the check and extends types are simple tuple types of the same arity, we defer resolution of the
            // conditional type when any tuple elements are generic. This is such that non-distributable conditional
            // types can be written `[X] extends [Y] ? ...` and be deferred similarly to `X extends Y ? ...`.
            let check_tuples = self.is_simple_tuple_type(check_type_node)
                && self.is_simple_tuple_type(extends_type_node)
                && check_type_node.elements(self.ast).len()
                    == extends_type_node.elements(self.ast).len();
            let check_type_deferred = self.is_deferred_type(check_type, check_tuples);
            let mut combined_mapper = MapperId::NIL;
            if !root_infer_type_parameters.is_empty() {
                // When we're looking at making an inference for an infer type, when we get its constraint, it'll automagically be
                // instantiated with the context, so it doesn't need the mapper for the inference context - however the constraint
                // may refer to another _root_, _uncloned_ `infer` type parameter [1], or to something mapped by `mapper` [2].
                // [1] Eg, if we have `Foo<T, U extends T>` and `Foo<number, infer B>` - `B` is constrained to `T`, which, in turn, has been instantiated
                // as `number`
                // Conversely, if we have `Foo<infer A, infer B>`, `B` is still constrained to `T` and `T` is instantiated as `A`
                // [2] Eg, if we have `Foo<T, U extends T>` and `Foo<Q, infer B>` where `Q` is mapped by `mapper` into `number` - `B` is constrained to `T`
                // which is in turn instantiated as `Q`, which is in turn instantiated as `number`.
                // So we need to:
                //    * combine `context.nonFixingMapper` with `mapper` so their constraints can be instantiated in the context of `mapper` (otherwise they'd only get inference context information)
                //    * incorporate all of the component mappers into the combined mapper for the true and false members
                // This means we have two mappers that need applying:
                //    * The original `mapper` used to create this conditional
                //    * The mapper that maps the infer type parameter to its inference result (`context.mapper`)
                let context = self.new_inference_context(
                    &root_infer_type_parameters,
                    SignatureId::NIL, /*signature*/
                    InferenceFlags::NONE,
                    None,
                );
                if mapper.is_some() {
                    let non_fixing_mapper = self.inference_context(context).non_fixing_mapper;
                    let combined = self.combine_type_mappers(non_fixing_mapper, mapper);
                    self.inference_context_mut(context).non_fixing_mapper = combined;
                }
                if !check_type_deferred {
                    // We don't want inferences from constraints as they may cause us to eagerly resolve the
                    // conditional type instead of deferring resolution. Also, we always want strict function
                    // types rules (i.e. proper contravariance) for inferences.
                    self.infer_types(
                        context,
                        check_type,
                        extends_type,
                        InferencePriority::NO_CONSTRAINTS | InferencePriority::ALWAYS_STRICT,
                        false,
                    );
                }
                // It's possible for 'infer T' type parameters to be given uninstantiated constraints when the
                // those type parameters are used in type references (see getInferredTypeParameterConstraint). For
                // that reason we need context.mapper to be first in the combined mapper. See #42636 for examples.
                let context_mapper = self.inference_context(context).mapper;
                if mapper.is_some() {
                    combined_mapper = self.combine_type_mappers(context_mapper, mapper);
                } else {
                    combined_mapper = context_mapper;
                }
            }
            // Instantiate the extends type including inferences for 'infer T' type parameters
            let inferred_extends_type = if combined_mapper.is_some() {
                self.instantiate_type(root_extends_type, combined_mapper)
            } else {
                extends_type
            };
            // We attempt to resolve the conditional type only when the check and extends types are non-generic
            if !check_type_deferred && !self.is_deferred_type(inferred_extends_type, check_tuples) {
                // Return falseType for a definitely false extends check. We check an instantiations of the two
                // types with type parameters mapped to the wildcard type, the most permissive instantiations
                // possible (the wildcard type is assignable to and from all types). If those are not related,
                // then no instantiations will be and we can just return the false branch type.
                let definitely_false = !self
                    .ty(inferred_extends_type)
                    .flags
                    .intersects(TypeFlags::ANY_OR_UNKNOWN)
                    && (self.ty(check_type).flags.intersects(TypeFlags::ANY) || {
                        let permissive_check = self.get_permissive_instantiation(check_type);
                        let permissive_extends =
                            self.get_permissive_instantiation(inferred_extends_type);
                        !self.is_type_assignable_to(permissive_check, permissive_extends)
                    });
                if definitely_false {
                    // Return union of trueType and falseType for 'any' since it matches anything. Furthermore, for a
                    // distributive conditional type applied to the constraint of a type variable, include trueType if
                    // there are possible values of the check type that are also possible values of the extends type.
                    // We use a reverse assignability check as it is less expensive than the comparable relationship
                    // and avoids false positives of a non-empty intersection check.
                    let include_true = self.ty(check_type).flags.intersects(TypeFlags::ANY)
                        || for_constraint
                            && !self
                                .ty(inferred_extends_type)
                                .flags
                                .intersects(TypeFlags::NEVER)
                            && {
                                let permissive_extends =
                                    self.get_permissive_instantiation(inferred_extends_type);
                                self.some_type(
                                    permissive_extends,
                                    &mut |c: &mut Checker, t: TypeId| {
                                        let permissive_check =
                                            c.get_permissive_instantiation(check_type);
                                        c.is_type_assignable_to(t, permissive_check)
                                    },
                                )
                            };
                    if include_true {
                        let true_type = self.get_type_from_type_node(root_node.true_type(self.ast));
                        let true_mapper = if combined_mapper.is_some() {
                            combined_mapper
                        } else {
                            mapper
                        };
                        let instantiated = self.instantiate_type(true_type, true_mapper);
                        extra_types.push(instantiated);
                    }
                    // If falseType is an immediately nested conditional type that isn't distributive or has an
                    // identical checkType, switch to that type and loop.
                    let false_type = self.get_type_from_type_node(root_node.false_type(self.ast));
                    if self.ty(false_type).flags.intersects(TypeFlags::CONDITIONAL) {
                        let new_root = self.ty(false_type).as_conditional_type().root.clone();
                        let (new_root_node, new_root_is_distributive, new_root_check_type) = {
                            let r = new_root.borrow();
                            (r.node, r.is_distributive, r.check_type)
                        };
                        if new_root_node.parent(self.ast) == root_node
                            && (!new_root_is_distributive || new_root_check_type == root_check_type)
                        {
                            root = new_root;
                            continue;
                        }
                        let (new_root, new_root_mapper) =
                            self.get_tail_recursion_root(false_type, mapper);
                        if let Some(new_root) = new_root {
                            let has_alias = new_root.borrow().alias.is_some();
                            root = new_root;
                            mapper = new_root_mapper;
                            alias = None;
                            if has_alias {
                                tail_count += 1;
                            }
                            continue;
                        }
                    }
                    result = self.instantiate_type(false_type, mapper);
                    break;
                }
                // Return trueType for a definitely true extends check. We check instantiations of the two
                // types with type parameters mapped to their restrictive form, i.e. a form of the type parameter
                // that has no constraint. This ensures that, for example, the type
                //   type Foo<T extends { x: any }> = T extends { x: string } ? string : number
                // doesn't immediately resolve to 'string' instead of being deferred.
                let definitely_true = self
                    .ty(inferred_extends_type)
                    .flags
                    .intersects(TypeFlags::ANY_OR_UNKNOWN)
                    || {
                        let restrictive_check = self.get_restrictive_instantiation(check_type);
                        let restrictive_extends =
                            self.get_restrictive_instantiation(inferred_extends_type);
                        self.is_type_assignable_to(restrictive_check, restrictive_extends)
                    };
                if definitely_true {
                    let true_type = self.get_type_from_type_node(root_node.true_type(self.ast));
                    let true_mapper = if combined_mapper.is_some() {
                        combined_mapper
                    } else {
                        mapper
                    };
                    let (new_root, new_root_mapper) =
                        self.get_tail_recursion_root(true_type, true_mapper);
                    if let Some(new_root) = new_root {
                        let has_alias = new_root.borrow().alias.is_some();
                        root = new_root;
                        mapper = new_root_mapper;
                        alias = None;
                        if has_alias {
                            tail_count += 1;
                        }
                        continue;
                    }
                    result = self.instantiate_type(true_type, true_mapper);
                    break;
                }
            }
            // Return a deferred type for a check that is neither definitely true nor definitely false
            result = self.new_conditional_type(root.clone(), mapper, combined_mapper);
            if alias.is_some() {
                self.ty_mut(result).alias = alias;
            } else {
                let root_alias = root.borrow().alias.clone();
                let instantiated_alias = self.instantiate_type_alias(root_alias, mapper);
                self.ty_mut(result).alias = instantiated_alias;
            }
            break;
        }
        if !extra_types.is_empty() {
            extra_types.push(result);
            return self.get_union_type(&extra_types);
        }
        result
    }

    // We tail-recurse for generic conditional types that (a) have not already been evaluated and cached, and
    // (b) are non distributive, have a check type that is unaffected by instantiation, or have a non-union check
    // type. Note that recursion is possible only through aliased conditional types, so we only increment the tail
    // recursion counter for those.
    // PORT: Go returns `(nil, nil)` for no root; here `(None, MapperId::NIL)`.
    // Go: checker/checker.go:25022 getTailRecursionRoot
    pub fn get_tail_recursion_root(
        &mut self,
        new_type: TypeId,
        new_mapper: MapperId,
    ) -> (Option<Rc<RefCell<ConditionalRoot>>>, MapperId) {
        if self.ty(new_type).flags.intersects(TypeFlags::CONDITIONAL) && new_mapper.is_some() {
            let new_root = self.ty(new_type).as_conditional_type().root.clone();
            // PORT: the shared list clone copies no elements, and the new
            // mapper keeps it as its sources.
            let (outer_type_parameters, is_distributive, root_check_type) = {
                let r = new_root.borrow();
                (
                    r.outer_type_parameters.clone(),
                    r.is_distributive,
                    r.check_type,
                )
            };
            if !outer_type_parameters.is_empty() {
                let conditional_mapper = self.ty(new_type).as_conditional_type().mapper;
                let type_param_mapper = self.combine_type_mappers(conditional_mapper, new_mapper);
                let mut type_arguments: Vec<TypeId> =
                    Vec::with_capacity(outer_type_parameters.len());
                for &t in &outer_type_parameters {
                    type_arguments.push(self.mapper_map(type_param_mapper, t));
                }
                let new_root_mapper =
                    self.new_type_mapper_shared(outer_type_parameters, type_arguments.into());
                let mut new_check_type = TypeId::NIL;
                if is_distributive {
                    new_check_type = self.get_mapped_type(root_check_type, new_root_mapper);
                }
                if new_check_type.is_nil()
                    || new_check_type == root_check_type
                    || !self
                        .ty(new_check_type)
                        .flags
                        .intersects(TypeFlags::UNION | TypeFlags::NEVER)
                {
                    return (Some(new_root), new_root_mapper);
                }
            }
        }
        (None, MapperId::NIL)
    }

    // Go: checker/checker.go:25041 isSimpleTupleType
    pub fn is_simple_tuple_type(&self, node: Node) -> bool {
        is_tuple_type_node(self.ast, node)
            && !node.elements(self.ast).is_empty()
            && !node.elements(self.ast).iter().any(|e| {
                is_optional_type_node(self.ast, e)
                    || is_rest_type_node(self.ast, e)
                    || is_named_tuple_member(self.ast, e)
                        && (e.question_token(self.ast).is_some()
                            || e.dot_dot_dot_token(self.ast).is_some())
            })
    }

    // Go: checker/checker.go:25047 isDeferredType
    pub fn is_deferred_type(&mut self, t: TypeId, check_tuples: bool) -> bool {
        if self.is_generic_type(t) {
            return true;
        }
        if check_tuples && self.is_tuple_type(t) {
            let element_types: Vec<TypeId> = self.get_element_types(t).to_vec();
            for e in element_types {
                if self.is_generic_type(e) {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/checker.go:25111 getTrueTypeFromConditionalType
    pub fn get_true_type_from_conditional_type(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).as_conditional_type().resolved_true_type.is_nil() {
            let (true_type_node, mapper) = {
                let d = self.ty(t).as_conditional_type();
                (d.root.borrow().node.true_type(self.ast), d.mapper)
            };
            let true_type = self.get_type_from_type_node(true_type_node);
            let resolved = self.instantiate_type(true_type, mapper);
            self.ty_mut(t).as_conditional_type_mut().resolved_true_type = resolved;
        }
        self.ty(t).as_conditional_type().resolved_true_type
    }

    // Go: checker/checker.go:25119 getFalseTypeFromConditionalType
    pub fn get_false_type_from_conditional_type(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .as_conditional_type()
            .resolved_false_type
            .is_nil()
        {
            let (false_type_node, mapper) = {
                let d = self.ty(t).as_conditional_type();
                (d.root.borrow().node.false_type(self.ast), d.mapper)
            };
            let false_type = self.get_type_from_type_node(false_type_node);
            let resolved = self.instantiate_type(false_type, mapper);
            self.ty_mut(t).as_conditional_type_mut().resolved_false_type = resolved;
        }
        self.ty(t).as_conditional_type().resolved_false_type
    }

    // Go: checker/checker.go:25127 getInferredTrueTypeFromConditionalType
    pub fn get_inferred_true_type_from_conditional_type(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .as_conditional_type()
            .resolved_inferred_true_type
            .is_nil()
        {
            let (true_type_node, combined_mapper) = {
                let d = self.ty(t).as_conditional_type();
                (d.root.borrow().node.true_type(self.ast), d.combined_mapper)
            };
            let resolved = if combined_mapper.is_some() {
                let true_type = self.get_type_from_type_node(true_type_node);
                self.instantiate_type(true_type, combined_mapper)
            } else {
                self.get_true_type_from_conditional_type(t)
            };
            self.ty_mut(t)
                .as_conditional_type_mut()
                .resolved_inferred_true_type = resolved;
        }
        self.ty(t).as_conditional_type().resolved_inferred_true_type
    }

    // Go: checker/checker.go:25517 getUniqueLiteralTypeForTypeParameter
    pub fn get_unique_literal_type_for_type_parameter(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return self.unique_literal_type;
        }
        t
    }

    // Go: checker/checker.go:25524 getConditionalFlowTypeOfType
    pub fn get_conditional_flow_type_of_type(&mut self, t: TypeId, node: Node) -> TypeId {
        // PORT: from the SourceFile or its EndOfFile token, Go's walk reaches
        // the nil parent of the SourceFile, and `IsParameterDeclaration(nil)`
        // dereferences it. The shortcuts below skip that walk.
        if matches!(
            node.kind(self.ast),
            SyntaxKind::SourceFile | SyntaxKind::EndOfFile
        ) {
            // Go loads `node.Kind` of the nil parent (offset 0): addr=0x0
            // (ast_generated.go:1949).
            crate::core::go_nil_dereference_at(0x0);
        }
        if let Some(facts) = frozen_node_store_facts(self.ast, node) {
            // PERF: hono P7-C7. The loop adds a constraint only under a
            // ConditionalType or MappedType parent, and its other tests have no
            // side effects. From a node of an alias-free store with local
            // parents, the parent walk stays in that store, so a store with
            // neither kind gives `t`.
            if facts.alias_free && facts.parents_local && !facts.has_flow_constraint_kind {
                return t;
            }
            // PERF: the walk reads only the parents and child fields of
            // frozen nodes, and with local parents it stays in this frozen
            // store, so its steps are the same on every call. A node with
            // type node links keeps them (it never gets links here); each
            // call then runs only the tests on `t` and the same calls in the
            // same order.
            if facts.parents_local
                && let Some(links) = self.type_node_links.try_get(node)
            {
                let steps = if links.flow_steps_known {
                    links.flow_steps.clone()
                } else {
                    let mut found: SmallVec<[FlowStep; 4]> = SmallVec::new();
                    for_each_conditional_flow_step(self.ast, node, |step| found.push(step));
                    let steps: Option<Rc<[FlowStep]>> =
                        (!found.is_empty()).then(|| Rc::from(&found[..]));
                    let links = self.type_node_links.get(node);
                    links.flow_steps_known = true;
                    links.flow_steps = steps.clone();
                    steps
                };
                let Some(steps) = steps else {
                    return t;
                };
                let mut constraints: SmallVec<[TypeId; 4]> = SmallVec::new();
                for &step in steps.iter() {
                    self.add_conditional_flow_constraint(t, step, &mut constraints);
                }
                return self.conditional_flow_type(t, &constraints);
            }
        }
        let mut constraints: SmallVec<[TypeId; 4]> = SmallVec::new();
        for_each_conditional_flow_step(self.ast, node, |step| {
            self.add_conditional_flow_constraint(t, step, &mut constraints);
        });
        self.conditional_flow_type(t, &constraints)
    }

    /// The part of the `getConditionalFlowTypeOfType` loop body that reads
    /// `t`, at one step of the walk (`for_each_conditional_flow_step`).
    fn add_conditional_flow_constraint(
        &mut self,
        t: TypeId,
        step: FlowStep,
        constraints: &mut SmallVec<[TypeId; 4]>,
    ) {
        match step {
            FlowStep::Conditional { parent, covariant } => {
                // Always substitute on type parameters, regardless of variance, since even
                // in contravariant positions, they may rely on substituted constraints to be valid
                if covariant || self.ty(t).flags.intersects(TypeFlags::TYPE_VARIABLE) {
                    let constraint = self.get_implied_constraint(
                        t,
                        parent.check_type(self.ast),
                        parent.extends_type(self.ast),
                    );
                    if constraint.is_some() {
                        constraints.push(constraint);
                    }
                }
            }
            FlowStep::Mapped { parent } => {
                if !self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
                    return;
                }
                let mapped_type = self.get_type_from_type_node(parent);
                // PORT: (`checker::work`, D-2112).
                if self.out_of_work() {
                    return;
                }
                let mapped_type_parameter = self.get_type_parameter_from_mapped_type(mapped_type);
                if mapped_type_parameter == self.get_actual_type_variable(t) {
                    let type_parameter = self.get_homomorphic_type_variable(mapped_type);
                    if type_parameter.is_some() {
                        let constraint = self.get_constraint_of_type_parameter(type_parameter);
                        if constraint.is_some()
                            && self.every_type(constraint, &mut |c: &mut Checker, t: TypeId| {
                                c.is_array_or_tuple_type(t)
                            })
                        {
                            let number_type = self.number_type;
                            let numeric_string_type = self.numeric_string_type;
                            constraints
                                .push(self.get_union_type(&[number_type, numeric_string_type]));
                        }
                    }
                }
            }
        }
    }

    /// The end of `getConditionalFlowTypeOfType`: `t`, or its substitution
    /// type when the walk found constraints.
    fn conditional_flow_type(&mut self, t: TypeId, constraints: &[TypeId]) -> TypeId {
        if !constraints.is_empty() {
            let intersection = self.get_intersection_type(constraints);
            return self.get_substitution_type(t, intersection);
        }
        t
    }

    // PORT: Go returns nil for no implied constraint; here `TypeId::NIL`.
    // Go: checker/checker.go:25561 getImpliedConstraint
    pub fn get_implied_constraint(
        &mut self,
        t: TypeId,
        check_node: Node,
        extends_node: Node,
    ) -> TypeId {
        if is_unary_tuple_type_node(self.ast, check_node)
            && is_unary_tuple_type_node(self.ast, extends_node)
        {
            return self.get_implied_constraint(
                t,
                check_node.elements(self.ast).get(0),
                extends_node.elements(self.ast).get(0),
            );
        }
        let check_type = self.get_type_from_type_node(check_node);
        if self.get_actual_type_variable(check_type) == self.get_actual_type_variable(t) {
            return self.get_type_from_type_node(extends_node);
        }
        TypeId::NIL
    }
}

// Go: checker/checker.go:25571 isUnaryTupleTypeNode
pub fn is_unary_tuple_type_node(ast: &Ast, node: Node) -> bool {
    is_tuple_type_node(ast, node) && node.elements(ast).len() == 1
}

/// The parent walk of Go `getConditionalFlowTypeOfType`, without the tests
/// on the type: calls `f` with each step where a branch of the loop body
/// can fire, in walk order. It reads only the AST. The loop body at other
/// steps adds nothing for any type, and a conditional step never takes the
/// mapped branch (its parent is not a MappedType).
// PERF: noderef1 G2. The walk reads each node through a view (`NodeRef`):
// no block lookup for a parent in the same store, where the Go reads
// made about six per step.
fn for_each_conditional_flow_step(ast: &Ast, node: Node, mut f: impl FnMut(FlowStep)) {
    let mut covariant = true;
    let mut node = NodeRef::new(ast, node);
    while node.is_some() && !is_statement_ref(ast, node) && node.kind(ast) != SyntaxKind::JsDoc {
        let parent = node.parent(ast);
        let parent_kind = parent.kind(ast);
        // only consider variance flipped by parameter locations - `keyof` types would usually be considered variance inverting, but
        // often get used in indexed accesses where they behave sortof invariantly, but our checking is lax
        if parent_kind == SyntaxKind::Parameter {
            covariant = !covariant;
        }
        if parent_kind == SyntaxKind::ConditionalType && node.node() == parent.node().true_type(ast)
        {
            f(FlowStep::Conditional {
                parent: parent.node(),
                covariant,
            });
        } else if parent_kind == SyntaxKind::MappedType
            && parent.node().name_type(ast).is_nil()
            && node.node() == parent.type_(ast)
        {
            f(FlowStep::Mapped {
                parent: parent.node(),
            });
        }
        node = parent;
    }
}
