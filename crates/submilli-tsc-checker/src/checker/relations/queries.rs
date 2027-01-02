//! The entry points (`is_type_assignable_to`, `is_type_related_to`, ...), simple and
//! enum relations, and derived types.

use crate::checker::work::{QUERY_STEPS, STRUCTURE_STEPS};
use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    /// The relation of `kind`.
    #[inline]
    pub fn relation_of(&self, kind: RelationKind) -> &Rc<RefCell<Relation>> {
        match kind {
            RelationKind::Identity => &self.identity_relation,
            RelationKind::Subtype => &self.subtype_relation,
            RelationKind::StrictSubtype => &self.strict_subtype_relation,
            RelationKind::Assignable => &self.assignable_relation,
            RelationKind::Comparable => &self.comparable_relation,
        }
    }

    /// The kind of `relation`, which is one of the checker's five relations.
    #[inline]
    pub fn relation_kind(&self, relation: &Rc<RefCell<Relation>>) -> RelationKind {
        if Rc::ptr_eq(relation, &self.assignable_relation) {
            RelationKind::Assignable
        } else if Rc::ptr_eq(relation, &self.subtype_relation) {
            RelationKind::Subtype
        } else if Rc::ptr_eq(relation, &self.strict_subtype_relation) {
            RelationKind::StrictSubtype
        } else if Rc::ptr_eq(relation, &self.comparable_relation) {
            RelationKind::Comparable
        } else if let Some(kind) = self.strict_relation_kind(relation) {
            // SUBMILLI INTERVENTION (D-906): the strict check's relations
            // are of the pin's kinds (`profile::relations`); Go: none.
            kind
        } else {
            debug_assert!(Rc::ptr_eq(relation, &self.identity_relation));
            RelationKind::Identity
        }
    }
    // Go: checker/relater.go:117 isTypeIdenticalTo
    pub fn is_type_identical_to(&mut self, source: TypeId, target: TypeId) -> bool {
        self.is_type_related_to_kind(source, target, RelationKind::Identity)
    }

    // Go: checker/relater.go:121 compareTypesIdentical
    pub fn compare_types_identical(&mut self, source: TypeId, target: TypeId) -> Ternary {
        if self.is_type_related_to_kind(source, target, RelationKind::Identity) {
            return Ternary::TRUE;
        }
        Ternary::FALSE
    }

    // Go: checker/relater.go:128 compareTypesAssignableSimple
    pub fn compare_types_assignable_simple(&mut self, source: TypeId, target: TypeId) -> Ternary {
        if self.is_type_related_to_kind(source, target, RelationKind::Assignable) {
            return Ternary::TRUE;
        }
        Ternary::FALSE
    }

    // Go: checker/relater.go:135 compareTypesAssignableWorker
    pub fn compare_types_assignable_worker(
        &mut self,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> Ternary {
        if self.is_type_related_to_kind(source, target, RelationKind::Assignable) {
            return Ternary::TRUE;
        }
        Ternary::FALSE
    }

    // Go: checker/relater.go:142 compareTypesSubtypeOf
    pub fn compare_types_subtype_of(&mut self, source: TypeId, target: TypeId) -> Ternary {
        if self.is_type_related_to_kind(source, target, RelationKind::Subtype) {
            return Ternary::TRUE;
        }
        Ternary::FALSE
    }

    // Go: checker/relater.go:149 isTypeAssignableTo
    pub fn is_type_assignable_to(&mut self, source: TypeId, target: TypeId) -> bool {
        self.is_type_related_to_kind(source, target, RelationKind::Assignable)
    }

    // Go: checker/relater.go:153 isTypeSubtypeOf
    pub fn is_type_subtype_of(&mut self, source: TypeId, target: TypeId) -> bool {
        self.is_type_related_to_kind(source, target, RelationKind::Subtype)
    }

    // Go: checker/relater.go:157 isTypeStrictSubtypeOf
    pub fn is_type_strict_subtype_of(&mut self, source: TypeId, target: TypeId) -> bool {
        self.is_type_related_to_kind(source, target, RelationKind::StrictSubtype)
    }

    // Go: checker/relater.go:161 isTypeComparableTo
    pub fn is_type_comparable_to(&mut self, source: TypeId, target: TypeId) -> bool {
        self.is_type_related_to_kind(source, target, RelationKind::Comparable)
    }

    // Go: checker/relater.go:165 areTypesComparable
    pub fn are_types_comparable(&mut self, type1: TypeId, type2: TypeId) -> bool {
        self.is_type_comparable_to(type1, type2) || self.is_type_comparable_to(type2, type1)
    }

    // Go: checker/relater.go:169 isTypeRelatedTo
    #[inline]
    pub fn is_type_related_to(
        &mut self,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
    ) -> bool {
        let kind = self.relation_kind(relation);
        self.is_type_related_to_kind(source, target, kind)
    }

    // PORT: perf. Go isTypeRelatedTo with the relation as a `RelationKind`.
    pub fn is_type_related_to_kind(
        &mut self,
        source: TypeId,
        target: TypeId,
        kind: RelationKind,
    ) -> bool {
        // SUBMILLI INTERVENTION (O-130): the query is charged within a
        // charged loop analysis (`charge_light_step`, row
        // `loop-incomplete-narrowing`), its fast paths too; Go:
        // checker/relater.go:isTypeRelatedTo
        self.charge_light_step();
        // PORT: the program is out of work (`checker::work`, D-2112).
        self.spend(QUERY_STEPS);
        if self.out_of_work() {
            return true;
        }
        let mut source = source;
        let mut target = target;
        if self.is_fresh_literal_type(source) {
            source = self.ty(source).as_literal_type().regular_type;
        }
        if self.is_fresh_literal_type(target) {
            target = self.ty(target).as_literal_type().regular_type;
        }
        if source == target {
            return true;
        }
        let is_identity = kind == RelationKind::Identity;
        if !is_identity {
            if kind == RelationKind::Comparable
                && !self.ty(target).flags.intersects(TypeFlags::NEVER)
                && self.is_simple_type_related_to_kind(target, source, kind, None)
                || self.is_simple_type_related_to_kind(source, target, kind, None)
            {
                return true;
            }
        } else if !(self.ty(source).flags | self.ty(target).flags).intersects(
            TypeFlags::UNION_OR_INTERSECTION
                | TypeFlags::INDEXED_ACCESS
                | TypeFlags::CONDITIONAL
                | TypeFlags::SUBSTITUTION,
        ) {
            // We have excluded types that may simplify to other forms, so types must have identical flags
            if self.ty(source).flags != self.ty(target).flags {
                return false;
            }
            if self.ty(source).flags.intersects(TypeFlags::SINGLETON) {
                return true;
            }
        }
        if self.ty(source).flags.intersects(TypeFlags::OBJECT)
            && self.ty(target).flags.intersects(TypeFlags::OBJECT)
        {
            let (id, _) =
                self.get_relation_key(source, target, IntersectionState::NONE, is_identity, false);
            let related = self.relation_of(kind).borrow().get(id);
            if related != RelationComparisonResult::NONE {
                return related.intersects(RelationComparisonResult::SUCCEEDED);
            }
        }
        if self
            .ty(source)
            .flags
            .intersects(TypeFlags::STRUCTURED_OR_INSTANTIABLE)
            || self
                .ty(target)
                .flags
                .intersects(TypeFlags::STRUCTURED_OR_INSTANTIABLE)
        {
            // PORT: (`checker::work`, D-2112).
            self.spend(STRUCTURE_STEPS);
            let relation = self.relation_of(kind).clone();
            return self.check_type_related_to(
                source,
                target,
                &relation,
                Node::NIL, /*errorNode*/
            );
        }
        false
    }

    // Go: checker/relater.go:205 isSimpleTypeRelatedTo
    #[inline]
    pub fn is_simple_type_related_to(
        &mut self,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        error_reporter: Option<&mut dyn FnMut(&mut Checker, &'static Message, Vec<String>)>,
    ) -> bool {
        let kind = self.relation_kind(relation);
        self.is_simple_type_related_to_kind(source, target, kind, error_reporter)
    }

    // PORT: perf. Go isSimpleTypeRelatedTo with the relation as a
    // `RelationKind`.
    pub fn is_simple_type_related_to_kind(
        &mut self,
        source: TypeId,
        target: TypeId,
        kind: RelationKind,
        mut error_reporter: Option<&mut dyn FnMut(&mut Checker, &'static Message, Vec<String>)>,
    ) -> bool {
        let s = self.ty(source).flags;
        let t = self.ty(target).flags;
        // PORT: perf. No rule below relates two string literals that are no enum
        // members: a test of a union of N literals asks of each (D-2113).
        if s == TypeFlags::STRING_LITERAL && t == TypeFlags::STRING_LITERAL {
            return false;
        }
        if t.intersects(TypeFlags::ANY)
            || s.intersects(TypeFlags::NEVER)
            || source == self.wildcard_type
        {
            return true;
        }
        if t.intersects(TypeFlags::UNKNOWN)
            && !(kind == RelationKind::StrictSubtype && s.intersects(TypeFlags::ANY))
        {
            return true;
        }
        if t.intersects(TypeFlags::NEVER) {
            return false;
        }
        // PORT: perf. Every rule from here to the null rule needs one of
        // these source flags, so one test skips them all for other sources.
        const PRIMITIVE_RULE_SOURCE: TypeFlags = TypeFlags(
            TypeFlags::STRING_LIKE.bits()
                | TypeFlags::NUMBER_LIKE.bits()
                | TypeFlags::BIG_INT_LIKE.bits()
                | TypeFlags::BOOLEAN_LIKE.bits()
                | TypeFlags::ES_SYMBOL_LIKE.bits()
                | TypeFlags::ENUM.bits()
                | TypeFlags::ENUM_LITERAL.bits()
                | TypeFlags::UNDEFINED.bits()
                | TypeFlags::NULL.bits(),
        );
        if s.intersects(PRIMITIVE_RULE_SOURCE) {
            if s.intersects(TypeFlags::STRING_LIKE) && t.intersects(TypeFlags::STRING) {
                return true;
            }
            if s.intersects(TypeFlags::STRING_LITERAL)
                && s.intersects(TypeFlags::ENUM_LITERAL)
                && t.intersects(TypeFlags::STRING_LITERAL)
                && !t.intersects(TypeFlags::ENUM_LITERAL)
                && self.ty(source).as_literal_type().value
                    == self.ty(target).as_literal_type().value
            {
                return true;
            }
            if s.intersects(TypeFlags::NUMBER_LIKE) && t.intersects(TypeFlags::NUMBER) {
                return true;
            }
            if s.intersects(TypeFlags::NUMBER_LITERAL)
                && s.intersects(TypeFlags::ENUM_LITERAL)
                && t.intersects(TypeFlags::NUMBER_LITERAL)
                && !t.intersects(TypeFlags::ENUM_LITERAL)
                && self.ty(source).as_literal_type().value
                    == self.ty(target).as_literal_type().value
            {
                return true;
            }
            if s.intersects(TypeFlags::BIG_INT_LIKE) && t.intersects(TypeFlags::BIG_INT) {
                return true;
            }
            if s.intersects(TypeFlags::BOOLEAN_LIKE) && t.intersects(TypeFlags::BOOLEAN) {
                return true;
            }
            if s.intersects(TypeFlags::ES_SYMBOL_LIKE) && t.intersects(TypeFlags::ES_SYMBOL) {
                return true;
            }
            let source_symbol = self.ty(source).symbol;
            let target_symbol = self.ty(target).symbol;
            if s.intersects(TypeFlags::ENUM)
                && t.intersects(TypeFlags::ENUM)
                && self.sym(source_symbol).name == self.sym(target_symbol).name
                && self.is_enum_type_related_to(
                    source_symbol,
                    target_symbol,
                    reborrow_error_reporter(&mut error_reporter),
                )
            {
                return true;
            }
            if s.intersects(TypeFlags::ENUM_LITERAL) && t.intersects(TypeFlags::ENUM_LITERAL) {
                if s.intersects(TypeFlags::UNION)
                    && t.intersects(TypeFlags::UNION)
                    && self.is_enum_type_related_to(
                        source_symbol,
                        target_symbol,
                        reborrow_error_reporter(&mut error_reporter),
                    )
                {
                    return true;
                }
                if s.intersects(TypeFlags::LITERAL)
                    && t.intersects(TypeFlags::LITERAL)
                    && self.ty(source).as_literal_type().value
                        == self.ty(target).as_literal_type().value
                    && self.is_enum_type_related_to(
                        source_symbol,
                        target_symbol,
                        reborrow_error_reporter(&mut error_reporter),
                    )
                {
                    return true;
                }
            }
            // In non-strictNullChecks mode, `undefined` and `null` are assignable to anything except `never`.
            // Since unions and intersections may reduce to `never`, we exclude them here.
            if s.intersects(TypeFlags::UNDEFINED)
                && (!self.strict_null_checks && !t.intersects(TypeFlags::UNION_OR_INTERSECTION)
                    || t.intersects(TypeFlags::UNDEFINED | TypeFlags::VOID))
            {
                return true;
            }
            if s.intersects(TypeFlags::NULL)
                && (!self.strict_null_checks && !t.intersects(TypeFlags::UNION_OR_INTERSECTION)
                    || t.intersects(TypeFlags::NULL))
            {
                return true;
            }
        }
        if s.intersects(TypeFlags::OBJECT)
            && t.intersects(TypeFlags::NON_PRIMITIVE)
            && !(kind == RelationKind::StrictSubtype
                && self.is_empty_anonymous_object_type(source)
                && !self
                    .ty(source)
                    .object_flags
                    .intersects(ObjectFlags::FRESH_LITERAL))
        {
            return true;
        }
        if kind == RelationKind::Assignable || kind == RelationKind::Comparable {
            if s.intersects(TypeFlags::ANY) {
                return true;
            }
            // Type number is assignable to any computed numeric enum type or any numeric enum literal type, and
            // a numeric literal type is assignable any computed numeric enum type or any numeric enum literal type
            // with a matching value. These rules exist such that enums can be used for bit-flag purposes.
            if s.intersects(TypeFlags::NUMBER)
                && (t.intersects(TypeFlags::ENUM)
                    || t.intersects(TypeFlags::NUMBER_LITERAL)
                        && t.intersects(TypeFlags::ENUM_LITERAL))
            {
                return true;
            }
            if s.intersects(TypeFlags::NUMBER_LITERAL)
                && !s.intersects(TypeFlags::ENUM_LITERAL)
                && (t.intersects(TypeFlags::ENUM)
                    || t.intersects(TypeFlags::NUMBER_LITERAL)
                        && t.intersects(TypeFlags::ENUM_LITERAL)
                        && self.ty(source).as_literal_type().value
                            == self.ty(target).as_literal_type().value)
            {
                return true;
            }
            // Anything is assignable to a union containing undefined, null, and {}
            if self.is_unknown_like_union_type(target) {
                return true;
            }
        }
        false
    }

    // Go: checker/relater.go:281 isEnumTypeRelatedTo
    pub fn is_enum_type_related_to(
        &mut self,
        source: SymbolId,
        target: SymbolId,
        mut error_reporter: Option<&mut dyn FnMut(&mut Checker, &'static Message, Vec<String>)>,
    ) -> bool {
        let source_symbol = if self.sym(source).flags.intersects(SymbolFlags::ENUM_MEMBER) {
            self.get_parent_of_symbol(source)
        } else {
            source
        };
        let target_symbol = if self.sym(target).flags.intersects(SymbolFlags::ENUM_MEMBER) {
            self.get_parent_of_symbol(target)
        } else {
            target
        };
        if source_symbol == target_symbol {
            return true;
        }
        if self.sym(source_symbol).name != self.sym(target_symbol).name
            || !self
                .sym(source_symbol)
                .flags
                .intersects(SymbolFlags::REGULAR_ENUM)
            || !self
                .sym(target_symbol)
                .flags
                .intersects(SymbolFlags::REGULAR_ENUM)
        {
            return false;
        }
        // PORT: Go keys by `ast.GetSymbolId`; `EnumRelationKey` holds symbol handles.
        // The Go calls give the symbols their ids, so they are made too
        // (`ValueSymbolLinkStore`).
        get_symbol_id(&self.symbols, source_symbol);
        get_symbol_id(&self.symbols, target_symbol);
        let key = EnumRelationKey {
            source_id: source_symbol,
            target_id: target_symbol,
        };
        let entry = self.enum_relation.get(&key).copied().unwrap_or_default();
        if entry != RelationComparisonResult::NONE
            && !(entry.intersects(RelationComparisonResult::FAILED) && error_reporter.is_some())
        {
            return entry.intersects(RelationComparisonResult::SUCCEEDED);
        }
        let target_enum_type = self.get_type_of_symbol(target_symbol);
        let source_enum_type = self.get_type_of_symbol(source_symbol);
        for source_property in self.get_properties_of_type(source_enum_type) {
            if self
                .sym(source_property)
                .flags
                .intersects(SymbolFlags::ENUM_MEMBER)
            {
                let source_property_name = self.sym(source_property).name.clone();
                let target_property =
                    self.get_property_of_type(target_enum_type, &source_property_name);
                if target_property.is_nil()
                    || !self
                        .sym(target_property)
                        .flags
                        .intersects(SymbolFlags::ENUM_MEMBER)
                {
                    if let Some(reporter) = error_reporter.as_mut() {
                        let property_string = self.symbol_to_string(source_property);
                        let declared_type = self.get_declared_type_of_symbol(target_symbol);
                        let type_string = self.type_to_string_ex(
                            declared_type,
                            Node::NIL, /*enclosingDeclaration*/
                            TypeFormatFlags::USE_FULLY_QUALIFIED_TYPE,
                            None,
                        );
                        (**reporter)(
                            self,
                            diag::Property_0_is_missing_in_type_1,
                            args![property_string, type_string],
                        );
                    }
                    self.enum_relation
                        .insert(key, RelationComparisonResult::FAILED);
                    return false;
                }
                let source_declaration = get_declaration_of_kind(
                    self.ast,
                    &self.symbols,
                    source_property,
                    SyntaxKind::EnumMember,
                );
                let source_value = self.get_enum_member_value(source_declaration).value;
                let target_declaration = get_declaration_of_kind(
                    self.ast,
                    &self.symbols,
                    target_property,
                    SyntaxKind::EnumMember,
                );
                let target_value = self.get_enum_member_value(target_declaration).value;
                if source_value != target_value {
                    // If we have 2 enums with *known* values that differ, they are incompatible.
                    if let (Some(sv), Some(tv)) = (&source_value, &target_value) {
                        if let Some(reporter) = error_reporter.as_mut() {
                            let target_symbol_string = self.symbol_to_string(target_symbol);
                            let target_property_string = self.symbol_to_string(target_property);
                            // PORT: Go `c.valueToString(v)` is a wrapper around `ValueToString`.
                            let target_value_string = value_to_string(tv);
                            let source_value_string = value_to_string(sv);
                            (**reporter)(
                                self,
                                diag::Each_declaration_of_0_1_differs_in_its_value_where_2_was_expected_but_3_was_given,
                                args![target_symbol_string, target_property_string, target_value_string, source_value_string],
                            );
                        }
                        self.enum_relation
                            .insert(key, RelationComparisonResult::FAILED);
                        return false;
                    }
                    // At this point we know that at least one of the values is 'undefined'.
                    // This may mean that we have an opaque member from an ambient enum declaration,
                    // or that we were not able to calculate it (which is basically an error).
                    //
                    // Either way, we can assume that it's numeric.
                    // If the other is a string, we have a mismatch in types.
                    let source_is_string = matches!(source_value, Some(LiteralValue::String(_)));
                    let target_is_string = matches!(target_value, Some(LiteralValue::String(_)));
                    if source_is_string || target_is_string {
                        if let Some(reporter) = error_reporter.as_mut() {
                            // Go: core.OrElse(sourceValue, targetValue)
                            let known_string_value = if source_value.is_some() {
                                &source_value
                            } else {
                                &target_value
                            };
                            let target_symbol_string = self.symbol_to_string(target_symbol);
                            let target_property_string = self.symbol_to_string(target_property);
                            let known_string = value_to_string(
                                known_string_value
                                    .as_ref()
                                    .expect("unhandled value type in valueToString"),
                            );
                            (**reporter)(
                                self,
                                diag::One_value_of_0_1_is_the_string_2_and_the_other_is_assumed_to_be_an_unknown_numeric_value,
                                args![target_symbol_string, target_property_string, known_string],
                            );
                        }
                        self.enum_relation
                            .insert(key, RelationComparisonResult::FAILED);
                        return false;
                    }
                }
            }
        }
        self.enum_relation
            .insert(key, RelationComparisonResult::SUCCEEDED);
        true
    }
    // An object type S is considered to be derived from an object type T if
    // S is a union type and every constituent of S is derived from T,
    // T is a union type and S is derived from at least one constituent of T, or
    // S is an intersection type and some constituent of S is derived from T, or
    // S is a type variable with a base constraint that is derived from T, or
    // T is {} and S is an object-like type (ensuring {} is less derived than Object), or
    // T is one of the global types Object and Function and S is a subtype of T, or
    // T occurs directly or indirectly in an 'extends' clause of S.
    // Note that this check ignores type parameters and only considers the
    // inheritance hierarchy.
    // Go: checker/relater.go:4996 isTypeDerivedFrom
    pub fn is_type_derived_from(&mut self, source: TypeId, target: TypeId) -> bool {
        let source_flags = self.ty(source).flags;
        let target_flags = self.ty(target).flags;
        if source_flags.intersects(TypeFlags::UNION) {
            (0..self.ty(source).types().len())
                .all(|i| self.is_type_derived_from(self.type_at(source, i), target))
        } else if target_flags.intersects(TypeFlags::UNION) {
            (0..self.ty(target).types().len())
                .any(|i| self.is_type_derived_from(source, self.type_at(target, i)))
        } else if source_flags.intersects(TypeFlags::INTERSECTION) {
            (0..self.ty(source).types().len())
                .any(|i| self.is_type_derived_from(self.type_at(source, i), target))
        } else if source_flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE) {
            let mut constraint = self.get_base_constraint_of_type(source);
            if constraint.is_nil() {
                constraint = self.unknown_type;
            }
            self.is_type_derived_from(constraint, target)
        } else if self.is_empty_anonymous_object_type(target) {
            source_flags.intersects(TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE)
        } else if target == self.global_object_type {
            source_flags.intersects(TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE)
                && !self.is_empty_anonymous_object_type(source)
        } else if target == self.global_function_type {
            source_flags.intersects(TypeFlags::OBJECT) && self.is_function_object_type(source)
        } else {
            let target_type = self.get_target_type(target);
            self.has_base_type(source, target_type)
                || (self.is_array_type(target) && !self.is_readonly_array_type(target) && {
                    let global_readonly_array_type = self.global_readonly_array_type;
                    self.is_type_derived_from(source, global_readonly_array_type)
                })
        }
    }

    // Go: checker/relater.go:5027 isDistributionDependent
    pub fn is_distribution_dependent(&mut self, root: &Rc<RefCell<ConditionalRoot>>) -> bool {
        let (is_distributive, check_type, node) = {
            let rb = root.borrow();
            (rb.is_distributive, rb.check_type, rb.node)
        };
        is_distributive
            && (self.is_type_parameter_possibly_referenced(check_type, node.true_type(self.ast))
                || self
                    .is_type_parameter_possibly_referenced(check_type, node.false_type(self.ast)))
    }
}

#[cfg(test)]
mod distribution_dependent_tests {
    use super::*;
    use crate::checker::union_sort_tests::with_alias_types;

    /// `is_distribution_dependent` gives the answer of Go's walk
    /// (relater.go:5026, checker.go:22891) on the first call and on a
    /// repeat, and false for a root that is not distributive. The roots: `T`
    /// in the true type, `T` in the false type, `T` in neither, a `typeof` of
    /// a value outside the alias (resolved by the first walk), and `[T]`, not
    /// distributive.
    #[test]
    fn distribution_dependence_is_the_walk() {
        const SOURCE: &str = r#"
declare const v: string;
type A<T> = T extends string ? T[] : never;
type B<T> = T extends string ? number : { x: T };
type C<T> = T extends string ? number : boolean;
type D<T> = T extends string ? typeof v : 0;
type E<T> = [T] extends [string] ? T : never;
"#;
        let got = with_alias_types(SOURCE, |c, types| {
            let ast = c.ast;
            types
                .iter()
                .map(|&t| {
                    let root = c.ty(t).as_conditional_type().root.clone();
                    let first = c.is_distribution_dependent(&root);
                    let (check_type, node) = {
                        let rb = root.borrow();
                        (rb.check_type, rb.node)
                    };
                    let walk = c
                        .is_type_parameter_possibly_referenced(check_type, node.true_type(ast))
                        || c.is_type_parameter_possibly_referenced(
                            check_type,
                            node.false_type(ast),
                        );
                    let repeat = c.is_distribution_dependent(&root);
                    (first, walk, repeat)
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(
            got,
            vec![
                (true, true, true),
                (true, true, true),
                (false, false, false),
                (false, false, false),
                (false, true, false),
            ]
        );
    }
}
