//! `InferenceContext` and `InferenceInfo`, their construction, cloning, mappers and
//! the inferred types they yield.

use crate::prelude::*;
use smallvec::SmallVec;

// InferenceContext

// Go: checker/checker.go:279 InferenceContext
// PERF (infermem1): 56 bytes (asserted below), not 120. The port keeps every context
// of a run (typebox: about 3.9M, almost all from conditional types with
// `infer`), so the fields that those contexts never set are in `rare`, a box
// that is made on the first write. The accessors give Go's zero values while
// it is absent.
#[derive(Clone)]
pub struct InferenceContext {
    /// Inferences made for each type parameter
    // PERF (infermem1): a boxed slice, 8 bytes less than a `Vec`. The list
    // never changes its length after the context is made.
    pub inferences: Box<[InferenceInfo]>,
    /// Generic signature for which inferences are made (if any)
    pub signature: SignatureId,
    /// Inference flags
    pub flags: InferenceFlags,
    /// Type comparer function
    pub compare_types: TypeComparer,
    /// Mapper that fixes inferences
    pub mapper: MapperId,
    /// Mapper that doesn't fix inferences
    pub non_fixing_mapper: MapperId,
    /// The other Go fields, or `None` while all of them are Go zero values.
    pub rare: Option<Box<InferenceContextRare>>,
}

// 32-bit targets (wasm32) have smaller pointers and do not check this.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<InferenceContext>() == 56);

/// The fields of Go `InferenceContext` that only signature inference sets.
#[derive(Clone, Default)]
pub struct InferenceContextRare {
    /// Type mapper for inferences from return types (if any)
    pub return_mapper: MapperId,
    /// Type mapper for inferences from return types of outer function (if any)
    pub outer_return_mapper: MapperId,
    /// Inferred type parameters for function result
    pub inferred_type_parameters: Vec<TypeId>,
    // PORT: slice identity of `inferred_type_parameters` (see
    // `Signature::type_parameters_origin`); 0 while the list is empty.
    pub inferred_type_parameters_origin: u32,
    pub intra_expression_inference_sites: Vec<IntraExpressionInferenceSite>,
}

impl InferenceContext {
    /// Go `n.returnMapper`.
    #[must_use]
    pub fn return_mapper(&self) -> MapperId {
        self.rare
            .as_ref()
            .map_or(MapperId::NIL, |r| r.return_mapper)
    }

    /// Go `n.outerReturnMapper`.
    #[must_use]
    pub fn outer_return_mapper(&self) -> MapperId {
        self.rare
            .as_ref()
            .map_or(MapperId::NIL, |r| r.outer_return_mapper)
    }

    /// Go `n.inferredTypeParameters`.
    #[must_use]
    pub fn inferred_type_parameters(&self) -> &[TypeId] {
        self.rare
            .as_ref()
            .map_or(&[], |r| &r.inferred_type_parameters)
    }

    /// The slice identity of `inferred_type_parameters` (0 while empty).
    #[must_use]
    pub fn inferred_type_parameters_origin(&self) -> u32 {
        self.rare
            .as_ref()
            .map_or(0, |r| r.inferred_type_parameters_origin)
    }

    /// Go `n.intraExpressionInferenceSites`.
    #[must_use]
    pub fn intra_expression_inference_sites(&self) -> &[IntraExpressionInferenceSite] {
        self.rare
            .as_ref()
            .map_or(&[], |r| &r.intra_expression_inference_sites)
    }

    /// The rare fields for a write. Makes the box on the first write.
    pub fn rare_mut(&mut self) -> &mut InferenceContextRare {
        self.rare.get_or_insert_default()
    }
}

// PORT: `Default` exists only for the dummy entry at index 0 of
// `Checker::inference_contexts`. Go never has a nil `compareTypes`, so the
// placeholder comparer panics like a call of a nil Go func.
impl Default for InferenceContext {
    fn default() -> Self {
        InferenceContext {
            inferences: Box::default(),
            signature: SignatureId::NIL,
            flags: InferenceFlags::NONE,
            compare_types: nil_type_comparer(),
            mapper: MapperId::NIL,
            non_fixing_mapper: MapperId::NIL,
            rare: None,
        }
    }
}

// Go: checker/checker.go:293 InferenceInfo
// PORT: Go `*InferenceInfo` is an index into `InferenceContext::inferences`.
// PERF (infermem1): 32 bytes (asserted below), not 72. The two candidate
// lists are in one box that the second candidate makes (typebox: about 6M
// infos, under a third of them with candidates). The first candidate is
// kept inline in `first_candidate`, so a single candidate needs no box and
// no list (inferfast1). `candidates()` and `contra_candidates()` give Go's
// lists.
#[derive(Clone, Debug, Default)]
pub struct InferenceInfo {
    /// Type parameter for which inferences are being made
    pub type_parameter: TypeId,
    /// Go `candidates` and `contraCandidates` when they hold more than one
    /// candidate, else `None`. Written only through `push_candidate`,
    /// `clear_candidates` and a copy (`clone_inference_info`, `Clone`).
    pub(super) candidate_lists: Option<Box<InferenceCandidates>>,
    /// The one candidate while `candidate_lists` is `None` (NIL when there
    /// is none). `first_is_contra` tells its list.
    pub(super) first_candidate: TypeId,
    pub(super) first_is_contra: bool,
    /// Cache for resolved inferred type
    pub inferred_type: TypeId,
    /// Priority of current inference set
    pub priority: InferencePriority,
    /// True if all inferences are to top level occurrences
    pub top_level: bool,
    /// True if inferences are fixed
    pub is_fixed: bool,
    /// Implied arity (or -1)
    pub implied_arity: i32,
}

// 32-bit targets (wasm32) have smaller pointers and do not check this.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<InferenceInfo>() == 32);

/// The candidate lists of an `InferenceInfo`.
#[derive(Clone, Debug, Default)]
pub struct InferenceCandidates {
    /// Candidates in covariant positions in decreasing depth order
    pub candidates: Vec<TypeId>,
    /// Candidates in contravariant positions
    pub contra_candidates: Vec<TypeId>,
}

impl InferenceInfo {
    /// Go `info.candidates`.
    #[inline]
    #[must_use]
    pub fn candidates(&self) -> &[TypeId] {
        match &self.candidate_lists {
            Some(l) => &l.candidates,
            None if self.first_candidate.is_some() && !self.first_is_contra => {
                std::slice::from_ref(&self.first_candidate)
            }
            None => &[],
        }
    }

    /// Go `info.contraCandidates`.
    #[inline]
    #[must_use]
    pub fn contra_candidates(&self) -> &[TypeId] {
        match &self.candidate_lists {
            Some(l) => &l.contra_candidates,
            None if self.first_candidate.is_some() && self.first_is_contra => {
                std::slice::from_ref(&self.first_candidate)
            }
            None => &[],
        }
    }

    /// Go `info.candidates = append(info.candidates, t)`, or
    /// `info.contraCandidates` when `contra`. The first candidate goes
    /// inline; the second moves both into the box.
    #[inline]
    pub fn push_candidate(&mut self, t: TypeId, contra: bool) {
        // A nil first candidate would read as no candidate. Go appends
        // only inferred source types, which are never nil.
        debug_assert!(t.is_some(), "nil inference candidate");
        if self.candidate_lists.is_none() {
            if self.first_candidate.is_nil() {
                self.first_candidate = t;
                self.first_is_contra = contra;
                return;
            }
            self.spill_first_candidate();
        }
        let lists = self.candidate_lists.as_mut().unwrap();
        if contra {
            lists.contra_candidates.push(t);
        } else {
            lists.candidates.push(t);
        }
    }

    /// Moves the inline candidate into a new box.
    #[cold]
    fn spill_first_candidate(&mut self) {
        let mut lists = Box::<InferenceCandidates>::default();
        let first = std::mem::take(&mut self.first_candidate);
        if self.first_is_contra {
            lists.contra_candidates.push(first);
        } else {
            lists.candidates.push(first);
        }
        self.candidate_lists = Some(lists);
    }

    /// Go `info.candidates = nil; info.contraCandidates = nil`.
    #[inline]
    pub fn clear_candidates(&mut self) {
        self.candidate_lists = None;
        self.first_candidate = TypeId::NIL;
    }
}

// Go: checker/checker.go:325 IntraExpressionInferenceSite
#[derive(Clone, Copy, Debug, Default)]
pub struct IntraExpressionInferenceSite {
    pub node: Node,
    pub t: TypeId,
}

impl<'a> Checker<'a> {
    // Go: checker/inference.go:1262 newInferenceContext
    pub fn new_inference_context(
        &mut self,
        type_parameters: &[TypeId],
        signature: SignatureId,
        flags: InferenceFlags,
        compare_types: Option<TypeComparer>,
    ) -> InferenceContextId {
        let compare_types = match compare_types {
            Some(compare_types) => compare_types,
            None => self.compare_types_assignable.clone(),
        };
        let inferences: Vec<InferenceInfo> = type_parameters
            .iter()
            .map(|&tp| new_inference_info(tp))
            .collect();
        self.new_inference_context_worker(inferences, signature, flags, compare_types)
    }

    /// Go `c.newInferenceContext(signature.TypeParameters(), signature, flags, nil)`.
    /// PERF: the inference list is made from the signature's type parameters
    /// in place, without a copy of the list.
    pub fn new_inference_context_of_signature(
        &mut self,
        signature: SignatureId,
        flags: InferenceFlags,
    ) -> InferenceContextId {
        let compare_types = self.compare_types_assignable.clone();
        let inferences: Vec<InferenceInfo> = self
            .sig(signature)
            .type_parameters
            .iter()
            .map(|&tp| new_inference_info(tp))
            .collect();
        self.new_inference_context_worker(inferences, signature, flags, compare_types)
    }

    // Go: checker/inference.go:1269 cloneInferenceContext
    pub fn clone_inference_context(
        &mut self,
        n: InferenceContextId,
        extra_flags: InferenceFlags,
    ) -> InferenceContextId {
        if n.is_nil() {
            return InferenceContextId::NIL;
        }
        let (inferences, signature, flags, compare_types) = {
            let ctx = self.inference_context(n);
            (
                ctx.inferences
                    .iter()
                    .map(clone_inference_info)
                    .collect::<Vec<_>>(),
                ctx.signature,
                ctx.flags | extra_flags,
                ctx.compare_types.clone(),
            )
        };
        self.new_inference_context_worker(inferences, signature, flags, compare_types)
    }

    // Go: checker/inference.go:1276 cloneInferredPartOfContext
    pub fn clone_inferred_part_of_context(&mut self, n: InferenceContextId) -> InferenceContextId {
        let count = self.inference_context(n).inferences.len();
        // PERF: Go filters the info pointers, then clones each kept info.
        // The port clones each kept info once (`clone_inference_info` is a
        // field-by-field clone), with no second copy of the list.
        let mut inferences: Vec<InferenceInfo> = Vec::new();
        for i in 0..count {
            if self.has_inference_candidates(n, i) {
                inferences.push(clone_inference_info(
                    &self.inference_context(n).inferences[i],
                ));
            }
        }
        if inferences.is_empty() {
            return InferenceContextId::NIL;
        }
        let (signature, flags, compare_types) = {
            let ctx = self.inference_context(n);
            (ctx.signature, ctx.flags, ctx.compare_types.clone())
        };
        self.new_inference_context_worker(inferences, signature, flags, compare_types)
    }

    // Go: checker/inference.go:1284 newInferenceContextWorker
    pub fn new_inference_context_worker(
        &mut self,
        inferences: Vec<InferenceInfo>,
        signature: SignatureId,
        flags: InferenceFlags,
        compare_types: TypeComparer,
    ) -> InferenceContextId {
        let n = InferenceContextId(self.inference_contexts.len() as u32);
        // PERF: every field is set here. `..InferenceContext::default()`
        // would allocate the nil comparer (an `Rc`) and drop it again.
        self.inference_contexts.push(InferenceContext {
            inferences: inferences.into_boxed_slice(),
            signature,
            flags,
            compare_types,
            mapper: MapperId::NIL,
            non_fixing_mapper: MapperId::NIL,
            rare: None,
        });
        let mapper = self.new_inference_type_mapper(n, true /*fixing*/);
        self.inference_context_mut(n).mapper = mapper;
        let non_fixing_mapper = self.new_inference_type_mapper(n, false /*fixing*/);
        self.inference_context_mut(n).non_fixing_mapper = non_fixing_mapper;
        n
    }

    // Go: checker/inference.go:1296 addIntraExpressionInferenceSite
    pub fn add_intra_expression_inference_site(
        &mut self,
        n: InferenceContextId,
        node: Node,
        t: TypeId,
    ) {
        self.inference_context_mut(n)
            .rare_mut()
            .intra_expression_inference_sites
            .push(IntraExpressionInferenceSite { node, t });
    }

    // We collect intra-expression inference sites within object and array literals to handle cases where
    // inferred types flow between context sensitive element expressions. For example:
    //
    //	declare function foo<T>(arg: [(n: number) => T, (x: T) => void]): void;
    //	foo([_a => 0, n => n.toFixed()]);
    //
    // Above, both arrow functions in the tuple argument are context sensitive, thus both are omitted from the
    // pass that collects inferences from the non-context sensitive parts of the arguments. In the subsequent
    // pass where nothing is omitted, we need to commit to an inference for T in order to contextually type the
    // parameter in the second arrow function, but we want to first infer from the return type of the first
    // arrow function. This happens automatically when the arrow functions are discrete arguments (because we
    // infer from each argument before processing the next), but when the arrow functions are elements of an
    // object or array literal, we need to perform intra-expression inferences early.
    // Go: checker/inference.go:1313 inferFromIntraExpressionSites
    pub fn infer_from_intra_expression_sites(&mut self, n: InferenceContextId) {
        // PORT: Go ranges over the slice header taken at loop start; the clone
        // keeps that behavior when inference appends new sites.
        let sites = self
            .inference_context(n)
            .intra_expression_inference_sites()
            .to_vec();
        for site in sites {
            let contextual_type = if is_method_declaration(self.ast, site.node) {
                self.get_contextual_type_for_object_literal_method(
                    site.node,
                    ContextFlags::NO_CONSTRAINTS,
                )
            } else {
                self.get_contextual_type(site.node, ContextFlags::NO_CONSTRAINTS)
            };
            if contextual_type.is_some() {
                self.infer_types(n, site.t, contextual_type, InferencePriority::NONE, false);
            }
        }
        if let Some(rare) = &mut self.inference_context_mut(n).rare {
            rare.intra_expression_inference_sites = Vec::new();
        }
    }

    // Go: checker/inference.go:1328 getInferredType
    pub fn get_inferred_type(&mut self, n: InferenceContextId, index: i32) -> TypeId {
        let index = index as usize;
        if self.inference_context(n).inferences[index]
            .inferred_type
            .is_nil()
        {
            let type_parameter = self.inference_context(n).inferences[index].type_parameter;
            if type_parameter == self.error_type {
                return type_parameter;
            }
            let mut inferred_type = TypeId::NIL;
            let mut fallback_type = TypeId::NIL;
            let signature = self.inference_context(n).signature;
            let n_flags = self.inference_context(n).flags;
            if signature.is_some() {
                let mut inferred_covariant_type = TypeId::NIL;
                if !self.inference_context(n).inferences[index]
                    .candidates()
                    .is_empty()
                {
                    inferred_covariant_type = self.get_covariant_inference(n, index, signature);
                }
                let mut inferred_contravariant_type = TypeId::NIL;
                if !self.inference_context(n).inferences[index]
                    .contra_candidates()
                    .is_empty()
                {
                    inferred_contravariant_type = self.get_contravariant_inference(n, index);
                }
                if inferred_covariant_type.is_some() || inferred_contravariant_type.is_some() {
                    // If we have both co- and contra-variant inferences, we prefer the co-variant inference if it is not 'never',
                    // all co-variant inferences are assignable to it (i.e. it isn't one of a conflicting set of candidates), it is
                    // assignable to some contra-variant inference, and no other type parameter is constrained to this type parameter
                    // and has inferences that would conflict. Otherwise, we prefer the contra-variant inference.
                    // Similarly ignore co-variant `any` inference when both are available as almost everything is assignable to it
                    // and it would spoil the overall inference.
                    let prefer_covariant_type = inferred_covariant_type.is_some()
                        && (inferred_contravariant_type.is_nil()
                            || !self
                                .ty(inferred_covariant_type)
                                .flags
                                .intersects(TypeFlags::NEVER | TypeFlags::ANY)
                                && {
                                    // PORT: perf. The snapshot (Go ranges over
                                    // the slice) lives on the stack up to 8.
                                    let contra_candidates: SmallVec<[TypeId; 8]> =
                                        SmallVec::from_slice(
                                            self.inference_context(n).inferences[index]
                                                .contra_candidates(),
                                        );
                                    let mut some = false;
                                    for t in contra_candidates {
                                        if self.is_type_assignable_to(inferred_covariant_type, t) {
                                            some = true;
                                            break;
                                        }
                                    }
                                    some
                                }
                                && {
                                    let count = self.inference_context(n).inferences.len();
                                    let mut every = true;
                                    for j in 0..count {
                                        let other_type_parameter =
                                            self.inference_context(n).inferences[j].type_parameter;
                                        let ok = j != index
                                            && self.get_constraint_of_type_parameter(
                                                other_type_parameter,
                                            ) != type_parameter
                                            || {
                                                let other_candidates: SmallVec<[TypeId; 8]> =
                                                    SmallVec::from_slice(
                                                        self.inference_context(n).inferences[j]
                                                            .candidates(),
                                                    );
                                                let mut all = true;
                                                for t in other_candidates {
                                                    if !self.is_type_assignable_to(
                                                        t,
                                                        inferred_covariant_type,
                                                    ) {
                                                        all = false;
                                                        break;
                                                    }
                                                }
                                                all
                                            };
                                        if !ok {
                                            every = false;
                                            break;
                                        }
                                    }
                                    every
                                });
                    if prefer_covariant_type {
                        inferred_type = inferred_covariant_type;
                        fallback_type = inferred_contravariant_type;
                    } else {
                        inferred_type = inferred_contravariant_type;
                        fallback_type = inferred_covariant_type;
                    }
                } else if n_flags.intersects(InferenceFlags::NO_DEFAULT) {
                    // We use silentNeverType as the wildcard that signals no inferences.
                    inferred_type = self.silent_never_type;
                } else {
                    // Infer either the default or the empty object type when no inferences were
                    // made. It is important to remember that in this case, inference still
                    // succeeds, meaning there is no error for not having inference candidates. An
                    // inference error only occurs when there are *conflicting* candidates, i.e.
                    // candidates with no common supertype.
                    let default_type = self.get_default_from_type_parameter(type_parameter);
                    if default_type.is_some() {
                        // Instantiate the default type. Any forward reference to a type
                        // parameter should be instantiated to the empty object type.
                        let backreference_mapper = self.new_backreference_mapper(n, index as i32);
                        let non_fixing_mapper = self.inference_context(n).non_fixing_mapper;
                        let mapper =
                            self.merge_type_mappers(backreference_mapper, non_fixing_mapper);
                        inferred_type = self.instantiate_type(default_type, mapper);
                    }
                }
            } else {
                inferred_type = self.get_type_from_inference(n, index);
            }
            self.inference_context_mut(n).inferences[index].inferred_type = inferred_type;
            if self.inference_context(n).inferences[index]
                .inferred_type
                .is_nil()
            {
                let t = self.unknown_type;
                self.inference_context_mut(n).inferences[index].inferred_type = t;
            }
            let constraint = self.get_constraint_of_type_parameter(type_parameter);
            if constraint.is_some() {
                let non_fixing_mapper = self.inference_context(n).non_fixing_mapper;
                let instantiated_constraint = self.instantiate_type(constraint, non_fixing_mapper);
                let compare_types = self.inference_context(n).compare_types.clone();
                // A pure return type inference is still filtered in a recursive call resolution, whose result can become the type of the enclosing declaration.
                // (ts#64530, Go N' inference.go:1393)
                if inferred_type.is_some()
                    && (!self
                        .inference_context(n)
                        .flags
                        .intersects(InferenceFlags::NO_CONSTRAINT_CHECKS)
                        || self.inference_context(n).inferences[index].priority
                            == InferencePriority::RETURN_TYPE)
                {
                    let constraint_with_this = self.get_type_with_this_argument(
                        instantiated_constraint,
                        inferred_type,
                        false,
                    );
                    if (*compare_types)(self, inferred_type, constraint_with_this, false)
                        == Ternary::FALSE
                    {
                        let mut filtered_by_constraint = TypeId::NIL;
                        if self.inference_context(n).inferences[index].priority
                            == InferencePriority::RETURN_TYPE
                        {
                            // If we have a pure return type inference, we may succeed by removing constituents of the inferred type
                            // that aren't assignable to the constraint type (pure return type inferences are speculation anyway).
                            let cmp = compare_types.clone();
                            filtered_by_constraint = self.map_type(
                                inferred_type,
                                &mut |c: &mut Checker, t: TypeId| -> TypeId {
                                    if (*cmp)(c, t, constraint_with_this, false) != Ternary::FALSE {
                                        t
                                    } else {
                                        c.never_type
                                    }
                                },
                            );
                        }
                        inferred_type = if filtered_by_constraint.is_some()
                            && !self
                                .ty(filtered_by_constraint)
                                .flags
                                .intersects(TypeFlags::NEVER)
                        {
                            filtered_by_constraint
                        } else {
                            TypeId::NIL
                        };
                    }
                }
                if inferred_type.is_nil() {
                    // If the fallback type satisfies the constraint, we pick it. Otherwise, we pick the constraint.
                    let fallback_satisfies = fallback_type.is_some() && {
                        let fallback_with_this = self.get_type_with_this_argument(
                            instantiated_constraint,
                            fallback_type,
                            false,
                        );
                        (*compare_types)(self, fallback_type, fallback_with_this, false)
                            != Ternary::FALSE
                    };
                    inferred_type = if fallback_satisfies {
                        fallback_type
                    } else {
                        instantiated_constraint
                    };
                }
                self.inference_context_mut(n).inferences[index].inferred_type = inferred_type;
            }
            self.clear_active_mapper_caches();
        }
        self.inference_context(n).inferences[index].inferred_type
    }

    // Go: checker/inference.go:1418 getInferredTypes
    pub fn get_inferred_types(&mut self, n: InferenceContextId) -> Vec<TypeId> {
        let count = self.inference_context(n).inferences.len();
        let mut result = vec![TypeId::NIL; count];
        for i in 0..count {
            result[i] = self.get_inferred_type(n, i as i32);
        }
        result
    }

    /// `get_inferred_types` in a list that lives on the stack up to 4 types.
    /// PERF: for callers that only read the list.
    pub fn get_inferred_type_list(&mut self, n: InferenceContextId) -> SmallVec<[TypeId; 4]> {
        let count = self.inference_context(n).inferences.len();
        let mut result: SmallVec<[TypeId; 4]> = SmallVec::with_capacity(count);
        for i in 0..count {
            result.push(self.get_inferred_type(n, i as i32));
        }
        result
    }

    // Go: checker/inference.go:1426 getMapperFromContext
    pub fn get_mapper_from_context(&self, n: InferenceContextId) -> MapperId {
        if n.is_nil() {
            return MapperId::NIL;
        }
        self.inference_context(n).mapper
    }

    // Return a type mapper that combines the context's return mapper with a mapper that erases any additional type parameters
    // to their inferences at the time of creation.
    // Go: checker/inference.go:1435 createOuterReturnMapper
    pub fn create_outer_return_mapper(&mut self, context: InferenceContextId) -> MapperId {
        if self
            .inference_context(context)
            .outer_return_mapper()
            .is_nil()
        {
            let cloned = self.clone_inference_context(context, InferenceFlags::NONE);
            let mut mapper = self.inference_context(cloned).mapper;
            let return_mapper = self.inference_context(context).return_mapper();
            if return_mapper.is_some() {
                mapper = self.new_merged_type_mapper(return_mapper, mapper);
            }
            self.inference_context_mut(context)
                .rare_mut()
                .outer_return_mapper = mapper;
        }
        self.inference_context(context).outer_return_mapper()
    }

    // Go: checker/inference.go:1446 getCovariantInference
    pub fn get_covariant_inference(
        &mut self,
        n: InferenceContextId,
        inference: usize,
        signature: SignatureId,
    ) -> TypeId {
        // PORT: perf. The candidate snapshot lives on the stack up to 8.
        let (inference_candidates, type_parameter, top_level, is_fixed, priority) = {
            let info = &self.inference_context(n).inferences[inference];
            (
                SmallVec::<[TypeId; 8]>::from_slice(info.candidates()),
                info.type_parameter,
                info.top_level,
                info.is_fixed,
                info.priority,
            )
        };
        // Extract all object and array literal types and replace them with a single widened and normalized type.
        let candidates = self.union_object_and_array_literal_candidates(&inference_candidates);
        // We widen inferred literal types if
        // all inferences were made to top-level occurrences of the type parameter, and
        // the type parameter has no constraint or its constraint includes no primitive or literal types, and
        // the type parameter was fixed during inference or does not occur at top-level in the return type.
        let primitive_constraint = self.has_primitive_constraint(type_parameter)
            || self.is_const_type_variable(type_parameter, 0);
        let widen_literal_types = !primitive_constraint
            && top_level
            && (is_fixed
                || !self.is_type_parameter_at_top_level_in_return_type(signature, type_parameter));
        // PERF: the candidate lists are temporaries, so they live on the
        // stack up to 8 types.
        let base_candidates: SmallVec<[TypeId; 8]> = if primitive_constraint {
            candidates
                .iter()
                .map(|&t| self.get_regular_type_of_literal_type(t))
                .collect()
        } else if widen_literal_types {
            candidates
                .iter()
                .map(|&t| self.get_widened_literal_type(t))
                .collect()
        } else {
            candidates
        };
        // If all inferences were made from a position that implies a combined result, infer a union type.
        // Otherwise, infer a common supertype.
        let unwidened_type = if priority.intersects(InferencePriority::PRIORITY_IMPLIES_COMBINATION)
        {
            // SUBMILLI INTERVENTION (D-924): an inference's union holds no
            // value of the program (the arguments are related to the
            // instantiated signature): it notes no absorbed member
            // (`profile::absorbed`);
            // Go: checker/inference.go:getCovariantInference.
            self.with_absorbing_held(|c| {
                c.get_union_type_ex(&base_candidates, UnionReduction::SUBTYPE, None, TypeId::NIL)
            })
        } else {
            self.get_common_supertype(&base_candidates)
        };
        self.get_widened_type(unwidened_type)
    }

    // Go: checker/inference.go:1475 getContravariantInference
    pub fn get_contravariant_inference(
        &mut self,
        n: InferenceContextId,
        inference: usize,
    ) -> TypeId {
        // PORT: perf. The candidate snapshot lives on the stack up to 8.
        let (priority, contra_candidates) = {
            let info = &self.inference_context(n).inferences[inference];
            (
                info.priority,
                SmallVec::<[TypeId; 8]>::from_slice(info.contra_candidates()),
            )
        };
        if priority.intersects(InferencePriority::PRIORITY_IMPLIES_COMBINATION) {
            return self.get_intersection_type(&contra_candidates);
        }
        self.get_common_subtype(&contra_candidates)
    }
}

// Go: checker/inference.go:1638 newInferenceInfo
pub fn new_inference_info(type_parameter: TypeId) -> InferenceInfo {
    InferenceInfo {
        type_parameter,
        priority: InferencePriority::MAX_VALUE,
        top_level: true,
        implied_arity: -1,
        ..InferenceInfo::default()
    }
}

// Go: checker/inference.go:1642 cloneInferenceInfo
pub fn clone_inference_info(info: &InferenceInfo) -> InferenceInfo {
    InferenceInfo {
        type_parameter: info.type_parameter,
        candidate_lists: info.candidate_lists.clone(),
        first_candidate: info.first_candidate,
        first_is_contra: info.first_is_contra,
        inferred_type: info.inferred_type,
        priority: info.priority,
        top_level: info.top_level,
        is_fixed: info.is_fixed,
        implied_arity: info.implied_arity,
    }
}

impl<'a> Checker<'a> {
    // PORT: Go package function over `[]*InferenceInfo`; takes the context
    // that owns the list.
    // Go: checker/inference.go:1655 clearCachedInferences
    pub fn clear_cached_inferences(&mut self, inferences: InferenceContextId) {
        for inference in &mut self.inference_context_mut(inferences).inferences {
            if !inference.is_fixed {
                inference.inferred_type = TypeId::NIL;
            }
        }
    }

    // PORT: Go package function over one `*InferenceInfo`; takes
    // (context, index).
    // Go: checker/inference.go:1663 hasInferenceCandidates
    pub fn has_inference_candidates(&self, n: InferenceContextId, info: usize) -> bool {
        let info = &self.inference_context(n).inferences[info];
        !info.candidates().is_empty() || !info.contra_candidates().is_empty()
    }

    // Go: checker/inference.go:1667 hasInferenceCandidatesOrDefault
    pub fn has_inference_candidates_or_default(&self, n: InferenceContextId, info: usize) -> bool {
        self.has_inference_candidates(n, info)
            || has_type_parameter_default(
                self.ast,
                self,
                self.inference_context(n).inferences[info].type_parameter,
            )
    }
}

// PORT: Go package function `hasTypeParameterDefault` in inference.go has the
// same name as the method `(*Checker).hasTypeParameterDefault`
// (checker.go:21847, `Checker::has_type_parameter_default`). It is a free
// function that takes the checker for type and symbol data, so the two
// names do not collide.
// Go: checker/inference.go:1671 hasTypeParameterDefault
pub fn has_type_parameter_default(ast: &Ast, c: &Checker, tp: TypeId) -> bool {
    let symbol = c.ty(tp).symbol;
    if symbol.is_some() {
        for &d in &c.sym(symbol).declarations {
            if is_type_parameter_declaration(ast, d) && d.default_type(ast).is_some() {
                return true;
            }
        }
    }
    false
}

impl<'a> Checker<'a> {
    // PORT: Go package function over two `[]*InferenceInfo`; takes the
    // contexts that own the lists.
    // Go: checker/inference.go:1682 hasOverlappingInferences
    pub fn has_overlapping_inferences(&self, a: InferenceContextId, b: InferenceContextId) -> bool {
        for i in 0..self.inference_context(a).inferences.len() {
            if self.has_inference_candidates(a, i) && self.has_inference_candidates(b, i) {
                return true;
            }
        }
        false
    }

    // PORT: Go stores the same `*InferenceInfo` in both lists. Rust copies the
    // value. Go callers drop the source list right after the merge, so no
    // later write can observe the difference.
    // Go: checker/inference.go:1691 mergeInferences
    pub fn merge_inferences(&mut self, target: InferenceContextId, source: InferenceContextId) {
        for i in 0..self.inference_context(target).inferences.len() {
            if !self.has_inference_candidates(target, i) && self.has_inference_candidates(source, i)
            {
                let info = self.inference_context(source).inferences[i].clone();
                self.inference_context_mut(target).inferences[i] = info;
            }
        }
    }
}
