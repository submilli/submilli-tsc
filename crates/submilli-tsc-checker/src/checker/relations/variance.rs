//! Variances of type parameters, computed with marker types.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/relater.go:1317 getVariances
    pub fn get_variances(&mut self, t: TypeId) -> SharedList<VarianceFlags> {
        // Arrays and tuples are known to be covariant, no need to spend time computing this.
        if t == self.global_array_type
            || t == self.global_readonly_array_type
            || self.ty(t).object_flags.intersects(ObjectFlags::TUPLE)
        {
            return self.array_variances.clone();
        }
        let symbol = self.ty(t).symbol;
        // PORT: the cached result is returned before the type parameters are
        // copied; `get_variances_worker` would return the same list.
        if self.variance_links.has(symbol) {
            return self.variance_links.get(symbol).variances.clone();
        }
        let type_parameters = self.ty(t).as_interface_type().type_parameters().to_vec();
        self.get_variances_worker(symbol, &type_parameters)
    }

    // Go: checker/relater.go:1325 getAliasVariances
    pub fn get_alias_variances(&mut self, symbol: SymbolId) -> SharedList<VarianceFlags> {
        let type_parameters = self.type_alias_links.get(symbol).type_parameters.clone();
        self.get_variances_worker(symbol, &type_parameters)
    }

    // Return an array containing the variance of each type parameter. The variance is effectively
    // a digest of the type comparisons that occur for each type argument when instantiations of the
    // generic type are structurally compared. We infer the variance information by comparing
    // instantiations of the generic type for type arguments with known relations. The function
    // returns an empty slice when invoked recursively for the given generic type.
    //
    // PORT: Go distinguishes a nil `links.variances` (not computed) from an
    // empty slice (circular, or no type parameters). `VarianceLinks` holds a
    // `SharedList`, and `varianceLinks` is only used here, so "the link record
    // exists" stands for "variances != nil": the record is created only where
    // Go assigns `links.variances`. Go `len(links.variances)` is the length of
    // the record's list, or 0 without a record.
    // Go: checker/relater.go:1334 getVariancesWorker
    pub fn get_variances_worker(
        &mut self,
        symbol: SymbolId,
        type_parameters: &[TypeId],
    ) -> SharedList<VarianceFlags> {
        if !self.variance_links.has(symbol) {
            if let Some(stack_index) = self.get_variance_stack_index(symbol) {
                // We've detected a circularity. Since we may compute different variances depending on where
                // we enter a circularity, we find the generic type with the "smallest" symbol in the circular
                // region of the variance stack and restart the computation from there if necessary. This
                // ensures stable results for circular generic types.
                let mut min_index = stack_index;
                for i in stack_index + 1..self.variance_stack.len() {
                    let (s, min) = (
                        self.variance_stack[i].symbol,
                        self.variance_stack[min_index].symbol,
                    );
                    if self.compare_symbols(s, min) < 0 {
                        min_index = i;
                    }
                }
                if min_index > stack_index {
                    let save_variance_stack = std::mem::take(&mut self.variance_stack);
                    let entry = &save_variance_stack[min_index];
                    let (min_symbol, min_type_parameters) =
                        (entry.symbol, entry.type_parameters.clone());
                    self.get_variances_worker(min_symbol, &min_type_parameters);
                    self.variance_stack = save_variance_stack;
                }
                // Store an empty slice to mark that we can't compute variances for this type. We treat type
                // parameters as co-variant in this case.
                if !self.variance_links.has(symbol) {
                    self.variance_links.get(symbol).variances = SharedList::default();
                }
            } else {
                let save_resolution_start = self.resolution_start;
                if self.variance_stack.is_empty() {
                    self.resolution_start = self.type_resolutions.len() as i32;
                }
                self.variance_stack.push(VarianceStackEntry {
                    symbol,
                    type_parameters: type_parameters.to_vec(),
                });
                let mut variances: Vec<VarianceFlags> =
                    vec![VarianceFlags::default(); type_parameters.len()];
                for (i, &tp) in type_parameters.iter().enumerate() {
                    let modifiers = self.get_type_parameter_modifiers(tp);
                    let mut variance: VarianceFlags;
                    if modifiers.intersects(ModifierFlags::OUT) {
                        if modifiers.intersects(ModifierFlags::IN) {
                            variance = VarianceFlags::INVARIANT;
                        } else {
                            variance = VarianceFlags::COVARIANT;
                        }
                    } else if modifiers.intersects(ModifierFlags::IN) {
                        variance = VarianceFlags::CONTRAVARIANT;
                    } else {
                        let save_reliability_flags = self.reliability_flags;
                        self.reliability_flags = RelationComparisonResult::NONE;
                        // We first compare instantiations where the type parameter is replaced with
                        // marker types that have a known subtype relationship. From this we can infer
                        // invariance, covariance, contravariance or bivariance.
                        let marker_super_type = self.marker_super_type;
                        let marker_sub_type = self.marker_sub_type;
                        let type_with_super =
                            self.create_marker_type(symbol, tp, marker_super_type);
                        let type_with_sub = self.create_marker_type(symbol, tp, marker_sub_type);
                        variance =
                            (if self.is_type_assignable_to(type_with_sub, type_with_super) {
                                VarianceFlags::COVARIANT
                            } else {
                                VarianceFlags::default()
                            }) | (if self.is_type_assignable_to(type_with_super, type_with_sub) {
                                VarianceFlags::CONTRAVARIANT
                            } else {
                                VarianceFlags::default()
                            });
                        // If the instantiations appear to be related bivariantly it may be because the
                        // type parameter is independent (i.e. it isn't witnessed anywhere in the generic
                        // type). To determine this we compare instantiations where the type parameter is
                        // replaced with marker types that are known to be unrelated.
                        if variance == VarianceFlags::BIVARIANT && {
                            let marker_other_type = self.marker_other_type;
                            let type_with_other =
                                self.create_marker_type(symbol, tp, marker_other_type);
                            self.is_type_assignable_to(type_with_other, type_with_super)
                        } {
                            variance = VarianceFlags::INDEPENDENT;
                        }
                        if self
                            .reliability_flags
                            .intersects(RelationComparisonResult::REPORTS_UNMEASURABLE)
                        {
                            variance |= VarianceFlags::UNMEASURABLE;
                        }
                        if self
                            .reliability_flags
                            .intersects(RelationComparisonResult::REPORTS_UNRELIABLE)
                        {
                            variance |= VarianceFlags::UNRELIABLE;
                        }
                        self.reliability_flags = save_reliability_flags;
                    }
                    // If variance computation was restarted due to a circularity we may have already
                    // computed variances for this generic type. If so, we exit early.
                    if self
                        .variance_links
                        .try_get(symbol)
                        .is_some_and(|links| !links.variances.is_empty())
                    {
                        break;
                    }
                    variances[i] = variance;
                }
                // Store the results unless a restarted computation has already stored them.
                if self
                    .variance_links
                    .try_get(symbol)
                    .is_none_or(|links| links.variances.is_empty())
                {
                    self.variance_links.get(symbol).variances = variances.into();
                }
                self.variance_stack.pop();
                if self.variance_stack.is_empty() {
                    self.resolution_start = save_resolution_start;
                }
            }
        }
        self.variance_links.get(symbol).variances.clone()
    }

    // PORT: Go returns -1 when the symbol is not on the stack; that is `None`.
    // Go: checker/relater.go:1437 getVarianceStackIndex
    pub fn get_variance_stack_index(&self, symbol: SymbolId) -> Option<usize> {
        self.variance_stack
            .iter()
            .position(|entry| entry.symbol == symbol)
    }

    // Go: checker/relater.go:1446 createMarkerType
    pub fn create_marker_type(
        &mut self,
        symbol: SymbolId,
        source: TypeId,
        target: TypeId,
    ) -> TypeId {
        let mapper = self.new_simple_type_mapper(source, target);
        let t = self.get_declared_type_of_symbol(symbol);
        if self.is_error_type(t) {
            return t;
        }
        let result: TypeId;
        if self.sym(symbol).flags.intersects(SymbolFlags::TYPE_ALIAS) {
            let type_parameters = self.type_alias_links.get(symbol).type_parameters.clone();
            let type_arguments = self.instantiate_types(&type_parameters, mapper);
            result = self.get_type_alias_instantiation(symbol, &type_arguments, None);
        } else {
            let type_parameters = self.ty(t).as_interface_type().type_parameters().to_vec();
            let type_arguments = self.instantiate_types(&type_parameters, mapper);
            result = self.create_type_reference(t, &type_arguments);
        }
        self.marker_types.insert(result);
        result
    }

    // Go: checker/relater.go:1462 isMarkerType
    pub fn is_marker_type(&self, t: TypeId) -> bool {
        self.marker_types.contains(&t)
    }

    // Go: checker/relater.go:1466 getTypeParameterModifiers
    pub fn get_type_parameter_modifiers(&mut self, tp: TypeId) -> ModifierFlags {
        let mut flags = ModifierFlags::default();
        let symbol = self.ty(tp).symbol;
        if symbol.is_some() {
            let declarations = self.sym(symbol).declarations.clone();
            for &d in declarations.iter() {
                flags |= d.modifier_flags(self.ast);
            }
        }
        flags & (ModifierFlags::IN | ModifierFlags::OUT | ModifierFlags::CONST)
    }

    // Return true if the given type reference has a 'void' type argument for a covariant type parameter.
    // See comment at call in recursiveTypeRelatedTo for when this case matters.
    // Go: checker/relater.go:1478 hasCovariantVoidArgument
    pub fn has_covariant_void_argument(
        &self,
        type_arguments: &[TypeId],
        variances: &[VarianceFlags],
    ) -> bool {
        for (i, &v) in variances.iter().enumerate() {
            if v & VarianceFlags::VARIANCE_MASK == VarianceFlags::COVARIANT
                && self.ty(type_arguments[i]).flags.intersects(TypeFlags::VOID)
            {
                return true;
            }
        }
        false
    }
}
