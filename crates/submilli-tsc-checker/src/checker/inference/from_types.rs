//! The walk from a source type to a target type (`infer_from_types`), with its
//! visited map and recursion stack.

use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/inference.go:56 inferTypes
    pub fn infer_types(
        &mut self,
        inferences: InferenceContextId,
        original_source: TypeId,
        original_target: TypeId,
        priority: InferencePriority,
        contravariant: bool,
    ) {
        let n = self.get_inference_state();
        {
            let mut state = n.borrow_mut();
            let s = &mut *state;
            s.inferences = inferences;
            s.original_source = original_source;
            s.original_target = original_target;
            s.priority = priority;
            s.inference_priority = InferencePriority::MAX_VALUE;
            s.contravariant = contravariant;
            self.infer_from_types(s, original_source, original_target);
        }
        self.put_inference_state(n);
    }

    // Go: checker/inference.go:68 inferFromTypes
    pub fn infer_from_types(&mut self, n: &mut InferenceState, source: TypeId, target: TypeId) {
        // SUBMILLI INTERVENTION (O-130): the inference is charged within a
        // charged loop analysis (`charge_relation_step`, row
        // `loop-incomplete-narrowing`); Go: checker/inference.go:inferFromTypes
        self.charge_relation_step();
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return;
        }
        let mut source = source;
        let mut target = target;
        if !self.could_contain_type_variables(target) || self.is_no_infer_type(target) {
            return;
        }
        if source == self.wildcard_type || source == self.blocked_string_type {
            // We are inferring from an 'any' type. We want to infer this type for every type parameter
            // referenced in the target type, so we record it as the propagation type and infer from the
            // target to itself. Then, as we find candidates we substitute the propagation type.
            let save_propagation_type = n.propagation_type;
            n.propagation_type = source;
            self.infer_from_types(n, target, target);
            n.propagation_type = save_propagation_type;
            return;
        }
        // PORT: the aliases are compared by reference and cloned only when
        // they name the same symbol.
        let same_alias = matches!(
            (&self.ty(source).alias, &self.ty(target).alias),
            (Some(sa), Some(ta)) if sa.symbol == ta.symbol
        );
        if same_alias {
            let (sa_empty, ta_empty) = (
                self.ty(source)
                    .alias
                    .as_ref()
                    .unwrap()
                    .type_arguments
                    .is_empty(),
                self.ty(target)
                    .alias
                    .as_ref()
                    .unwrap()
                    .type_arguments
                    .is_empty(),
            );
            if !sa_empty || !ta_empty {
                // ts#64553 (Go N' inference.go:84)
                self.invoke_once(n, source, target, Checker::infer_from_alias_type_arguments);
            }
            // And if there weren't any type arguments, there's no reason to run inference as the types must be the same.
            return;
        }
        if source == target
            && self
                .ty(source)
                .flags
                .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            // When source and target are the same union or intersection type, just relate each constituent
            // type to itself.
            for i in 0..self.ty(source).types().len() {
                let t = self.type_at(source, i);
                self.infer_from_types(n, t, t);
            }
            return;
        }
        // SUBMILLI INTERVENTION (D-1646): nothing is inferred from what a key
        // read of the value of `Object.assign` adds to TypeScript's type to
        // itself, where it names no type parameter of the inference:
        // TypeScript, which has none of it there, asks for no type of the
        // functions that it holds (`is_apart_from_inference`, row
        // `object-assign-record-source`, O-596); Go:
        // checker/inference.go:inferFromTypes
        if source == target && self.is_apart_from_inference(source, n.inferences) {
            return;
        }
        if self.ty(target).flags.intersects(TypeFlags::UNION) {
            // PORT: a single source is read from a stack array, not a new list.
            let (source_list, single);
            let source_types: &[TypeId] = if self.ty(source).flags.intersects(TypeFlags::UNION) {
                source_list = self.ty(source).types_list();
                &source_list
            } else {
                single = [source];
                &single
            };
            // First, infer between identically matching source and target constituents and remove the
            // matching types.
            // PORT: perf. The shared list copies no elements.
            let target_types = self.ty(target).types_list();
            let (temp_sources, temp_targets) = self.infer_from_matching_types(
                n,
                source_types,
                &target_types,
                &mut |c: &mut Checker, s: TypeId, t: TypeId| c.is_type_or_base_identical_to(s, t),
                false, /*sort*/
            );
            // Next, infer between closely matching source and target constituents and remove
            // the matching types. Types closely match when they are instantiations of the same
            // object type or instantiations of the same type alias.
            let (sources, targets) = self.infer_from_matching_types(
                n,
                &temp_sources,
                &temp_targets,
                &mut |c: &mut Checker, s: TypeId, t: TypeId| c.is_type_closely_matched_by(s, t),
                true, /*sort*/
            );
            if targets.is_empty() {
                return;
            }
            target = self.get_union_type(&targets);
            if sources.is_empty() {
                // All source constituents have been matched and there is nothing further to infer from.
                // However, simply making no inferences is undesirable because it could ultimately mean
                // inferring a type parameter constraint. Instead, make a lower priority inference from
                // the full source to whatever remains in the target. For example, when inferring from
                // string to 'string | T', make a lower priority inference of string for T.
                self.infer_with_priority(n, source, target, InferencePriority::NAKED_TYPE_VARIABLE);
                return;
            }
            source = self.get_union_type(&sources);
        } else if self.ty(target).flags.intersects(TypeFlags::INTERSECTION)
            && !(0..self.ty(target).types().len())
                .all(|i| self.is_non_generic_object_type(self.type_at(target, i)))
        {
            // We reduce intersection types unless they're simple combinations of object types. For example,
            // when inferring from 'string[] & { extra: any }' to 'string[] & T' we want to remove string[] and
            // infer { extra: any } for T. But when inferring to 'string[] & Iterable<T>' we want to keep the
            // string[] on the source side and infer string for T.
            if !self.ty(source).flags.intersects(TypeFlags::UNION) {
                // SUBMILLI INTERVENTION (D-1486): the part by which a key
                // reads the value of `Object.assign` is not what is left over
                // for a type parameter of the target (`type_without_mark`);
                // Go: checker/inference.go:inferFromTypes.
                source = self.type_without_mark(source);
                let (source_list, single);
                let source_types: &[TypeId] =
                    if self.ty(source).flags.intersects(TypeFlags::INTERSECTION) {
                        source_list = self.ty(source).types_list();
                        &source_list
                    } else {
                        single = [source];
                        &single
                    };
                // Infer between identically matching source and target constituents and remove the matching types.
                let target_types = self.ty(target).types_list();
                let (sources, targets) = self.infer_from_matching_types(
                    n,
                    source_types,
                    &target_types,
                    &mut |c: &mut Checker, s: TypeId, t: TypeId| c.is_type_identical_to(s, t),
                    false, /*sort*/
                );
                if sources.is_empty() || targets.is_empty() {
                    return;
                }
                source = self.get_intersection_type(&sources);
                target = self.get_intersection_type(&targets);
            }
        }
        if self
            .ty(target)
            .flags
            .intersects(TypeFlags::INDEXED_ACCESS | TypeFlags::SUBSTITUTION)
        {
            if self.is_no_infer_type(target) {
                return;
            }
            target = self.get_actual_type_variable(target);
        }
        if self.ty(target).flags.intersects(TypeFlags::TYPE_VARIABLE) {
            // Skip inference if the source is "blocked", which is used by the language service to
            // prevent inference on nodes currently being edited.
            if self.is_from_inference_blocked_source(source) {
                return;
            }
            let inference = self.get_inference_info_for_type(n, target);
            if let Some(inference) = inference {
                // If target is a type parameter, make an inference, unless the source type contains
                // a "non-inferrable" type. Types with this flag set are markers used to prevent inference.
                //
                // For example:
                //     - anyFunctionType is a wildcard type that's used to avoid contextually typing functions;
                //       it's internal, so should not be exposed to the user by adding it as a candidate.
                //     - autoType (and autoArrayType) is a special "any" used in control flow; like anyFunctionType,
                //       it's internal and should not be observable.
                //     - silentNeverType is returned by getInferredType when instantiating a generic function for
                //       inference (and a type variable has no mapping).
                //
                // This flag is infectious; if we produce Box<never> (where never is silentNeverType), Box<never> is
                // also non-inferrable.
                //
                // As a special case, also ignore nonInferrableAnyType, which is a special form of the any type
                // used as a stand-in for binding elements when they are being inferred.
                if self
                    .ty(source)
                    .object_flags
                    .intersects(ObjectFlags::NON_INFERRABLE_TYPE)
                    || source == self.non_inferrable_any_type
                {
                    return;
                }
                let ctx = n.inferences;
                if !self.inference_context(ctx).inferences[inference].is_fixed {
                    let propagation_type = n.propagation_type;
                    let candidate = if propagation_type.is_some() {
                        propagation_type
                    } else {
                        source
                    };
                    if candidate == self.blocked_string_type {
                        return;
                    }
                    let (priority, contravariant, bivariant) = {
                        let s = &*n;
                        (s.priority, s.contravariant, s.bivariant)
                    };
                    {
                        let info = &mut self.inference_context_mut(ctx).inferences[inference];
                        if priority < info.priority {
                            info.clear_candidates();
                            info.top_level = true;
                            info.priority = priority;
                        }
                    }
                    if priority == self.inference_context(ctx).inferences[inference].priority {
                        // We make contravariant inferences only if we are in a pure contravariant position,
                        // i.e. only if we have not descended into a bivariant position.
                        if contravariant && !bivariant {
                            if !self.inference_context(ctx).inferences[inference]
                                .contra_candidates()
                                .contains(&candidate)
                            {
                                self.inference_context_mut(ctx).inferences[inference]
                                    .push_candidate(candidate, true /*contra*/);
                                self.clear_cached_inferences(ctx);
                            }
                        } else if !self.inference_context(ctx).inferences[inference]
                            .candidates()
                            .contains(&candidate)
                        {
                            self.inference_context_mut(ctx).inferences[inference]
                                .push_candidate(candidate, false /*contra*/);
                            self.clear_cached_inferences(ctx);
                        }
                    }
                    if !priority.intersects(InferencePriority::RETURN_TYPE)
                        && self.ty(target).flags.intersects(TypeFlags::TYPE_PARAMETER)
                        && self.inference_context(ctx).inferences[inference].top_level
                    {
                        let original_target = n.original_target;
                        if !self.is_type_parameter_at_top_level(original_target, target, 0) {
                            self.inference_context_mut(ctx).inferences[inference].top_level = false;
                            self.clear_cached_inferences(ctx);
                        }
                    }
                }
                {
                    let s = &mut *n;
                    s.inference_priority = std::cmp::min(s.inference_priority, s.priority);
                }
                return;
            }
            // Infer to the simplified version of an indexed access, if possible, to (hopefully) expose more bare type parameters to the inference engine
            let simplified = self.get_simplified_type(target, false /*writing*/);
            if simplified != target {
                self.infer_from_types(n, source, simplified);
            } else if self.ty(target).flags.intersects(TypeFlags::INDEXED_ACCESS) {
                let target_index_type = self.ty(target).as_indexed_access_type().index_type;
                let index_type =
                    self.get_simplified_type(target_index_type, false /*writing*/);
                // Generally simplifications of instantiable indexes are avoided to keep relationship checking correct, however if our target is an access, we can consider
                // that key of that access to be "instantiated", since we're looking to find the infernce goal in any way we can.
                if self
                    .ty(index_type)
                    .flags
                    .intersects(TypeFlags::INSTANTIABLE)
                {
                    let target_object_type = self.ty(target).as_indexed_access_type().object_type;
                    let simplified_object_type =
                        self.get_simplified_type(target_object_type, false /*writing*/);
                    let simplified = self.distribute_index_over_object_type(
                        simplified_object_type,
                        index_type,
                        false, /*writing*/
                    );
                    if simplified.is_some() && simplified != target {
                        self.infer_from_types(n, source, simplified);
                    }
                }
            }
        }
        let source_flags = self.ty(source).flags;
        let target_flags = self.ty(target).flags;
        if self
            .ty(source)
            .object_flags
            .intersects(ObjectFlags::REFERENCE)
            && self
                .ty(target)
                .object_flags
                .intersects(ObjectFlags::REFERENCE)
            && (self.ty(source).as_type_reference().object.target
                == self.ty(target).as_type_reference().object.target
                || self.is_array_type(source) && self.is_array_type(target))
            && !(self.ty(source).as_type_reference().node.is_some()
                && self.ty(target).as_type_reference().node.is_some())
        {
            // If source and target are references to the same generic type, infer from type arguments
            // ts#64553 (Go N' inference.go:230)
            self.invoke_once(
                n,
                source,
                target,
                Checker::infer_from_reference_type_arguments,
            );
        } else if source_flags.intersects(TypeFlags::INDEX)
            && target_flags.intersects(TypeFlags::INDEX)
        {
            let s = self.ty(source).as_index_type().target;
            let t = self.ty(target).as_index_type().target;
            self.infer_from_contravariant_types(n, s, t);
        } else if (self.is_literal_type(source) || source_flags.intersects(TypeFlags::STRING))
            && target_flags.intersects(TypeFlags::INDEX)
        {
            let empty = self.create_empty_object_type_from_string_literal(source);
            let t = self.ty(target).as_index_type().target;
            self.infer_from_contravariant_types_with_priority(
                n,
                empty,
                t,
                InferencePriority::LITERAL_KEYOF,
            );
        } else if source_flags.intersects(TypeFlags::INDEXED_ACCESS)
            && target_flags.intersects(TypeFlags::INDEXED_ACCESS)
        {
            let (s_object, s_index) = {
                let a = self.ty(source).as_indexed_access_type();
                (a.object_type, a.index_type)
            };
            let (t_object, t_index) = {
                let a = self.ty(target).as_indexed_access_type();
                (a.object_type, a.index_type)
            };
            self.infer_from_types(n, s_object, t_object);
            self.infer_from_types(n, s_index, t_index);
        } else if source_flags.intersects(TypeFlags::STRING_MAPPING)
            && target_flags.intersects(TypeFlags::STRING_MAPPING)
        {
            if self.ty(source).symbol == self.ty(target).symbol {
                let s = self.ty(source).as_string_mapping_type().target;
                let t = self.ty(target).as_string_mapping_type().target;
                self.infer_from_types(n, s, t);
            }
        } else if source_flags.intersects(TypeFlags::SUBSTITUTION) {
            let base_type = self.ty(source).as_substitution_type().base_type;
            self.infer_from_types(n, base_type, target);
            // Make substitute inference at a lower priority
            let substitution_intersection = self.get_substitution_intersection(source);
            self.infer_with_priority(
                n,
                substitution_intersection,
                target,
                InferencePriority::SUBSTITUTE_SOURCE,
            );
        } else if target_flags.intersects(TypeFlags::CONDITIONAL) {
            self.invoke_once(n, source, target, Checker::infer_to_conditional_type);
        } else if target_flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            let target_types = self.ty(target).types_list();
            self.infer_to_multiple_types(n, source, &target_types, target_flags);
        } else if source_flags.intersects(TypeFlags::UNION) {
            // Source is a union or intersection type, infer from each constituent type
            for i in 0..self.ty(source).types().len() {
                let source_type = self.type_at(source, i);
                self.infer_from_types(n, source_type, target);
            }
        } else if target_flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            let template_literal = self.ty(target).as_template_literal_type().clone();
            self.infer_to_template_literal_type(n, source, &template_literal);
        } else {
            source = self.get_reduced_type(source);
            if self.is_generic_mapped_type(source) && self.is_generic_mapped_type(target) {
                self.invoke_once(n, source, target, Checker::infer_from_generic_mapped_types);
            }
            let priority = n.priority;
            if !(priority.intersects(InferencePriority::NO_CONSTRAINTS)
                && self
                    .ty(source)
                    .flags
                    .intersects(TypeFlags::INTERSECTION | TypeFlags::INSTANTIABLE))
            {
                let apparent_source = self.get_apparent_type(source);
                // getApparentType can return _any_ type, since an indexed access or conditional may simplify to any other type.
                // If that occurs and it doesn't simplify to an object or intersection, we'll need to restart `inferFromTypes`
                // with the simplified source.
                if apparent_source != source
                    && !self
                        .ty(apparent_source)
                        .flags
                        .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                {
                    self.infer_from_types(n, apparent_source, target);
                    return;
                }
                source = apparent_source;
            }
            if self
                .ty(source)
                .flags
                .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
            {
                self.invoke_once(n, source, target, Checker::infer_from_object_types);
            }
        }
    }

    // Go: checker/inference.go:280 inferFromAliasTypeArguments (Go N', ts#64553)
    pub fn infer_from_alias_type_arguments(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
    ) {
        let sa = self.ty(source).alias.clone().unwrap();
        let ta = self.ty(target).alias.clone().unwrap();
        // Source and target are types originating in the same generic type alias declaration.
        // Simply infer from source type arguments to target type arguments, with defaults applied.
        let params_len = self.type_alias_links.get(sa.symbol).type_parameters.len();
        // PERF: when no argument is missing, Go fillMissingTypeArguments returns its input and
        // getMinTypeArgumentCount only reads declarations, so the
        // argument lists are read in place, without the copies.
        if params_len != 0
            && sa.type_arguments.len() >= params_len
            && ta.type_arguments.len() >= params_len
        {
            let variances = self.get_alias_variances(sa.symbol);
            self.infer_from_type_arguments(n, &sa.type_arguments, &ta.type_arguments, &variances);
            return;
        }
        let params = self.type_alias_links.get(sa.symbol).type_parameters.clone();
        let min_params = self.get_min_type_argument_count(&params);
        let source_types =
            self.fill_missing_type_arguments(&sa.type_arguments, &params, min_params);
        let target_types =
            self.fill_missing_type_arguments(&ta.type_arguments, &params, min_params);
        let variances = self.get_alias_variances(sa.symbol);
        self.infer_from_type_arguments(n, &source_types, &target_types, &variances);
    }

    // Go: checker/inference.go:291 inferFromReferenceTypeArguments (Go N', ts#64553)
    pub fn infer_from_reference_type_arguments(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
    ) {
        let source_type_arguments = self.get_type_arguments(source);
        let target_type_arguments = self.get_type_arguments(target);
        let source_target = self.ty(source).as_type_reference().object.target;
        let variances = self.get_variances(source_target);
        self.infer_from_type_arguments(
            n,
            &source_type_arguments,
            &target_type_arguments,
            &variances,
        );
    }

    // Go: checker/inference.go:295 inferFromTypeArguments
    pub fn infer_from_type_arguments(
        &mut self,
        n: &mut InferenceState,
        source_types: &[TypeId],
        target_types: &[TypeId],
        variances: &[VarianceFlags],
    ) {
        for i in 0..std::cmp::min(source_types.len(), target_types.len()) {
            if i < variances.len()
                && variances[i] & VarianceFlags::VARIANCE_MASK == VarianceFlags::CONTRAVARIANT
            {
                self.infer_from_contravariant_types(n, source_types[i], target_types[i]);
            } else {
                self.infer_from_types(n, source_types[i], target_types[i]);
            }
        }
    }

    // Go: checker/inference.go:305 inferWithPriority
    pub fn infer_with_priority(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
        new_priority: InferencePriority,
    ) {
        let save_priority = n.priority;
        n.priority |= new_priority;
        self.infer_from_types(n, source, target);
        n.priority = save_priority;
    }

    // Go: checker/inference.go:312 inferFromContravariantTypesWithPriority
    pub fn infer_from_contravariant_types_with_priority(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
        new_priority: InferencePriority,
    ) {
        let save_priority = n.priority;
        n.priority |= new_priority;
        self.infer_from_contravariant_types(n, source, target);
        n.priority = save_priority;
    }

    // Go: checker/inference.go:319 inferFromContravariantTypes
    pub fn infer_from_contravariant_types(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
    ) {
        {
            let s = &mut *n;
            s.contravariant = !s.contravariant;
        }
        self.infer_from_types(n, source, target);
        {
            let s = &mut *n;
            s.contravariant = !s.contravariant;
        }
    }

    // Go: checker/inference.go:325 inferFromContravariantTypesIfStrictFunctionTypes
    pub fn infer_from_contravariant_types_if_strict_function_types(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
    ) {
        let priority = n.priority;
        if self.strict_function_types || priority.intersects(InferencePriority::ALWAYS_STRICT) {
            self.infer_from_contravariant_types(n, source, target);
        } else {
            self.infer_from_types(n, source, target);
        }
    }

    // Ensure an inference action is performed only once for the given source and target types.
    // This includes two things:
    // Avoiding inferring between the same pair of source and target types,
    // and avoiding circularly inferring between source and target types.
    // For an example of the last, consider if we are inferring between source type
    // `type Deep<T> = { next: Deep<Deep<T>> }` and target type `type Loop<U> = { next: Loop<U> }`.
    // We would then infer between the types of the `next` property: `Deep<Deep<T>>` = `{ next: Deep<Deep<Deep<T>>> }` and `Loop<U>` = `{ next: Loop<U> }`.
    // We will then infer again between the types of the `next` property:
    // `Deep<Deep<Deep<T>>>` and `Loop<U>`, and so on, such that we would be forever inferring
    // between instantiations of the same types `Deep` and `Loop`.
    // In particular, we would be inferring from increasingly deep instantiations of `Deep` to `Loop`,
    // such that we would go on inferring forever, even though we would never infer
    // between the same pair of types.
    // Go: checker/inference.go:346 invokeOnce
    pub fn invoke_once(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
        action: fn(&mut Checker<'a>, &mut InferenceState, TypeId, TypeId),
    ) {
        // PORT: a type handle equals its Go `id`, so the key needs no type read.
        let key = InferenceKey {
            source,
            target,
            priority: n.priority,
            contravariant: n.contravariant,
            bivariant: n.bivariant,
        };
        // PORT: the insert after a miss finds the probed slots in cache.
        {
            let s = &mut *n;
            if let Some(p) = s.visited.get(&key) {
                s.inference_priority = std::cmp::min(s.inference_priority, p);
                return;
            }
            s.visited.insert(key, InferencePriority::CIRCULARITY);
        }
        let save_inference_priority;
        let save_expanding_flags;
        {
            let s = &mut *n;
            save_inference_priority = s.inference_priority;
            s.inference_priority = InferencePriority::MAX_VALUE;
            // We stop inferring and report a circularity if we encounter duplicate recursion identities on both
            // the source side and the target side.
            save_expanding_flags = s.expanding_flags;
            // PORT: perf. Each stack entry keeps its recursion ids, so the
            // deeply nested checks below compare ids instead of reading
            // every entry's type again (see `inference_stack_ids`).
            let first = s.source_stack.set_ids.len();
            let ids = self.inference_stack_ids(source, &mut s.source_stack.set_ids);
            s.source_stack.push_ids(source, ids, first);
            let first = s.target_stack.set_ids.len();
            let ids = self.inference_stack_ids(target, &mut s.target_stack.set_ids);
            s.target_stack.push_ids(target, ids, first);
        }
        // PORT: the stacks are read in place through `n`, instead of cloned.
        let source_nested = {
            let s = &*n;
            self.is_deeply_nested_inference_top(&s.source_stack, 2)
        };
        if source_nested {
            n.expanding_flags |= ExpandingFlags::SOURCE;
        }
        let target_nested = {
            let s = &*n;
            self.is_deeply_nested_inference_top(&s.target_stack, 2)
        };
        if target_nested {
            n.expanding_flags |= ExpandingFlags::TARGET;
        }
        let expanding_flags = n.expanding_flags;
        if expanding_flags != ExpandingFlags::BOTH {
            action(self, n, source, target);
        } else {
            n.inference_priority = InferencePriority::CIRCULARITY;
        }
        {
            let s = &mut *n;
            s.target_stack.pop();
            s.source_stack.pop();
            s.expanding_flags = save_expanding_flags;
            let inference_priority = s.inference_priority;
            // PORT: the key was inserted above, so this overwrites it in
            // place.
            s.visited.insert(key, inference_priority);
            s.inference_priority = std::cmp::min(s.inference_priority, save_inference_priority);
        }
    }

    // Go: checker/inference.go:381 inferFromMatchingTypes
    pub fn infer_from_matching_types(
        &mut self,
        n: &mut InferenceState,
        sources: &[TypeId],
        targets: &[TypeId],
        matches: &mut dyn FnMut(&mut Checker, TypeId, TypeId) -> bool,
        sort: bool,
    ) -> (SmallVec<[TypeId; 8]>, SmallVec<[TypeId; 8]>) {
        // PORT: perf. The matched and returned lists are short temporaries,
        // so they live on the stack up to 8 entries.
        let mut matched_sources: SmallVec<[TypeId; 8]> = SmallVec::new();
        let mut matched_targets: SmallVec<[TypeId; 8]> = SmallVec::new();
        for &t in targets {
            for &s in sources {
                if matches(self, s, t) {
                    if !sort {
                        self.infer_from_types(n, s, t);
                    }
                    if !matched_sources.contains(&s) {
                        matched_sources.push(s);
                    }
                    if !matched_targets.contains(&t) {
                        matched_targets.push(t);
                    }
                }
            }
        }
        if sort {
            // Sort target types by decreasing depth of generic instantiations. Intuitively, a successful
            // inference from a type argument with deeper nesting is of higher quality because we've stripped
            // away more layers of type instantiations that otherwise might skew the results. For example,
            // when inferring from string[] | string[][] to T[] | T[][], the inference of string we make from
            // relating string[][] to T[][] is of higher quality than the inference of string[] we make relating
            // string[][] to T[].
            // PORT: Go `slices.SortFunc` is `gostd::slices::sort_func_hot` (Go
            // pdqsort; a hot site), so the comparisons, and the type arguments
            // that `get_type_depth` resolves, come in Go's order.
            crate::gostd::slices::sort_func_hot(
                &mut matched_targets[..],
                |&t1: &TypeId, &t2: &TypeId| self.compare_types_and_depth(t1, t2),
            );
            for &t in &matched_targets {
                for &s in &matched_sources {
                    if matches(self, s, t) {
                        self.infer_from_types(n, s, t);
                    }
                }
            }
        }
        (
            Self::unmatched_types(sources, &matched_sources),
            Self::unmatched_types(targets, &matched_targets),
        )
    }

    // Go: checker/inference.go:411-416 inferFromMatchingTypes: the tail. It copies the list once, without the
    // matched types.
    fn unmatched_types(list: &[TypeId], matched: &[TypeId]) -> SmallVec<[TypeId; 8]> {
        if matched.is_empty() {
            return SmallVec::from_slice(list);
        }
        list.iter()
            .copied()
            .filter(|t| !matched.contains(t))
            .collect()
    }

    // Compare two types first by depth and then by the regular type ordering.
    // Go: checker/inference.go:421 compareTypesAndDepth
    // PORT: Go package function; a checker method here because
    // `get_type_depth` resolves type arguments.
    pub fn compare_types_and_depth(&mut self, t1: TypeId, t2: TypeId) -> i32 {
        let d1 = self.get_type_depth(t1, 3);
        let d2 = self.get_type_depth(t2, 3);
        if d1 != d2 {
            return d2 - d1; // Largest depth sorts first
        }
        self.compare_types(t1, t2)
    }

    // Return the depth of the given type up to the given maximum depth. For generic aliased types
    // and type references, the depth is one plus the largest type argument depth. For union and
    // intersection types, the depth is the largest constituent type depth. For all other types,
    // the depth is zero. The maximum depth limits infinite recursion of circular types.
    // Go: checker/inference.go:434 getTypeDepth
    pub fn get_type_depth(&mut self, t: TypeId, max_depth: i32) -> i32 {
        if max_depth != 0 {
            if let Some(alias) = self
                .ty(t)
                .alias
                .clone()
                .filter(|alias| !alias.type_arguments.is_empty())
            {
                return self.get_type_list_depth(&alias.type_arguments, max_depth - 1) + 1;
            }
            if self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE) {
                let type_arguments = self.get_type_arguments(t);
                if !type_arguments.is_empty() {
                    return self.get_type_list_depth(&type_arguments, max_depth - 1) + 1;
                }
            }
            if self
                .ty(t)
                .flags
                .intersects(TypeFlags::UNION_OR_INTERSECTION)
            {
                let types = self.ty(t).types_list();
                return self.get_type_list_depth(&types, max_depth);
            }
        }
        0
    }

    // Go: checker/inference.go:451 getTypeListDepth
    pub fn get_type_list_depth(&mut self, types: &[TypeId], max_depth: i32) -> i32 {
        let mut depth = 0;
        for &t in types {
            depth = std::cmp::max(depth, self.get_type_depth(t, max_depth));
        }
        depth
    }
}
