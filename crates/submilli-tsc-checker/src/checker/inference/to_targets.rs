//! Inference to union, intersection, conditional, template and mapped targets, and
//! from object members and signatures.

use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/inference.go:459 inferToMultipleTypes
    pub fn infer_to_multiple_types(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        targets: &[TypeId],
        target_flags: TypeFlags,
    ) {
        let mut type_variable_count = 0;
        if target_flags.intersects(TypeFlags::UNION) {
            let mut naked_type_variable = TypeId::NIL;
            let (source_list, single);
            let sources: &[TypeId] = if self.ty(source).flags.intersects(TypeFlags::UNION) {
                source_list = self.ty(source).types_list();
                &source_list
            } else {
                single = [source];
                &single
            };
            // PERF: the flags and the unmatched list below are temporaries,
            // so they live on the stack up to 16 and 8 entries.
            let mut matched: SmallVec<[bool; 16]> = smallvec::smallvec![false; sources.len()];
            let mut inference_circularity = false;
            // First infer to types that are not naked type variables. For each source type we
            // track whether inferences were made from that particular type to some target with
            // equal priority (i.e. of equal quality) to what we would infer for a naked type
            // parameter.
            for &t in targets {
                if self.get_inference_info_for_type(n, t).is_some() {
                    naked_type_variable = t;
                    type_variable_count += 1;
                } else {
                    for i in 0..sources.len() {
                        let save_inference_priority = n.inference_priority;
                        n.inference_priority = InferencePriority::MAX_VALUE;
                        self.infer_from_types(n, sources[i], t);
                        let s = &mut *n;
                        if s.inference_priority == s.priority {
                            matched[i] = true;
                        }
                        inference_circularity = inference_circularity
                            || s.inference_priority == InferencePriority::CIRCULARITY;
                        s.inference_priority =
                            std::cmp::min(s.inference_priority, save_inference_priority);
                    }
                }
            }
            if type_variable_count == 0 {
                // If every target is an intersection of types containing a single naked type variable,
                // make a lower priority inference to that type variable. This handles inferring from
                // 'A | B' to 'T & (X | Y)' where we want to infer 'A | B' for T.
                let intersection_type_variable =
                    self.get_single_type_variable_from_intersection_types(n, targets);
                if intersection_type_variable.is_some() {
                    self.infer_with_priority(
                        n,
                        source,
                        intersection_type_variable,
                        InferencePriority::NAKED_TYPE_VARIABLE,
                    );
                }
                return;
            }
            // If the target has a single naked type variable and no inference circularities were
            // encountered above (meaning we explored the types fully), create a union of the source
            // types from which no inferences have been made so far and infer from that union to the
            // naked type variable.
            if type_variable_count == 1 && !inference_circularity {
                let mut unmatched: SmallVec<[TypeId; 8]> = SmallVec::new();
                for (i, &s) in sources.iter().enumerate() {
                    if !matched[i] {
                        unmatched.push(s);
                    }
                }
                if !unmatched.is_empty() {
                    let union = self.get_union_type(&unmatched);
                    self.infer_from_types(n, union, naked_type_variable);
                    return;
                }
            }
        } else {
            // We infer from types that are not naked type variables first so that inferences we
            // make from nested naked type variables and given slightly higher priority by virtue
            // of being first in the candidates array.
            for &t in targets {
                if self.get_inference_info_for_type(n, t).is_some() {
                    type_variable_count += 1;
                } else {
                    self.infer_from_types(n, source, t);
                }
            }
        }
        // Inferences directly to naked type variables are given lower priority as they are
        // less specific. For example, when inferring from Promise<string> to T | Promise<T>,
        // we want to infer string for T, not Promise<string> | string. For intersection types
        // we only infer to single naked type variables.
        if target_flags.intersects(TypeFlags::INTERSECTION) && type_variable_count == 1
            || !target_flags.intersects(TypeFlags::INTERSECTION) && type_variable_count > 0
        {
            for &t in targets {
                if self.get_inference_info_for_type(n, t).is_some() {
                    self.infer_with_priority(n, source, t, InferencePriority::NAKED_TYPE_VARIABLE);
                }
            }
        }
    }

    // PORT: Go package function; it reads the inference list through the
    // checker, so it is a `Checker` method.
    // Go: checker/inference.go:543 getSingleTypeVariableFromIntersectionTypes
    pub fn get_single_type_variable_from_intersection_types(
        &mut self,
        n: &mut InferenceState,
        types: &[TypeId],
    ) -> TypeId {
        let mut type_variable = TypeId::NIL;
        for &t in types {
            if !self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
                return TypeId::NIL;
            }
            let v = {
                let state = &*n;
                self.ty(t)
                    .types()
                    .iter()
                    .copied()
                    .find(|&t| self.get_inference_info_for_type(state, t).is_some())
                    .unwrap_or(TypeId::NIL)
            };
            if v.is_nil() || type_variable.is_some() && v != type_variable {
                return TypeId::NIL;
            }
            type_variable = v;
        }
        type_variable
    }

    // Go: checker/inference.go:558 inferToMultipleTypesWithPriority
    pub fn infer_to_multiple_types_with_priority(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        targets: &[TypeId],
        target_flags: TypeFlags,
        new_priority: InferencePriority,
    ) {
        let save_priority = n.priority;
        n.priority |= new_priority;
        self.infer_to_multiple_types(n, source, targets, target_flags);
        n.priority = save_priority;
    }

    // Go: checker/inference.go:565 inferToConditionalType
    pub fn infer_to_conditional_type(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
    ) {
        if self.ty(source).flags.intersects(TypeFlags::CONDITIONAL) {
            let (s_check, s_extends) = {
                let c = self.ty(source).as_conditional_type();
                (c.check_type, c.extends_type)
            };
            let (t_check, t_extends) = {
                let c = self.ty(target).as_conditional_type();
                (c.check_type, c.extends_type)
            };
            let s_check = self.get_non_distributed_type_parameter(s_check);
            self.infer_from_types(n, s_check, t_check);
            let s_extends = self.get_non_distributed_type_parameter(s_extends);
            self.infer_from_types(n, s_extends, t_extends);
            let s_true = self.get_true_type_from_conditional_type(source);
            let s_true = self.get_non_distributed_type_parameter(s_true);
            let t_true = self.get_true_type_from_conditional_type(target);
            self.infer_from_types(n, s_true, t_true);
            let s_false = self.get_false_type_from_conditional_type(source);
            let s_false = self.get_non_distributed_type_parameter(s_false);
            let t_false = self.get_false_type_from_conditional_type(target);
            self.infer_from_types(n, s_false, t_false);
        } else {
            let target_types = [
                self.get_true_type_from_conditional_type(target),
                self.get_false_type_from_conditional_type(target),
            ];
            let priority = if n.contravariant {
                InferencePriority::CONTRAVARIANT_CONDITIONAL
            } else {
                InferencePriority::NONE
            };
            let target_flags = self.ty(target).flags;
            self.infer_to_multiple_types_with_priority(
                n,
                source,
                &target_types,
                target_flags,
                priority,
            );
        }
    }

    // Go: checker/inference.go:577 inferToTemplateLiteralType
    pub fn infer_to_template_literal_type(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: &TemplateLiteralType,
    ) {
        let comparer = self.compare_types_assignable.clone();
        let matches = self.infer_types_from_template_literal_type(
            source,
            target,
            &mut |c: &mut Checker, s: TypeId, t: TypeId, r: bool| comparer(c, s, t, r),
        );
        let types = target.types.clone();
        // When the target template literal contains only placeholders (meaning that inference is intended to extract
        // single characters and remainder strings) and inference fails to produce matches, we want to infer 'never' for
        // each placeholder such that instantiation with the inferred value(s) produces 'never', a type for which an
        // assignment check will fail. If we make no inferences, we'll likely end up with the constraint 'string' which,
        // upon instantiation, would collapse all the placeholders to just 'string', and an assignment check might
        // succeed. That would be a pointless and confusing outcome.
        if !matches.is_empty() || target.texts.iter().all(|s| s.is_empty()) {
            'outer: for (i, &target) in types.iter().enumerate() {
                let source = if !matches.is_empty() {
                    matches[i]
                } else {
                    self.never_type
                };
                // If we are inferring from a string literal type to a type variable whose constraint includes one of the
                // allowed template literal placeholder types, infer from a literal type corresponding to the constraint.
                if self.ty(source).flags.intersects(TypeFlags::STRING_LITERAL)
                    && self.ty(target).flags.intersects(TypeFlags::TYPE_VARIABLE)
                {
                    let inference_context = self.get_inference_info_for_type(n, target);
                    if let Some(inference_context) = inference_context {
                        let ctx = n.inferences;
                        let type_parameter = self.inference_context(ctx).inferences
                            [inference_context]
                            .type_parameter;
                        let constraint = self.get_base_constraint_of_type(type_parameter);
                        if constraint.is_some() && !self.is_type_any(constraint) {
                            let mut all_type_flags = TypeFlags::NONE;
                            for t in self.ty(constraint).distributed() {
                                all_type_flags |= self.ty(t).flags;
                            }
                            // If the constraint contains `string`, we don't need to look for a more preferred type
                            if !all_type_flags.intersects(TypeFlags::STRING) {
                                let str = self.get_string_literal_value(source);
                                // If the type contains `number` or a number literal and the string isn't a valid number, exclude numbers
                                if all_type_flags.intersects(TypeFlags::NUMBER_LIKE)
                                    && !is_valid_number_string(&str, true /*roundTripOnly*/)
                                {
                                    all_type_flags = all_type_flags.without(TypeFlags::NUMBER_LIKE);
                                }
                                // If the type contains `bigint` or a bigint literal and the string isn't a valid bigint, exclude bigints
                                if all_type_flags.intersects(TypeFlags::BIG_INT_LIKE)
                                    && !is_valid_big_int_string(
                                        self.ast, &str, true, /*roundTripOnly*/
                                    )
                                {
                                    all_type_flags =
                                        all_type_flags.without(TypeFlags::BIG_INT_LIKE);
                                }
                                let choose = |c: &mut Checker,
                                              left: TypeId,
                                              right: TypeId|
                                 -> TypeId {
                                    let left_flags = c.ty(left).flags;
                                    let right_flags = c.ty(right).flags;
                                    if !right_flags.intersects(all_type_flags) {
                                        left
                                    } else if left_flags.intersects(TypeFlags::STRING) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::STRING) {
                                        source
                                    } else if left_flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::TEMPLATE_LITERAL)
                                        // PERF (perffu1): Go's first test, before the clone.
                                        && !c.string_literal_misses_template_literal_ends(source, right)
                                        && {
                                            let right_template =
                                                c.ty(right).as_template_literal_type().clone();
                                            let cmp = c.compare_types_assignable.clone();
                                            c.is_type_matched_by_template_literal_type(
                                            source,
                                            &right_template,
                                            &mut |c: &mut Checker, s: TypeId, t: TypeId, r: bool| cmp(c, s, t, r),
                                        )
                                        }
                                    {
                                        source
                                    } else if left_flags.intersects(TypeFlags::STRING_MAPPING) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::STRING_MAPPING)
                                        && str == c.apply_string_mapping(c.ty(right).symbol, &str)
                                    {
                                        source
                                    } else if left_flags.intersects(TypeFlags::STRING_LITERAL) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::STRING_LITERAL)
                                        && c.get_string_literal_value_ref(right) == str
                                    {
                                        right
                                    } else if left_flags.intersects(TypeFlags::NUMBER) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::NUMBER) {
                                        c.get_number_literal_type(crate::jsnum::from_string(&str))
                                    } else if left_flags.intersects(TypeFlags::ENUM) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::ENUM) {
                                        c.get_number_literal_type(crate::jsnum::from_string(&str))
                                    } else if left_flags.intersects(TypeFlags::NUMBER_LITERAL) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::NUMBER_LITERAL)
                                        && c.get_number_literal_value(right)
                                            == crate::jsnum::from_string(&str)
                                    {
                                        right
                                    } else if left_flags.intersects(TypeFlags::BIG_INT) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::BIG_INT) {
                                        c.parse_big_int_literal_type(&str)
                                    } else if left_flags.intersects(TypeFlags::BIG_INT_LITERAL) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::BIG_INT_LITERAL)
                                        && pseudo_big_int_to_string(
                                            &c.get_big_int_literal_value(right),
                                        ) == str
                                    {
                                        right
                                    } else if left_flags.intersects(TypeFlags::BOOLEAN) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::BOOLEAN) {
                                        if str == "true" {
                                            c.true_type
                                        } else if str == "false" {
                                            c.false_type
                                        } else {
                                            c.boolean_type
                                        }
                                    } else if left_flags.intersects(TypeFlags::BOOLEAN_LITERAL) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::BOOLEAN_LITERAL)
                                        && (if c.get_boolean_literal_value(right) {
                                            "true"
                                        } else {
                                            "false"
                                        }) == str
                                    {
                                        right
                                    } else if left_flags.intersects(TypeFlags::UNDEFINED) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::UNDEFINED)
                                        && c.ty(right).as_intrinsic_type().intrinsic_name() == str
                                    {
                                        right
                                    } else if left_flags.intersects(TypeFlags::NULL) {
                                        left
                                    } else if right_flags.intersects(TypeFlags::NULL)
                                        && c.ty(right).as_intrinsic_type().intrinsic_name() == str
                                    {
                                        right
                                    } else {
                                        left
                                    }
                                };
                                let mut matching_type = self.never_type;
                                for t in self.ty(constraint).distributed() {
                                    matching_type = choose(self, matching_type, t);
                                }
                                if !self.ty(matching_type).flags.intersects(TypeFlags::NEVER) {
                                    self.infer_from_types(n, matching_type, target);
                                    continue 'outer;
                                }
                            }
                        }
                    }
                }
                self.infer_from_types(n, source, target);
            }
        }
    }

    // Go: checker/inference.go:698 inferFromGenericMappedTypes
    pub fn infer_from_generic_mapped_types(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
    ) {
        // The source and target types are generic types { [P in S]: X } and { [P in T]: Y }, so we infer
        // from S to T and from X to Y.
        let s = self.get_constraint_type_from_mapped_type(source);
        let t = self.get_constraint_type_from_mapped_type(target);
        self.infer_from_types(n, s, t);
        let s = self.get_template_type_from_mapped_type(source);
        let t = self.get_template_type_from_mapped_type(target);
        self.infer_from_types(n, s, t);
        let source_name_type = self.get_name_type_from_mapped_type(source);
        let target_name_type = self.get_name_type_from_mapped_type(target);
        if source_name_type.is_some() && target_name_type.is_some() {
            self.infer_from_types(n, source_name_type, target_name_type);
        }
    }

    // Go: checker/inference.go:710 inferFromObjectTypes
    pub fn infer_from_object_types(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
    ) {
        if self
            .ty(source)
            .object_flags
            .intersects(ObjectFlags::REFERENCE)
            && self
                .ty(target)
                .object_flags
                .intersects(ObjectFlags::REFERENCE)
            && (self.ty(source).target() == self.ty(target).target()
                || self.is_array_type(source) && self.is_array_type(target))
        {
            // If source and target are references to the same generic type, infer from type arguments
            // ts#64553 (Go N' inference.go:713)
            self.infer_from_reference_type_arguments(n, source, target);
            return;
        }
        if self.is_generic_mapped_type(source) && self.is_generic_mapped_type(target) {
            self.infer_from_generic_mapped_types(n, source, target);
        }
        if self.ty(target).object_flags.intersects(ObjectFlags::MAPPED)
            && self
                .ty(target)
                .as_mapped_type()
                .declaration()
                .name_type(self.ast)
                .is_nil()
        {
            let constraint_type = self.get_constraint_type_from_mapped_type(target);
            if self.infer_to_mapped_type(n, source, target, constraint_type) {
                return;
            }
        }
        // Infer from the members of source and target only if the two types are possibly related
        // PORT: perf. Go N' (ts#64553) keys `invokeOnce` by the priority and
        // the variance too, so one inference can run this action again for a
        // pair it has seen. The first `types_definitely_unrelated` of a pair
        // runs here as in Go; a later one in the same inference can take the
        // kept answer. Go's later call gives the same answer and makes
        // nothing: the properties, the property types and the union and
        // intersection properties that it reads were made and cached by the
        // first call, and the type resolutions under way are the same at
        // every call of one inference (a nested inference has its own
        // state).
        let pair = (u64::from(source.0) << 32) | u64::from(target.0);
        let generation = n.generation;
        let cache = n.definitely_unrelated.get_or_insert_with(Default::default);
        let unrelated = match cache.get(pair, generation) {
            Some(unrelated) => unrelated,
            None => {
                let unrelated = self.types_definitely_unrelated(source, target);
                n.definitely_unrelated
                    .as_mut()
                    .unwrap()
                    .put(pair, generation, unrelated);
                unrelated
            }
        };
        if unrelated {
            return;
        }
        if self.is_array_or_tuple_type(source) {
            if self.is_tuple_type(target) {
                let source_arity = self.get_type_reference_arity(source);
                let target_arity = self.get_type_reference_arity(target);
                let element_types = self.get_type_arguments(target);
                // PERF: Go reads the element infos in place; the port reads
                // their flags through `target_element_flags`, not a copy.
                let target_element_flags =
                    |c: &Checker, i: usize| c.target_tuple_type(target).element_infos[i].flags;
                // When source and target are tuple types with the same structure (fixed, variadic, and rest are matched
                // to the same kind in each position), simply infer between the element types.
                if self.is_tuple_type(source)
                    && self.is_tuple_type_structure_matching(source, target)
                {
                    for i in 0..target_arity as usize {
                        let s = self.type_arguments_of(source)[i];
                        self.infer_from_types(n, s, element_types[i]);
                    }
                    return;
                }
                let mut start_length: i32 = 0;
                let mut end_length: i32 = 0;
                if self.is_tuple_type(source) {
                    start_length = std::cmp::min(
                        self.target_tuple_type(source).fixed_length,
                        self.target_tuple_type(target).fixed_length,
                    );
                    if self
                        .target_tuple_type(target)
                        .combined_flags
                        .intersects(ElementFlags::VARIABLE)
                    {
                        end_length = std::cmp::min(
                            get_end_element_count(
                                self.target_tuple_type(source),
                                ElementFlags::FIXED,
                            ),
                            get_end_element_count(
                                self.target_tuple_type(target),
                                ElementFlags::FIXED,
                            ),
                        );
                    }
                }
                // Infer between starting fixed elements.
                for i in 0..start_length as usize {
                    let s = self.type_arguments_of(source)[i];
                    self.infer_from_types(n, s, element_types[i]);
                }
                if !self.is_tuple_type(source)
                    || source_arity - start_length - end_length == 1
                        && self.target_tuple_type(source).element_infos[start_length as usize]
                            .flags
                            .intersects(ElementFlags::REST)
                {
                    // Single rest element remains in source, infer from that to every element in target
                    let rest_type = self.type_arguments_of(source)[start_length as usize];
                    for i in start_length..target_arity - end_length {
                        let mut t = rest_type;
                        if target_element_flags(self, i as usize).intersects(ElementFlags::VARIADIC)
                        {
                            t = self.create_array_type(t);
                        }
                        self.infer_from_types(n, t, element_types[i as usize]);
                    }
                } else {
                    let middle_length = target_arity - start_length - end_length;
                    let sl = start_length as usize;
                    if middle_length == 2 {
                        if (target_element_flags(self, sl) & target_element_flags(self, sl + 1))
                            .intersects(ElementFlags::VARIADIC)
                        {
                            // Middle of target is [...T, ...U] and source is tuple type
                            let target_info =
                                self.get_inference_info_for_type(n, element_types[sl]);
                            if let Some(target_info) = target_info {
                                let ctx = n.inferences;
                                let implied_arity = self.inference_context(ctx).inferences
                                    [target_info]
                                    .implied_arity;
                                if implied_arity >= 0 {
                                    // Infer slices from source based on implied arity of T.
                                    let slice = self.slice_tuple_type(
                                        source,
                                        start_length,
                                        end_length + source_arity - implied_arity,
                                    );
                                    self.infer_from_types(n, slice, element_types[sl]);
                                    let slice = self.slice_tuple_type(
                                        source,
                                        start_length + implied_arity,
                                        end_length,
                                    );
                                    self.infer_from_types(n, slice, element_types[sl + 1]);
                                }
                            }
                        } else if target_element_flags(self, sl).intersects(ElementFlags::VARIADIC)
                            && target_element_flags(self, sl + 1).intersects(ElementFlags::REST)
                        {
                            // Middle of target is [...T, ...rest] and source is tuple type
                            // if T is constrained by a fixed-size tuple we might be able to use its arity to infer T
                            let info = self.get_inference_info_for_type(n, element_types[sl]);
                            if let Some(info) = info {
                                let ctx = n.inferences;
                                let type_parameter =
                                    self.inference_context(ctx).inferences[info].type_parameter;
                                let constraint = self.get_base_constraint_of_type(type_parameter);
                                if constraint.is_some()
                                    && self.is_tuple_type(constraint)
                                    && !self
                                        .target_tuple_type(constraint)
                                        .combined_flags
                                        .intersects(ElementFlags::VARIABLE)
                                {
                                    let implied_arity =
                                        self.target_tuple_type(constraint).fixed_length;
                                    let slice = self.slice_tuple_type(
                                        source,
                                        start_length,
                                        source_arity - (start_length + implied_arity),
                                    );
                                    self.infer_from_types(n, slice, element_types[sl]);
                                    let rest_type = self.get_element_type_of_slice_of_tuple_type(
                                        source,
                                        start_length + implied_arity,
                                        end_length,
                                        false,
                                        false,
                                    );
                                    if rest_type.is_some() {
                                        self.infer_from_types(n, rest_type, element_types[sl + 1]);
                                    }
                                }
                            }
                        } else if target_element_flags(self, sl).intersects(ElementFlags::REST)
                            && target_element_flags(self, sl + 1).intersects(ElementFlags::VARIADIC)
                        {
                            // Middle of target is [...rest, ...T] and source is tuple type
                            // if T is constrained by a fixed-size tuple we might be able to use its arity to infer T
                            let info = self.get_inference_info_for_type(n, element_types[sl + 1]);
                            if let Some(info) = info {
                                let ctx = n.inferences;
                                let type_parameter =
                                    self.inference_context(ctx).inferences[info].type_parameter;
                                let constraint = self.get_base_constraint_of_type(type_parameter);
                                if constraint.is_some()
                                    && self.is_tuple_type(constraint)
                                    && !self
                                        .target_tuple_type(constraint)
                                        .combined_flags
                                        .intersects(ElementFlags::VARIABLE)
                                {
                                    let implied_arity =
                                        self.target_tuple_type(constraint).fixed_length;
                                    let end_index = source_arity
                                        - get_end_element_count(
                                            self.target_tuple_type(target),
                                            ElementFlags::FIXED,
                                        );
                                    let start_index = end_index - implied_arity;
                                    if start_index >= start_length {
                                        let source_type_arguments = self.get_type_arguments(source);
                                        let source_element_infos: Vec<TupleElementInfo> =
                                            self.target_tuple_type(source).element_infos
                                                [start_index as usize..end_index as usize]
                                                .to_vec();
                                        let trailing_slice = self.create_tuple_type_ex(
                                            &source_type_arguments
                                                [start_index as usize..end_index as usize],
                                            &source_element_infos,
                                            false, /*readonly*/
                                        );
                                        let rest_type = self
                                            .get_element_type_of_slice_of_tuple_type(
                                                source,
                                                start_length,
                                                end_length + implied_arity,
                                                false,
                                                false,
                                            );
                                        if rest_type.is_some() {
                                            self.infer_from_types(n, rest_type, element_types[sl]);
                                        }
                                        self.infer_from_types(
                                            n,
                                            trailing_slice,
                                            element_types[sl + 1],
                                        );
                                    }
                                }
                            }
                        }
                    } else if middle_length == 1
                        && target_element_flags(self, sl).intersects(ElementFlags::VARIADIC)
                    {
                        // Middle of target is exactly one variadic element. Infer the slice between the fixed parts in the source.
                        // If target ends in optional element(s), make a lower priority a speculative inference.
                        let priority = if target_element_flags(self, (target_arity - 1) as usize)
                            .intersects(ElementFlags::OPTIONAL)
                        {
                            InferencePriority::SPECULATIVE_TUPLE
                        } else {
                            InferencePriority::NONE
                        };
                        let source_slice = self.slice_tuple_type(source, start_length, end_length);
                        self.infer_with_priority(n, source_slice, element_types[sl], priority);
                    } else if middle_length == 1
                        && target_element_flags(self, sl).intersects(ElementFlags::REST)
                    {
                        // Middle of target is exactly one rest element. If middle of source is not empty, infer union of middle element types.
                        let rest_type = self.get_element_type_of_slice_of_tuple_type(
                            source,
                            start_length,
                            end_length,
                            false,
                            false,
                        );
                        if rest_type.is_some() {
                            self.infer_from_types(n, rest_type, element_types[sl]);
                        }
                    }
                }
                // Infer between ending fixed elements
                for i in 0..end_length {
                    let s = self.type_arguments_of(source)[(source_arity - i - 1) as usize];
                    self.infer_from_types(n, s, element_types[(target_arity - i - 1) as usize]);
                }
                return;
            }
            if self.is_array_type(target) {
                self.infer_from_index_types(n, source, target);
                return;
            }
        }
        self.infer_from_properties(n, source, target);
        self.infer_from_signatures(n, source, target, SignatureKind::CALL);
        self.infer_from_signatures(n, source, target, SignatureKind::CONSTRUCT);
        self.infer_from_index_types(n, source, target);
    }

    // Go: checker/inference.go:839 inferFromProperties
    pub fn infer_from_properties(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
    ) {
        let properties = self.get_properties_of_object_type(target);
        for target_prop in properties {
            // PORT: perf. The lookup takes the `Name`, so the member table
            // compares ids instead of hashing and comparing text.
            let name = self.sym(target_prop).name.clone();
            let source_prop = self.get_property_of_type(source, &name);
            // SUBMILLI INTERVENTION (O-95): what an array or an iterator
            // iterates is inferred to the prelude's `Iterable`, and what the
            // `Iterable` gives to an array
            // (`hook_iterable_inferred_member`, D-1288); Go:
            // checker/inference.go:inferFromProperties.
            let source_prop = self.hook_iterable_inferred_member(source, source_prop, target_prop);
            // PERF: the skip set is empty outside the language service, and
            // then no declaration is in it, so the scan is skipped.
            if source_prop.is_some()
                && (self.skip_direct_inference_nodes.is_empty()
                    || !self
                        .sym(source_prop)
                        .declarations
                        .iter()
                        .any(|&d| self.is_skip_direct_inference_node(d)))
            {
                let source_type = self.get_type_of_symbol(source_prop);
                let source_optional = self
                    .sym(source_prop)
                    .flags
                    .intersects(SymbolFlags::OPTIONAL);
                let s = self.remove_missing_type(source_type, source_optional);
                let target_type = self.get_type_of_symbol(target_prop);
                let target_optional = self
                    .sym(target_prop)
                    .flags
                    .intersects(SymbolFlags::OPTIONAL);
                let t = self.remove_missing_type(target_type, target_optional);
                self.infer_from_types(n, s, t);
            }
        }
    }

    // Go: checker/inference.go:849 inferFromSignatures
    pub fn infer_from_signatures(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
        kind: SignatureKind,
    ) {
        let source_signatures = self.get_signatures_of_type(source, kind);
        let source_len = source_signatures.len() as i32;
        if source_len > 0 {
            // We match source and target signatures from the bottom up, and if the source has fewer signatures
            // than the target, we infer from the first source signature to the excess target signatures.
            let target_signatures = self.get_signatures_of_type(target, kind);
            let target_len = target_signatures.len() as i32;
            for i in 0..target_len {
                let source_index = std::cmp::max(source_len - target_len + i, 0);
                let s = self.get_base_signature(source_signatures[source_index as usize]);
                let t = self.get_erased_signature(target_signatures[i as usize]);
                self.infer_from_signature(n, s, t);
            }
        }
    }

    // Go: checker/inference.go:864 inferFromSignature
    pub fn infer_from_signature(
        &mut self,
        n: &mut InferenceState,
        source: SignatureId,
        target: SignatureId,
    ) {
        if !self
            .sig(source)
            .flags
            .intersects(SignatureFlags::IS_NON_INFERRABLE)
        {
            let save_bivariant = n.bivariant;
            let mut kind = SyntaxKind::Unknown;
            let declaration = self.sig(target).declaration;
            if declaration.is_some() {
                kind = declaration.kind(self.ast);
            }
            // Once we descend into a bivariant signature we remain bivariant for all nested inferences
            {
                let s = &mut *n;
                s.bivariant = s.bivariant
                    || kind == SyntaxKind::MethodDeclaration
                    || kind == SyntaxKind::MethodSignature
                    || kind == SyntaxKind::Constructor;
            }
            self.apply_to_parameter_types(
                source,
                target,
                &mut |c: &mut Checker, s: TypeId, t: TypeId| {
                    c.infer_from_contravariant_types_if_strict_function_types(n, s, t)
                },
            );
            n.bivariant = save_bivariant;
        }
        self.apply_to_return_types(
            source,
            target,
            &mut |c: &mut Checker, s: TypeId, t: TypeId| c.infer_from_types(n, s, t),
        );
    }

    // PORT: Go `callback func(s, t *Type)` closes over the checker; the Rust
    // callback receives it as its first argument.
    // Go: checker/inference.go:879 applyToParameterTypes
    pub fn apply_to_parameter_types(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        callback: &mut dyn FnMut(&mut Checker, TypeId, TypeId),
    ) {
        let source_count = self.get_parameter_count(source);
        let target_count = self.get_parameter_count(target);
        let source_rest_type = self.get_effective_rest_type(source);
        let target_rest_type = self.get_effective_rest_type(target);
        let mut target_non_rest_count = target_count;
        if target_rest_type.is_some() {
            target_non_rest_count -= 1;
        }
        let mut param_count = target_non_rest_count;
        if source_rest_type.is_nil() {
            param_count = std::cmp::min(source_count, target_non_rest_count);
        }
        let source_this_type = self.get_this_type_of_signature(source);
        if source_this_type.is_some() {
            let target_this_type = self.get_this_type_of_signature(target);
            if target_this_type.is_some() {
                callback(self, source_this_type, target_this_type);
            }
        }
        for i in 0..param_count {
            let s = self.get_type_at_position(source, i);
            let t = self.get_type_at_position(target, i);
            callback(self, s, t);
        }
        if target_rest_type.is_some() {
            let readonly = self.is_const_type_variable(target_rest_type, 0)
                && !self.some_type(target_rest_type, &mut |c: &mut Checker, t: TypeId| {
                    c.is_mutable_array_like_type(t)
                });
            let s = self.get_rest_type_at_position(source, param_count, readonly /*readonly*/);
            callback(self, s, target_rest_type);
        }
    }

    // Go: checker/inference.go:907 applyToReturnTypes
    pub fn apply_to_return_types(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        callback: &mut dyn FnMut(&mut Checker, TypeId, TypeId),
    ) {
        let target_type_predicate = self.get_type_predicate_of_signature(target);
        if target_type_predicate.is_some() {
            let source_type_predicate = self.get_type_predicate_of_signature(source);
            if source_type_predicate.is_some()
                && self.type_predicate_kinds_match(source_type_predicate, target_type_predicate)
                && self.pred(source_type_predicate).t.is_some()
                && self.pred(target_type_predicate).t.is_some()
            {
                let s = self.pred(source_type_predicate).t;
                let t = self.pred(target_type_predicate).t;
                callback(self, s, t);
                return;
            }
        }
        let target_return_type = self.get_return_type_of_signature(target);
        if self.could_contain_type_variables(target_return_type) {
            let s = self.get_return_type_of_signature(source);
            callback(self, s, target_return_type);
        }
    }

    // Go: checker/inference.go:922 inferFromIndexTypes
    pub fn infer_from_index_types(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
    ) {
        // Inferences across mapped type index signatures are pretty much the same a inferences to homomorphic variables
        let mut priority = InferencePriority::NONE;
        if (self.ty(source).object_flags & self.ty(target).object_flags)
            .intersects(ObjectFlags::MAPPED)
        {
            priority = InferencePriority::HOMOMORPHIC_MAPPED_TYPE;
        }
        let index_infos = self.get_index_infos_of_type(target);
        if self.is_object_type_with_inferable_index(source) {
            for &target_info in &index_infos {
                let target_key_type = self.index_info(target_info).key_type;
                let target_value_type = self.index_info(target_info).value_type;
                // PERF: a temporary list, on the stack up to 8 types.
                let mut prop_types: SmallVec<[TypeId; 8]> = SmallVec::new();
                for prop in self.get_properties_of_type(source) {
                    let literal = self.get_literal_type_from_property(
                        prop,
                        TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                        false,
                    );
                    if self.is_applicable_index_type(literal, target_key_type) {
                        let mut prop_type = self.get_type_of_symbol(prop);
                        if self.sym(prop).flags.intersects(SymbolFlags::OPTIONAL) {
                            let present = self.remove_missing_or_undefined_type(prop_type);
                            // SUBMILLI INTERVENTION (O-1136): `Object.values` and
                            // `Object.entries` list the `undefined` that an
                            // optional member may hold (`hook_option_inferred_from`,
                            // row `optional-member-values`); Go:
                            // checker/inference.go:inferFromIndexTypes
                            prop_type = self.hook_option_inferred_from(target, prop_type, present);
                        }
                        prop_types.push(prop_type);
                    }
                }
                for info in self.get_index_infos_of_type(source) {
                    let key_type = self.index_info(info).key_type;
                    if self.is_applicable_index_type(key_type, target_key_type) {
                        prop_types.push(self.index_info(info).value_type);
                    }
                }
                if !prop_types.is_empty() {
                    let union = self.get_union_type(&prop_types);
                    self.infer_with_priority(n, union, target_value_type, priority);
                }
            }
        }
        for &target_info in &index_infos {
            let target_key_type = self.index_info(target_info).key_type;
            let source_info = self.get_applicable_index_info(source, target_key_type);
            if source_info.is_some() {
                let s = self.index_info(source_info).value_type;
                let t = self.index_info(target_info).value_type;
                self.infer_with_priority(n, s, t, priority);
            }
        }
    }

    // Go: checker/inference.go:959 inferToMappedType
    pub fn infer_to_mapped_type(
        &mut self,
        n: &mut InferenceState,
        source: TypeId,
        target: TypeId,
        constraint_type: TypeId,
    ) -> bool {
        if self.ty(constraint_type).flags.intersects(TypeFlags::UNION)
            || self
                .ty(constraint_type)
                .flags
                .intersects(TypeFlags::INTERSECTION)
        {
            let mut result = false;
            for t in self.ty(constraint_type).types_list() {
                let r = self.infer_to_mapped_type(n, source, target, t);
                result = r || result;
            }
            return result;
        }
        if self.ty(constraint_type).flags.intersects(TypeFlags::INDEX) {
            // We're inferring from some source type S to a homomorphic mapped type { [P in keyof T]: X },
            // where T is a type variable. Use inferTypeForHomomorphicMappedType to infer a suitable source
            // type and then make a secondary inference from that type to T. We make a secondary inference
            // such that direct inferences to T get priority over inferences to Partial<T>, for example.
            let index_target = self.ty(constraint_type).as_index_type().target;
            let inference = self.get_inference_info_for_type(n, index_target);
            if let Some(inference) = inference {
                let ctx = n.inferences;
                let (is_fixed, type_parameter) = {
                    let info = &self.inference_context(ctx).inferences[inference];
                    (info.is_fixed, info.type_parameter)
                };
                if !is_fixed && !self.is_from_inference_blocked_source(source) {
                    let inferred_type = self.infer_type_for_homomorphic_mapped_type(
                        source,
                        target,
                        constraint_type,
                    );
                    if inferred_type.is_some() {
                        // We assign a lower priority to inferences made from types containing non-inferrable
                        // types because we may only have a partial result (i.e. we may have failed to make
                        // reverse inferences for some properties).
                        let priority = if self
                            .ty(source)
                            .object_flags
                            .intersects(ObjectFlags::NON_INFERRABLE_TYPE)
                        {
                            InferencePriority::PARTIAL_HOMOMORPHIC_MAPPED_TYPE
                        } else {
                            InferencePriority::HOMOMORPHIC_MAPPED_TYPE
                        };
                        self.infer_with_priority(n, inferred_type, type_parameter, priority);
                    }
                }
            }
            return true;
        }
        if self
            .ty(constraint_type)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            // We're inferring from some source type S to a mapped type { [P in K]: X }, where K is a type
            // parameter. First infer from 'keyof S' to K.
            let index_flags = if self
                .pattern_for_type
                .get(&source)
                .is_some_and(|p| p.is_some())
            {
                IndexFlags::NO_INDEX_SIGNATURES
            } else {
                IndexFlags::NONE
            };
            let index_type = self.get_index_type_ex(source, index_flags);
            self.infer_with_priority(
                n,
                index_type,
                constraint_type,
                InferencePriority::MAPPED_TYPE_CONSTRAINT,
            );
            // If K is constrained to a type C, also infer to C. Thus, for a mapped type { [P in K]: X },
            // where K extends keyof T, we make the same inferences as for a homomorphic mapped type
            // { [P in keyof T]: X }. This enables us to make meaningful inferences when the target is a
            // Pick<T, K>.
            let extended_constraint = self.get_constraint_of_type(constraint_type);
            if extended_constraint.is_some()
                && self.infer_to_mapped_type(n, source, target, extended_constraint)
            {
                return true;
            }
            // If no inferences can be made to K's constraint, infer from a union of the property types
            // in the source to the template type X.
            let mut prop_types: Vec<TypeId> = Vec::new();
            for prop in self.get_properties_of_type(source) {
                prop_types.push(self.get_type_of_symbol(prop));
            }
            let mut index_types: Vec<TypeId> = Vec::new();
            for info in self.get_index_infos_of_type(source) {
                if info != self.enum_number_index_info {
                    index_types.push(self.index_info(info).value_type);
                } else {
                    index_types.push(self.never_type);
                }
            }
            prop_types.extend(index_types);
            let union = self.get_union_type(&prop_types);
            let template_type = self.get_template_type_from_mapped_type(target);
            self.infer_from_types(n, union, template_type);
            return true;
        }
        false
    }
}
