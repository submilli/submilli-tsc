//! Constraints of type parameters and base constraints.

use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:17456 getConstraintOfType
    pub fn get_constraint_of_type(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return self.get_constraint_of_type_parameter(t);
        } else if flags.intersects(TypeFlags::INDEXED_ACCESS) {
            return self.get_constraint_of_indexed_access(t);
        } else if flags.intersects(TypeFlags::CONDITIONAL) {
            return self.get_constraint_of_conditional_type(t);
        }
        self.get_base_constraint_of_type(t)
    }

    // Go: checker/checker.go:17468 getConstraintOfTypeParameter
    pub fn get_constraint_of_type_parameter(&mut self, type_parameter: TypeId) -> TypeId {
        if self.has_non_circular_base_constraint(type_parameter) {
            return self.get_constraint_from_type_parameter(type_parameter);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:17475 hasNonCircularBaseConstraint
    pub fn has_non_circular_base_constraint(&mut self, t: TypeId) -> bool {
        self.get_resolved_base_constraint(t, &[]) != self.circular_constraint_type
    }

    // This is a worker function. Use getConstraintOfTypeParameter which guards against circular constraints
    // Go: checker/checker.go:17480 getConstraintFromTypeParameter
    pub fn get_constraint_from_type_parameter(&mut self, t: TypeId) -> TypeId {
        if !self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return TypeId::NIL;
        }

        if self.ty(t).as_type_parameter().constraint.is_nil() {
            let mut constraint: TypeId;
            let tp_target = self.ty(t).as_type_parameter().target;
            let tp_mapper = self.ty(t).as_type_parameter().mapper;
            if tp_target.is_some() {
                let target_constraint = self.get_constraint_of_type_parameter(tp_target);
                constraint = self.instantiate_type(target_constraint, tp_mapper);
            } else {
                let constraint_declaration = self.get_constraint_declaration(t);
                if constraint_declaration.is_some() {
                    constraint = self.get_type_from_type_node(constraint_declaration);
                    if self.ty(constraint).flags.intersects(TypeFlags::ANY)
                        && !self.is_error_type(constraint)
                    {
                        // use stringNumberSymbolType as the base constraint for mapped type key constraints (unknown isn;t assignable to that, but `any` was),
                        // use unknown otherwise
                        if is_mapped_type_node(
                            self.ast,
                            constraint_declaration.parent(self.ast).parent(self.ast),
                        ) {
                            constraint = self.string_number_symbol_type;
                        } else {
                            constraint = self.unknown_type;
                        }
                    }
                } else {
                    constraint = self.get_inferred_type_parameter_constraint(t, false);
                }
            }
            if constraint.is_nil() {
                constraint = self.no_constraint_type;
            }
            self.ty_mut(t).as_type_parameter_mut().constraint = constraint;
        }
        let constraint = self.ty(t).as_type_parameter().constraint;
        if constraint != self.no_constraint_type {
            return constraint;
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:17518 getConstraintOrUnknownFromTypeParameter
    pub fn get_constraint_or_unknown_from_type_parameter(&mut self, t: TypeId) -> TypeId {
        let result = self.get_constraint_from_type_parameter(t);
        if result.is_some() {
            result
        } else {
            self.unknown_type
        }
    }

    // Go: checker/checker.go:17523 getInferredTypeParameterConstraint
    pub fn get_inferred_type_parameter_constraint(
        &mut self,
        t: TypeId,
        omit_type_references: bool,
    ) -> TypeId {
        let mut inferences: Vec<TypeId> = Vec::new();
        let t_symbol = self.ty(t).symbol;
        if t_symbol.is_some() && !self.sym(t_symbol).declarations.is_empty() {
            let declarations = self.sym(t_symbol).declarations.clone();
            for &declaration in declarations.iter() {
                if is_infer_type_node(self.ast, declaration.parent(self.ast)) {
                    // When an 'infer T' declaration is immediately contained in a type reference node
                    // (such as 'Foo<infer T>'), T's constraint is inferred from the constraint of the
                    // corresponding type parameter in 'Foo'. When multiple 'infer T' declarations are
                    // present, we form an intersection of the inferred constraint types.
                    let mut child = declaration.parent(self.ast);
                    let mut parent = child.parent(self.ast);
                    while parent.is_some() && is_parenthesized_type_node(self.ast, parent) {
                        child = parent;
                        parent = child.parent(self.ast);
                    }
                    if is_type_reference_node(self.ast, parent) && !omit_type_references {
                        let type_parameters =
                            self.get_type_parameters_for_type_reference_or_import(parent);
                        if !type_parameters.is_empty() {
                            let index = parent
                                .type_arguments(self.ast)
                                .iter()
                                .position(|n| n == child);
                            if let Some(index) = index {
                                if index < type_parameters.len() {
                                    let declared_constraint = self
                                        .get_constraint_of_type_parameter(type_parameters[index]);
                                    if declared_constraint.is_some() {
                                        // Type parameter constraints can reference other type parameters so
                                        // constraints need to be instantiated. If instantiation produces the
                                        // type parameter itself, we discard that inference. For example, in
                                        //   type Foo<T extends string, U extends T> = [T, U];
                                        //   type Bar<T> = T extends Foo<infer X, infer X> ? Foo<X, X> : T;
                                        // the instantiated constraint for U is X, so we discard that inference.
                                        let shared_type_parameters: Rc<Vec<TypeId>> =
                                            Rc::new(type_parameters.clone());
                                        let targets: Vec<DeferredTypeFn> = (0..type_parameters
                                            .len())
                                            .map(|index| {
                                                let type_parameters =
                                                    Rc::clone(&shared_type_parameters);
                                                let f: DeferredTypeFn =
                                                    Rc::new(move |c: &mut Checker| {
                                                        c.get_effective_type_argument_at_index(
                                                            parent,
                                                            &type_parameters,
                                                            index as i32,
                                                        )
                                                    });
                                                f
                                            })
                                            .collect();
                                        let mapper = self
                                            .new_deferred_type_mapper(&type_parameters, targets);
                                        let constraint =
                                            self.instantiate_type(declared_constraint, mapper);
                                        if constraint != t {
                                            inferences.push(constraint);
                                        }
                                    }
                                }
                            }
                        }
                    } else if is_parameter_declaration(self.ast, parent)
                        && parent.dot_dot_dot_token(self.ast).is_some()
                        || is_rest_type_node(self.ast, parent)
                        || is_named_tuple_member(self.ast, parent)
                            && parent.dot_dot_dot_token(self.ast).is_some()
                    {
                        let unknown_type = self.unknown_type;
                        let array_type = self.create_array_type(unknown_type);
                        inferences.push(array_type);
                    } else if is_template_literal_type_span(self.ast, parent) {
                        inferences.push(self.string_type);
                    } else if is_type_parameter_declaration(self.ast, parent)
                        && is_mapped_type_node(self.ast, parent.parent(self.ast))
                    {
                        inferences.push(self.string_number_symbol_type);
                    } else if is_mapped_type_node(self.ast, parent)
                        && parent.type_(self.ast).is_some()
                        && skip_parentheses(self.ast, parent.type_(self.ast))
                            == declaration.parent(self.ast)
                        && is_conditional_type_node(self.ast, parent.parent(self.ast))
                        && parent.parent(self.ast).extends_type(self.ast) == parent
                        && is_mapped_type_node(
                            self.ast,
                            parent.parent(self.ast).check_type(self.ast),
                        )
                        && parent
                            .parent(self.ast)
                            .check_type(self.ast)
                            .type_(self.ast)
                            .is_some()
                    {
                        let check_mapped_type = parent.parent(self.ast).check_type(self.ast);
                        let node_type =
                            self.get_type_from_type_node(check_mapped_type.type_(self.ast));
                        let check_mapped_type_parameter =
                            check_mapped_type.type_parameter(self.ast);
                        let tp_symbol = self.get_symbol_of_declaration(check_mapped_type_parameter);
                        let source = self.get_declared_type_of_type_parameter(tp_symbol);
                        let target = if check_mapped_type_parameter.constraint(self.ast).is_some() {
                            self.get_type_from_type_node(
                                check_mapped_type_parameter.constraint(self.ast),
                            )
                        } else {
                            self.string_number_symbol_type
                        };
                        let mapper = self.new_simple_type_mapper(source, target);
                        let instantiated = self.instantiate_type(node_type, mapper);
                        inferences.push(instantiated);
                    }
                }
            }
        }
        if !inferences.is_empty() {
            return self.get_intersection_type(&inferences);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:17596 getTypeParametersForTypeReferenceOrImport
    pub fn get_type_parameters_for_type_reference_or_import(&mut self, node: Node) -> Vec<TypeId> {
        let t = self.get_type_from_type_node(node);
        if !self.is_error_type(t) {
            let symbol = self.get_resolved_symbol_or_nil(node);
            if symbol.is_some() {
                return self.get_type_parameters_for_type_and_symbol(t, symbol);
            }
        }
        Vec::new()
    }

    // Go: checker/checker.go:17607 getTypeParametersForTypeAndSymbol
    pub fn get_type_parameters_for_type_and_symbol(
        &mut self,
        t: TypeId,
        symbol: SymbolId,
    ) -> Vec<TypeId> {
        if !self.is_error_type(t) {
            if self.sym(symbol).flags.intersects(SymbolFlags::TYPE_ALIAS) {
                let type_parameters = self.type_alias_links.get(symbol).type_parameters.clone();
                if !type_parameters.is_empty() {
                    return type_parameters;
                }
            }
            if self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE) {
                let target = self.ty(t).target();
                return self
                    .ty(target)
                    .as_interface_type()
                    .local_type_parameters()
                    .to_vec();
            }
        }
        Vec::new()
    }

    // Go: checker/checker.go:17621 getEffectiveTypeArgumentAtIndex
    pub fn get_effective_type_argument_at_index(
        &mut self,
        node: Node,
        type_parameters: &[TypeId],
        index: i32,
    ) -> TypeId {
        let type_arguments = node.type_arguments(self.ast);
        if (index as usize) < type_arguments.len() {
            return self.get_type_from_type_node(type_arguments.get(index as usize));
        }
        self.get_effective_type_arguments(node, type_parameters)[index as usize]
    }

    // Go: checker/checker.go:17629 getConstraintOfIndexedAccess
    pub fn get_constraint_of_indexed_access(&mut self, t: TypeId) -> TypeId {
        if self.has_non_circular_base_constraint(t) {
            return self.get_constraint_from_indexed_access(t);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:17636 getConstraintFromIndexedAccess
    pub fn get_constraint_from_indexed_access(&mut self, t: TypeId) -> TypeId {
        let (object_type, index_type, access_flags) = {
            let d = self.ty(t).as_indexed_access_type();
            (d.object_type, d.index_type, d.access_flags)
        };
        if self.is_mapped_type_generic_indexed_access(t) {
            // For indexed access types of the form { [P in K]: E }[X], where K is non-generic and X is generic,
            // we substitute an instantiation of E where P is replaced with X.
            return self.substitute_indexed_mapped_type(object_type, index_type);
        }
        let index_constraint = self.get_simplified_type_or_constraint(index_type);
        if index_constraint.is_some() && index_constraint != index_type {
            let indexed_access = self.get_indexed_access_type_or_undefined(
                object_type,
                index_constraint,
                access_flags,
                Node::NIL,
                None,
            );
            if indexed_access.is_some() {
                return indexed_access;
            }
        }
        let object_constraint = self.get_simplified_type_or_constraint(object_type);
        if object_constraint.is_some() && object_constraint != object_type {
            return self.get_indexed_access_type_or_undefined(
                object_constraint,
                index_type,
                access_flags,
                Node::NIL,
                None,
            );
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:17657 getConstraintOfConditionalType
    pub fn get_constraint_of_conditional_type(&mut self, t: TypeId) -> TypeId {
        if self.has_non_circular_base_constraint(t) {
            return self.get_constraint_from_conditional_type(t);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:17664 getConstraintFromConditionalType
    pub fn get_constraint_from_conditional_type(&mut self, t: TypeId) -> TypeId {
        let constraint = self.get_constraint_of_distributive_conditional_type(t);
        if constraint.is_some() {
            return constraint;
        }
        self.get_default_constraint_of_conditional_type(t)
    }

    // Go: checker/checker.go:17672 getDefaultConstraintOfConditionalType
    pub fn get_default_constraint_of_conditional_type(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .as_conditional_type()
            .resolved_default_constraint
            .is_nil()
        {
            // An `any` branch of a conditional type would normally be viral - specifically, without special handling here,
            // a conditional type with a single branch of type `any` would be assignable to anything, since it's constraint would simplify to
            // just `any`. This result is _usually_ unwanted - so instead here we elide an `any` branch from the constraint type,
            // in effect treating `any` like `never` rather than `unknown` in this location.
            let true_constraint = self.get_inferred_true_type_from_conditional_type(t);
            let false_constraint = self.get_false_type_from_conditional_type(t);
            let resolved = if self.is_type_any(true_constraint) {
                false_constraint
            } else if self.is_type_any(false_constraint) {
                true_constraint
            } else {
                self.get_union_type(&[true_constraint, false_constraint])
            };
            // constvar1: the computation can write the field first.
            let old = self.ty(t).as_conditional_type().resolved_default_constraint;
            self.const_type_variable_memo
                .overwrite(old.is_some() && old != resolved);
            self.ty_mut(t)
                .as_conditional_type_mut()
                .resolved_default_constraint = resolved;
        }
        self.ty(t).as_conditional_type().resolved_default_constraint
    }

    // Go: checker/checker.go:17693 getConstraintOfDistributiveConditionalType
    pub fn get_constraint_of_distributive_conditional_type(&mut self, t: TypeId) -> TypeId {
        if self
            .ty(t)
            .as_conditional_type()
            .resolved_constraint_of_distributive
            .is_nil()
        {
            // Check if we have a conditional type of the form 'T extends U ? X : Y', where T is a constrained
            // type parameter. If so, create an instantiation of the conditional type where T is replaced
            // with its constraint. We do this because if the constraint is a union type it will be distributed
            // over the conditional type and possibly reduced. For example, 'T extends undefined ? never : T'
            // removes 'undefined' from T.
            // We skip returning a distributive constraint for a restrictive instantiation of a conditional type
            // as the constraint for all type params (check type included) have been replace with `unknown`, which
            // is going to produce even more false positive/negative results than the distribute constraint already does.
            // Please note: the distributive constraint is a kludge for emulating what a negated type could to do filter
            // a union - once negated types exist and are applied to the conditional false branch, this "constraint"
            // likely doesn't need to exist.
            let (is_distributive, root_check_type, check_type, d_mapper) = {
                let d = self.ty(t).as_conditional_type();
                let root = d.root.borrow();
                (
                    root.is_distributive,
                    root.check_type,
                    d.check_type,
                    d.mapper,
                )
            };
            let t_id = t;
            let cached = self
                .cached_types
                .get(&CachedTypeKey {
                    kind: CachedTypeKind::RESTRICTIVE_INSTANTIATION,
                    type_id: t_id,
                })
                .copied()
                .unwrap_or_default();
            if is_distributive && cached != t {
                let mut constraint = self.get_simplified_type(check_type, false /*writing*/);
                if constraint == check_type {
                    constraint = self.get_constraint_of_type(constraint);
                }
                if constraint.is_some() && constraint != check_type {
                    let mapper = self.prepend_type_mapping(root_check_type, constraint, d_mapper);
                    let instantiated = self.get_conditional_type_instantiation(
                        t, mapper, true, /*forConstraint*/
                        None,
                    );
                    if !self.ty(instantiated).flags.intersects(TypeFlags::NEVER) {
                        // constvar1: the instantiation can write the field first.
                        let old = self
                            .ty(t)
                            .as_conditional_type()
                            .resolved_constraint_of_distributive;
                        self.const_type_variable_memo
                            .overwrite(old.is_some() && old != instantiated);
                        self.ty_mut(t)
                            .as_conditional_type_mut()
                            .resolved_constraint_of_distributive = instantiated;
                        return instantiated;
                    }
                }
            }
            let no_constraint_type = self.no_constraint_type;
            let old = self
                .ty(t)
                .as_conditional_type()
                .resolved_constraint_of_distributive;
            self.const_type_variable_memo
                .overwrite(old.is_some() && old != no_constraint_type);
            self.ty_mut(t)
                .as_conditional_type_mut()
                .resolved_constraint_of_distributive = no_constraint_type;
        }
        let resolved = self
            .ty(t)
            .as_conditional_type()
            .resolved_constraint_of_distributive;
        if resolved != self.no_constraint_type {
            return resolved;
        }
        TypeId::NIL
    }
}

/// The flags of the types whose base constraint Go
/// `getBaseConstraintOfType` resolves (with generic tuple types).
const BASE_CONSTRAINT_FLAGS: TypeFlags = TypeFlags::INSTANTIABLE_NON_PRIMITIVE
    .union(TypeFlags::UNION_OR_INTERSECTION)
    .union(TypeFlags::TEMPLATE_LITERAL)
    .union(TypeFlags::STRING_MAPPING)
    .union(TypeFlags::INDEX);

impl<'a> Checker<'a> {
    // Go: checker/checker.go:28033 getBaseConstraintOrType
    pub fn get_base_constraint_or_type(&mut self, t: TypeId) -> TypeId {
        let constraint = self.get_base_constraint_of_type(t);
        if constraint.is_some() {
            return constraint;
        }
        t
    }

    // Go: checker/checker.go:28041 getBaseConstraintOfType
    // PERF: chkfacts1. Inline: a resolved constraint is read here, as Go
    // `getResolvedBaseConstraint` returns it first, with no call (and for an
    // intersection with no `as_constrained_type` dispatch). The rest is
    // `get_base_constraint_of_type_slow`.
    #[inline]
    pub fn get_base_constraint_of_type(&mut self, t: TypeId) -> TypeId {
        let ty = self.ty(t);
        if ty.flags.intersects(BASE_CONSTRAINT_FLAGS) {
            let resolved = match &ty.data {
                TypeData::Intersection(d) => {
                    d.union_or_intersection
                        .structured
                        .constrained
                        .resolved_base_constraint
                }
                data => data
                    .as_constrained_type()
                    .map_or(TypeId::NIL, |c| c.resolved_base_constraint),
            };
            if resolved.is_some() {
                if resolved != self.no_constraint_type && resolved != self.circular_constraint_type
                {
                    return resolved;
                }
                return TypeId::NIL;
            }
        }
        self.get_base_constraint_of_type_slow(t)
    }

    /// `get_base_constraint_of_type` when no constraint is resolved yet.
    #[inline(never)]
    fn get_base_constraint_of_type_slow(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).flags.intersects(BASE_CONSTRAINT_FLAGS) || self.is_generic_tuple_type(t) {
            let constraint = self.get_resolved_base_constraint(t, &[]);
            if constraint != self.no_constraint_type && constraint != self.circular_constraint_type
            {
                return constraint;
            }
            return TypeId::NIL;
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:28052 getResolvedBaseConstraint
    pub fn get_resolved_base_constraint(&mut self, t: TypeId, stack: &[RecursionId]) -> TypeId {
        let ast = self.ast;
        let Some(constrained) = self.ty(t).data.as_constrained_type() else {
            return t;
        };
        if constrained.resolved_base_constraint.is_some() {
            return constrained.resolved_base_constraint;
        }
        if !self.push_type_resolution(
            TypeSystemEntity::Type(t),
            TypeSystemPropertyName::RESOLVED_BASE_CONSTRAINT,
        ) {
            return self.circular_constraint_type;
        }
        let mut constraint = TypeId::NIL;
        // We always explore at least 10 levels of nested constraints. Thereafter, we continue to explore
        // up to 50 levels of nested constraints provided there are no "deeply nested" types on the stack
        // (i.e. no types for which five instantiations have been recorded on the stack). If we reach 50
        // levels of nesting, we are presumably exploring a repeating pattern with a long cycle that hasn't
        // yet triggered the deeply nested limiter. We have no test cases that actually get to 50 levels of
        // nesting, so it is effectively just a safety stop.
        let identity = self.get_recursion_identity(t);
        if stack.len() < 10 || stack.len() < 50 && !stack.contains(&identity) {
            let simplified = self.get_simplified_type(t, false /*writing*/);
            // PERF: the stack is at most 50 deep and usually short, so it
            // lives inline on the call stack instead of in a new heap `Vec`.
            let mut new_stack: SmallVec<[RecursionId; 16]> =
                SmallVec::with_capacity(stack.len() + 1);
            new_stack.extend_from_slice(stack);
            new_stack.push(identity);
            constraint = self.compute_base_constraint(simplified, &new_stack);
        }
        if !self.pop_type_resolution() {
            if self.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
                let error_node = self.get_constraint_declaration(t);
                if error_node.is_some() {
                    let type_string = self.type_to_string_exported(t);
                    let current_node = self.current_node;
                    let add_related = current_node.is_some()
                        && !is_node_descendant_of(ast, error_node, current_node)
                        && !is_node_descendant_of(ast, current_node, error_node);
                    // Inlined `c.error`, so the related info goes on the stored
                    // diagnostic (#4825: it can be an equal one added before).
                    // When it is discarded, Go changes a diagnostic that is not
                    // stored, so nothing is done.
                    let diagnostic = new_diagnostic_for_node(
                        ast,
                        error_node,
                        diag::Type_parameter_0_has_a_circular_constraint,
                        args![type_string],
                    );
                    if let Some(diagnostic) = self.add_diagnostic(diagnostic)
                        && add_related
                    {
                        diagnostic.add_related_info(Some(new_diagnostic_for_node(
                            ast,
                            current_node,
                            diag::Circularity_originates_in_type_at_this_location,
                            args![],
                        )));
                    }
                }
            }
            constraint = self.circular_constraint_type;
        }
        if constraint.is_nil() {
            constraint = self.no_constraint_type;
        }
        let constrained = self.ty_mut(t).as_constrained_type_mut();
        if constrained.resolved_base_constraint.is_nil() {
            constrained.resolved_base_constraint = constraint;
        }
        constraint
    }

    // Go: checker/checker.go:28095 computeBaseConstraint
    pub fn compute_base_constraint(&mut self, t: TypeId, stack: &[RecursionId]) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            let constraint = self.get_constraint_from_type_parameter(t);
            if self.ty(t).as_type_parameter().is_this_type {
                return constraint;
            }
            return self.get_next_base_constraint(constraint, stack);
        } else if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            let types = self.ty(t).types_list();
            let mut constraints: Vec<TypeId> = Vec::with_capacity(types.len());
            let mut different = false;
            for &s in &types {
                let constraint = self.get_next_base_constraint(s, stack);
                if constraint.is_some() {
                    if constraint != s {
                        different = true;
                    }
                    constraints.push(constraint);
                } else {
                    different = true;
                }
            }
            if !different {
                return t;
            }
            if flags.intersects(TypeFlags::UNION) && constraints.len() == types.len() {
                return self.get_union_type(&constraints);
            } else if flags.intersects(TypeFlags::INTERSECTION) && !constraints.is_empty() {
                return self.get_intersection_type(&constraints);
            }
            return TypeId::NIL;
        } else if flags.intersects(TypeFlags::INDEX) {
            let target = self.ty(t).as_index_type().target;
            if self.is_generic_mapped_type(target) {
                let mapped_type = target;
                if self.get_name_type_from_mapped_type(mapped_type).is_some()
                    && !self.is_mapped_type_with_keyof_constraint_declaration(mapped_type)
                {
                    let index_type =
                        self.get_index_type_for_mapped_type(mapped_type, IndexFlags::NONE);
                    return self.get_next_base_constraint(index_type, stack);
                }
            }
            return self.string_number_symbol_type;
        } else if flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            let types = self.ty(t).types_list();
            let mut constraints: Vec<TypeId> = Vec::with_capacity(types.len());
            for &s in &types {
                let constraint = self.get_next_base_constraint(s, stack);
                if constraint.is_some() {
                    constraints.push(constraint);
                }
            }
            if constraints.len() == types.len() {
                let texts = self.ty(t).as_template_literal_type().texts.clone();
                return self.get_template_literal_type(&texts, &constraints);
            }
            return self.string_type;
        } else if flags.intersects(TypeFlags::STRING_MAPPING) {
            let target = self.ty(t).target();
            let constraint = self.get_next_base_constraint(target, stack);
            if constraint.is_some() && constraint != target {
                let symbol = self.ty(t).symbol;
                return self.get_string_mapping_type(symbol, constraint);
            }
            return self.string_type;
        } else if flags.intersects(TypeFlags::INDEXED_ACCESS) {
            let object_type = self.ty(t).as_indexed_access_type().object_type;
            let index_type = self.ty(t).as_indexed_access_type().index_type;
            if self.is_mapped_type_generic_indexed_access(t) {
                // For indexed access types of the form { [P in K]: E }[X], where K is non-generic and X is generic,
                // we substitute an instantiation of E where P is replaced with X.
                let substituted = self.substitute_indexed_mapped_type(object_type, index_type);
                return self.get_next_base_constraint(substituted, stack);
            }
            let base_object_type = self.get_next_base_constraint(object_type, stack);
            let base_index_type = self.get_next_base_constraint(index_type, stack);
            if base_object_type.is_nil() || base_index_type.is_nil() {
                return TypeId::NIL;
            }
            let access_flags = self.ty(t).as_indexed_access_type().access_flags;
            let indexed = self.get_indexed_access_type_or_undefined(
                base_object_type,
                base_index_type,
                access_flags,
                Node::NIL,
                None,
            );
            return self.get_next_base_constraint(indexed, stack);
        } else if flags.intersects(TypeFlags::CONDITIONAL) {
            if self.conditional_constraint_depth >= 100 {
                return TypeId::NIL;
            }
            self.conditional_constraint_depth += 1;
            let constraint = self.get_constraint_from_conditional_type(t);
            self.conditional_constraint_depth -= 1;
            return self.get_next_base_constraint(constraint, stack);
        } else if flags.intersects(TypeFlags::SUBSTITUTION) {
            let intersection = self.get_substitution_intersection(t);
            return self.get_next_base_constraint(intersection, stack);
        } else if self.is_generic_tuple_type(t) {
            // We substitute constraints for variadic elements only when the constraints are array types or
            // non-variadic tuple types as we want to avoid further (possibly unbounded) recursion.
            let element_types = self.get_element_types(t);
            let element_infos = self.target_tuple_type(t).element_infos.clone();
            let readonly = self.target_tuple_type(t).readonly;
            let mut new_elements: Vec<TypeId> = Vec::with_capacity(element_types.len());
            for (i, &v) in element_types.iter().enumerate() {
                let mut new_element = v;
                if self.ty(v).flags.intersects(TypeFlags::TYPE_PARAMETER)
                    && element_infos[i].flags.intersects(ElementFlags::VARIADIC)
                {
                    let constraint = self.get_next_base_constraint(v, stack);
                    if constraint.is_some()
                        && constraint != v
                        && self.every_type(constraint, &mut |c: &mut Checker, n: TypeId| {
                            c.is_array_or_tuple_type(n) && !c.is_generic_tuple_type(n)
                        })
                    {
                        new_element = constraint;
                    }
                }
                new_elements.push(new_element);
            }
            return self.create_tuple_type_ex(&new_elements, &element_infos, readonly);
        }
        t
    }

    // Go: checker/checker.go:28198 getNextBaseConstraint
    pub fn get_next_base_constraint(&mut self, t: TypeId, stack: &[RecursionId]) -> TypeId {
        if t.is_nil() {
            return TypeId::NIL;
        }
        let constraint = self.get_resolved_base_constraint(t, stack);
        if constraint == self.no_constraint_type || constraint == self.circular_constraint_type {
            return TypeId::NIL;
        }
        constraint
    }

    // Go: checker/checker.go:29756 getConstraintDeclaration
    pub fn get_constraint_declaration(&self, t: TypeId) -> Node {
        let symbol = self.ty(t).symbol;
        if symbol.is_some() {
            for &d in &self.sym(symbol).declarations {
                if is_type_parameter_declaration(self.ast, d) {
                    let constraint = d.constraint(self.ast);
                    if constraint.is_some() {
                        return constraint;
                    }
                }
            }
        }
        Node::NIL
    }

    // Go: checker/relater.go:2316 getEffectiveConstraintOfIntersection
    pub fn get_effective_constraint_of_intersection(
        &mut self,
        types: &[TypeId],
        target_is_union: bool,
    ) -> TypeId {
        let mut constraints: Vec<TypeId> = Vec::new();
        let mut has_disjoint_domain_type = false;
        for &t in types {
            if self.ty(t).flags.intersects(TypeFlags::INSTANTIABLE) {
                // We keep following constraints as long as we have an instantiable type that is known
                // not to be circular or infinite (hence we stop on index access types).
                let mut constraint = self.get_constraint_of_type(t);
                while constraint.is_some()
                    && self.ty(constraint).flags.intersects(
                        TypeFlags::TYPE_PARAMETER | TypeFlags::INDEX | TypeFlags::CONDITIONAL,
                    )
                {
                    constraint = self.get_constraint_of_type(constraint);
                }
                if constraint.is_some() {
                    constraints.push(constraint);
                    if target_is_union {
                        constraints.push(t);
                    }
                }
            } else if self.ty(t).flags.intersects(TypeFlags::DISJOINT_DOMAINS)
                || self.is_empty_anonymous_object_type(t)
            {
                has_disjoint_domain_type = true;
            }
        }
        // If the target is a union type or if we are intersecting with types belonging to one of the
        // disjoint domains, we may end up producing a constraint that hasn't been examined before.
        // PORT: Go `constraints != nil`; constraints are only ever appended, so non-nil is non-empty.
        if !constraints.is_empty() && (target_is_union || has_disjoint_domain_type) {
            if has_disjoint_domain_type {
                // We add any types belong to one of the disjoint domains because they might cause the final
                // intersection operation to reduce the union constraints.
                for &t in types {
                    if self.ty(t).flags.intersects(TypeFlags::DISJOINT_DOMAINS)
                        || self.is_empty_anonymous_object_type(t)
                    {
                        constraints.push(t);
                    }
                }
            }
            // The source types were normalized; ensure the result is normalized too.
            let intersection = self.get_intersection_type_ex(
                &constraints,
                IntersectionFlags::NO_CONSTRAINT_REDUCTION,
                None,
            );
            return self.get_normalized_type(intersection, false /*writing*/);
        }
        TypeId::NIL
    }
}
