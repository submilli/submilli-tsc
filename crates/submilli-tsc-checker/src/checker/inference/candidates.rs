//! Picks among candidates: supertypes, subtypes, literal widening, and types that
//! cannot be related.

use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/inference.go:1196 typesDefinitelyUnrelated
    pub fn types_definitely_unrelated(&mut self, source: TypeId, target: TypeId) -> bool {
        // Two tuple types with incompatible arities are definitely unrelated.
        // Two object types that each have a property that is unmatched in the other are definitely unrelated.
        if self.is_tuple_type(source) && self.is_tuple_type(target) {
            return self.tuple_types_definitely_unrelated(source, target);
        }
        self.get_unmatched_property(
            source, target, false, /*requireOptionalProperties*/
            true,  /*matchDiscriminantProperties*/
        )
        .is_some()
            && self
                .get_unmatched_property(
                    target, source, false, /*requireOptionalProperties*/
                    false, /*matchDiscriminantProperties*/
                )
                .is_some()
    }

    // PORT: Go package function; reads type data, so it is a `Checker` method.
    // Go: checker/inference.go:1206 tupleTypesDefinitelyUnrelated
    pub fn tuple_types_definitely_unrelated(&self, source: TypeId, target: TypeId) -> bool {
        let s = self.target_tuple_type(source);
        let t = self.target_tuple_type(target);
        !t.combined_flags.intersects(ElementFlags::VARIADIC) && t.min_length > s.min_length
            || !t.combined_flags.intersects(ElementFlags::VARIABLE)
                && (s.combined_flags.intersects(ElementFlags::VARIABLE)
                    || t.fixed_length < s.fixed_length)
    }

    // Go: checker/inference.go:1213 isTupleTypeStructureMatching
    pub fn is_tuple_type_structure_matching(&self, t1: TypeId, t2: TypeId) -> bool {
        if self.get_type_reference_arity(t1) != self.get_type_reference_arity(t2) {
            return false;
        }
        let infos1 = &self.target_tuple_type(t1).element_infos;
        let infos2 = &self.target_tuple_type(t2).element_infos;
        for (i, e) in infos1.iter().enumerate() {
            if (e.flags & ElementFlags::VARIABLE) != (infos2[i].flags & ElementFlags::VARIABLE) {
                return false;
            }
        }
        true
    }

    // Go: checker/inference.go:1225 isTypeOrBaseIdenticalTo
    pub fn is_type_or_base_identical_to(&mut self, s: TypeId, t: TypeId) -> bool {
        if t == self.missing_type {
            return s == t;
        }
        self.is_type_identical_to(s, t)
            || self.ty(t).flags.intersects(TypeFlags::STRING)
                && self.ty(s).flags.intersects(TypeFlags::STRING_LITERAL)
            || self.ty(t).flags.intersects(TypeFlags::NUMBER)
                && self.ty(s).flags.intersects(TypeFlags::NUMBER_LITERAL)
    }

    // Go: checker/inference.go:1234 isTypeCloselyMatchedBy
    pub fn is_type_closely_matched_by(&self, s: TypeId, t: TypeId) -> bool {
        let st = self.ty(s);
        let tt = self.ty(t);
        st.flags.intersects(TypeFlags::OBJECT)
            && tt.flags.intersects(TypeFlags::OBJECT)
            && st.symbol.is_some()
            && st.symbol == tt.symbol
            || match (&st.alias, &tt.alias) {
                (Some(sa), Some(ta)) => !sa.type_arguments.is_empty() && sa.symbol == ta.symbol,
                _ => false,
            }
    }

    // Create an object with properties named in the string literal type. Every property has type `any`.
    // Go: checker/inference.go:1240 createEmptyObjectTypeFromStringLiteral
    pub fn create_empty_object_type_from_string_literal(&mut self, t: TypeId) -> TypeId {
        let members = self.symbols.new_table();
        let distributed = self.ty(t).distributed();
        for t in distributed {
            if !self.ty(t).flags.intersects(TypeFlags::STRING_LITERAL) {
                continue;
            }
            let name = self.get_string_literal_value(t);
            let name = self.ast.names.intern(&name);
            let literal_prop = self.new_symbol(SymbolFlags::PROPERTY, name);
            let any_type = self.any_type;
            self.value_symbol_links
                .get_by_id(&self.symbols, literal_prop)
                .resolved_type = any_type;
            let t_symbol = self.ty(t).symbol;
            if t_symbol.is_some() {
                let (declarations, value_declaration) = {
                    let sym = self.sym(t_symbol);
                    (sym.declarations.clone(), sym.value_declaration)
                };
                let lp = self.sym_mut(literal_prop);
                lp.declarations = declarations;
                lp.value_declaration = value_declaration;
            }
            self.symbols.set(members, &name, literal_prop);
        }
        let mut index_infos: Vec<IndexInfoId> = Vec::new();
        if self.ty(t).flags.intersects(TypeFlags::STRING) {
            let (string_type, empty_object_type) = (self.string_type, self.empty_object_type);
            index_infos = vec![self.new_index_info(
                string_type,
                empty_object_type,
                false, /*isReadonly*/
                Node::NIL,
                &[],
            )];
        }
        self.new_anonymous_type(SymbolId::NIL, members, &[], &[], &index_infos)
    }

    // Go: checker/inference.go:1482 unionObjectAndArrayLiteralCandidates
    pub fn union_object_and_array_literal_candidates(
        &mut self,
        candidates: &[TypeId],
    ) -> SmallVec<[TypeId; 8]> {
        if candidates.len() > 1 {
            let object_literals: SmallVec<[TypeId; 8]> = candidates
                .iter()
                .copied()
                .filter(|&t| self.is_object_or_array_literal_type(t))
                .collect();
            if !object_literals.is_empty() {
                // SUBMILLI INTERVENTION (D-924): an inference's union holds no
                // value of the program (the arguments are related to the
                // instantiated signature): it notes no absorbed member
                // (`profile::absorbed`);
                // Go: checker/inference.go:unionObjectAndArrayLiteralCandidates.
                let literals_type = self.with_absorbing_held(|c| {
                    c.get_union_type_ex(
                        &object_literals,
                        UnionReduction::SUBTYPE,
                        None,
                        TypeId::NIL,
                    )
                });
                let mut non_literal_types: SmallVec<[TypeId; 8]> = candidates
                    .iter()
                    .copied()
                    .filter(|&t| !self.is_object_or_array_literal_type(t))
                    .collect();
                non_literal_types.push(literals_type);
                return non_literal_types;
            }
        }
        SmallVec::from_slice(candidates)
    }

    // Go: checker/inference.go:1494 hasPrimitiveConstraint
    pub fn has_primitive_constraint(&mut self, t: TypeId) -> bool {
        let mut constraint = self.get_constraint_of_type_parameter(t);
        if constraint.is_some() {
            if self.ty(constraint).flags.intersects(TypeFlags::CONDITIONAL) {
                constraint = self.get_default_constraint_of_conditional_type(constraint);
            }
            return self.maybe_type_of_kind(
                constraint,
                TypeFlags::PRIMITIVE
                    | TypeFlags::INDEX
                    | TypeFlags::TEMPLATE_LITERAL
                    | TypeFlags::STRING_MAPPING,
            );
        }
        false
    }

    // Go: checker/inference.go:1505 isTypeParameterAtTopLevel
    pub fn is_type_parameter_at_top_level(&mut self, t: TypeId, tp: TypeId, depth: i32) -> bool {
        if t == tp {
            return true;
        }
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            for i in 0..self.ty(t).types().len() {
                let u = self.type_at(t, i);
                if self.is_type_parameter_at_top_level(u, tp, depth) {
                    return true;
                }
            }
        }
        if depth < 3 && self.ty(t).flags.intersects(TypeFlags::CONDITIONAL) {
            let true_type = self.get_true_type_from_conditional_type(t);
            if self.is_type_parameter_at_top_level(true_type, tp, depth + 1) {
                return true;
            }
            let false_type = self.get_false_type_from_conditional_type(t);
            if self.is_type_parameter_at_top_level(false_type, tp, depth + 1) {
                return true;
            }
        }
        false
    }

    // Go: checker/inference.go:1513 isTypeParameterAtTopLevelInReturnType
    pub fn is_type_parameter_at_top_level_in_return_type(
        &mut self,
        signature: SignatureId,
        type_parameter: TypeId,
    ) -> bool {
        let type_predicate = self.get_type_predicate_of_signature(signature);
        if type_predicate.is_some() {
            let pt = self.pred(type_predicate).t;
            return pt.is_some() && self.is_type_parameter_at_top_level(pt, type_parameter, 0);
        }
        let return_type = self.get_return_type_of_signature(signature);
        self.is_type_parameter_at_top_level(return_type, type_parameter, 0)
    }

    // Go: checker/inference.go:1521 getTypeFromInference
    pub fn get_type_from_inference(&mut self, n: InferenceContextId, inference: usize) -> TypeId {
        // PORT: perf. The candidate snapshots live on the stack up to 8.
        let (candidates, contra_candidates) = {
            let info = &self.inference_context(n).inferences[inference];
            (
                SmallVec::<[TypeId; 8]>::from_slice(info.candidates()),
                SmallVec::<[TypeId; 8]>::from_slice(info.contra_candidates()),
            )
        };
        if !candidates.is_empty() {
            // SUBMILLI INTERVENTION (D-924): an inference's union holds no
            // value of the program (the arguments are related to the
            // instantiated signature): it notes no absorbed member
            // (`profile::absorbed`);
            // Go: checker/inference.go:getTypeFromInference.
            return self.with_absorbing_held(|c| {
                c.get_union_type_ex(&candidates, UnionReduction::SUBTYPE, None, TypeId::NIL)
            });
        }
        if !contra_candidates.is_empty() {
            return self.get_intersection_type(&contra_candidates);
        }
        TypeId::NIL
    }

    // PORT: Go package function that returns a nil-able `*InferenceInfo`. It
    // reads inference data, so it is a `Checker` method returning the index
    // into `inference_contexts[n.inferences].inferences`, or `None` for nil.
    // `InferenceState::inferences` is the `InferenceContextId` whose list Go
    // passes to `inferTypes`.
    // Go: checker/inference.go:1531 getInferenceInfoForType
    pub fn get_inference_info_for_type(&self, n: &InferenceState, t: TypeId) -> Option<usize> {
        if self.ty(t).flags.intersects(TypeFlags::TYPE_VARIABLE) {
            let t = self.get_non_distributed_type_parameter(t);
            for (i, inference) in self
                .inference_context(n.inferences)
                .inferences
                .iter()
                .enumerate()
            {
                if t == inference.type_parameter {
                    return Some(i);
                }
            }
        }
        None
    }

    // Go: checker/inference.go:1543 getCommonSupertype
    pub fn get_common_supertype(&mut self, types: &[TypeId]) -> TypeId {
        if types.len() == 1 {
            return types[0];
        }
        // Remove nullable types from each of the candidates.
        let mut primary_types = types.to_vec();
        if self.strict_null_checks {
            primary_types = types
                .iter()
                .map(|&t| {
                    self.filter_type(t, &mut |c: &mut Checker, u: TypeId| {
                        !c.ty(u).flags.intersects(TypeFlags::NULLABLE)
                    })
                })
                .collect();
        }
        // When the candidate types are all literal types with the same base type, return a union
        // of those literal types. Otherwise, return the leftmost type for which no type to the
        // right is a supertype.
        let supertype = if self.literal_types_with_same_base_type(&primary_types) {
            self.get_union_type(&primary_types)
        } else {
            self.get_single_common_supertype(&primary_types)
        };
        // Add any nullable types that occurred in the candidates back to the result.
        // PORT: Go `core.Same(primaryTypes, types)` is true exactly when
        // `core.SameMap` changed no element, so compare elements.
        if primary_types.as_slice() == types {
            return supertype;
        }
        let flags = self.get_combined_type_flags(types) & TypeFlags::NULLABLE;
        self.get_nullable_type(supertype, flags)
    }

    // Go: checker/inference.go:1570 getSingleCommonSupertype
    pub fn get_single_common_supertype(&mut self, types: &[TypeId]) -> TypeId {
        // First, find the leftmost type for which no type to the right is a strict supertype, and if that
        // type is a strict supertype of all other candidates, return it. Otherwise, return the leftmost type
        // for which no type to the right is a (regular) supertype.
        let candidate = self.find_leftmost_type(types, Checker::is_type_strict_subtype_of);
        let mut every = true;
        for &t in types {
            if !(t == candidate || self.is_type_strict_subtype_of(t, candidate)) {
                every = false;
                break;
            }
        }
        if every {
            return candidate;
        }
        self.find_leftmost_type(types, Checker::is_type_subtype_of)
    }

    // Go: checker/inference.go:1581 findLeftmostType
    pub fn find_leftmost_type(
        &mut self,
        types: &[TypeId],
        f: fn(&mut Checker<'a>, TypeId, TypeId) -> bool,
    ) -> TypeId {
        let mut candidate = TypeId::NIL;
        for &t in types {
            if candidate.is_nil() || f(self, candidate, t) {
                candidate = t;
            }
        }
        candidate
    }

    // Return the leftmost type for which no type to the right is a subtype.
    // Go: checker/inference.go:1592 getCommonSubtype
    pub fn get_common_subtype(&mut self, types: &[TypeId]) -> TypeId {
        let mut subtype = TypeId::NIL;
        for &t in types {
            if subtype.is_nil() || self.is_type_subtype_of(t, subtype) {
                subtype = t;
            }
        }
        subtype
    }

    // Go: checker/inference.go:1602 getCombinedTypeFlags
    pub fn get_combined_type_flags(&self, types: &[TypeId]) -> TypeFlags {
        let mut flags = TypeFlags::NONE;
        for &t in types {
            if self.ty(t).flags.intersects(TypeFlags::UNION) {
                flags |= self.get_combined_type_flags(self.ty(t).types());
            } else {
                flags |= self.ty(t).flags;
            }
        }
        flags
    }

    // Go: checker/inference.go:1614 literalTypesWithSameBaseType
    pub fn literal_types_with_same_base_type(&mut self, types: &[TypeId]) -> bool {
        let mut common_base_type = TypeId::NIL;
        for &t in types {
            if !self.ty(t).flags.intersects(TypeFlags::NEVER) {
                let base_type = self.get_base_type_of_literal_type(t);
                if common_base_type.is_nil() {
                    common_base_type = base_type;
                }
                if base_type == t || base_type != common_base_type {
                    return false;
                }
            }
        }
        true
    }

    // Go: checker/inference.go:1630 isFromInferenceBlockedSource
    pub fn is_from_inference_blocked_source(&self, t: TypeId) -> bool {
        // PERF: the skip set is empty outside the language service, and then
        // no declaration is in it. The reads below have no side effects.
        if self.skip_direct_inference_nodes.is_empty() {
            return false;
        }
        let symbol = self.ty(t).symbol;
        symbol.is_some()
            && self
                .sym(symbol)
                .declarations
                .iter()
                .any(|&d| self.is_skip_direct_inference_node(d))
    }

    // Go: checker/inference.go:1634 isSkipDirectInferenceNode
    pub fn is_skip_direct_inference_node(&self, node: Node) -> bool {
        self.skip_direct_inference_nodes.contains(&node)
    }
}
