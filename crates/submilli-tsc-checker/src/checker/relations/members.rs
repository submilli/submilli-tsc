//! Relations of properties, signatures and index signatures.

use crate::checker::profile::ReadonlyHeld;
use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/relater.go:4133 propertiesRelatedTo
    pub fn properties_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        excluded_properties: &FxHashSet<String>,
        optionals_only: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let relation = r.borrow().kind;
        if relation == RelationKind::Identity {
            return self.properties_identical_to(r, source, target, excluded_properties);
        }
        let mut result = Ternary::TRUE;
        if self.is_tuple_type(target) {
            if self.is_array_or_tuple_type(source) {
                if !self.target_tuple_type(target).readonly
                    && (self.is_readonly_array_type(source)
                        || self.is_tuple_type(source) && self.target_tuple_type(source).readonly)
                {
                    return Ternary::FALSE;
                }
                let source_arity = self.get_type_reference_arity(source);
                let target_arity = self.get_type_reference_arity(target);
                let source_rest: bool;
                if self.is_tuple_type(source) {
                    source_rest = self
                        .target_tuple_type(source)
                        .combined_flags
                        .intersects(ElementFlags::REST);
                } else {
                    source_rest = true;
                }
                let target_has_rest_element = self
                    .target_tuple_type(target)
                    .combined_flags
                    .intersects(ElementFlags::REST);
                let target_has_variable_element = self
                    .target_tuple_type(target)
                    .combined_flags
                    .intersects(ElementFlags::VARIABLE);
                let source_min_length: i32;
                if self.is_tuple_type(source) {
                    source_min_length = self.target_tuple_type(source).min_length;
                } else {
                    source_min_length = 0;
                }
                let target_min_length = self.target_tuple_type(target).min_length;
                if !source_rest && source_arity < target_min_length {
                    if report_errors {
                        self.report_error(
                            r,
                            diag::Source_has_0_element_s_but_target_requires_1,
                            args![source_arity, target_min_length],
                        );
                    }
                    return Ternary::FALSE;
                }
                if !target_has_variable_element && target_arity < source_min_length {
                    if report_errors {
                        self.report_error(
                            r,
                            diag::Source_has_0_element_s_but_target_allows_only_1,
                            args![source_min_length, target_arity],
                        );
                    }
                    return Ternary::FALSE;
                }
                if !target_has_variable_element && (source_rest || target_arity < source_arity) {
                    if report_errors {
                        if source_min_length < target_min_length {
                            self.report_error(
                                r,
                                diag::Target_requires_0_element_s_but_source_may_have_fewer,
                                args![target_min_length],
                            );
                        } else {
                            self.report_error(
                                r,
                                diag::Target_allows_only_0_element_s_but_source_may_have_more,
                                args![target_arity],
                            );
                        }
                    }
                    return Ternary::FALSE;
                }
                let source_type_arguments = self.get_type_arguments(source);
                let target_type_arguments = self.get_type_arguments(target);
                let target_start_count =
                    get_start_element_count(self.target_tuple_type(target), ElementFlags::NON_REST);
                let target_end_count =
                    get_end_element_count(self.target_tuple_type(target), ElementFlags::NON_REST);
                let mut can_exclude_discriminants = !excluded_properties.is_empty();
                for source_position in 0..source_arity {
                    let source_flags: ElementFlags;
                    if self.is_tuple_type(source) {
                        source_flags = self.target_tuple_type(source).element_infos
                            [source_position as usize]
                            .flags;
                    } else {
                        source_flags = ElementFlags::REST;
                    }
                    let source_position_from_end = source_arity - 1 - source_position;
                    let target_position: i32;
                    if target_has_rest_element && source_position >= target_start_count {
                        target_position =
                            target_arity - 1 - source_position_from_end.min(target_end_count);
                    } else {
                        if source_position >= target_arity {
                            if report_errors {
                                self.report_error(
                                    r,
                                    diag::Target_allows_only_0_element_s_but_source_may_have_more,
                                    args![target_arity],
                                );
                            }
                            return Ternary::FALSE;
                        }
                        target_position = source_position;
                    }
                    let mut target_flags = ElementFlags::NONE;
                    if target_position >= 0 {
                        target_flags = self.target_tuple_type(target).element_infos
                            [target_position as usize]
                            .flags;
                    }
                    if target_flags.intersects(ElementFlags::VARIADIC)
                        && !source_flags.intersects(ElementFlags::VARIADIC)
                    {
                        if report_errors {
                            self.report_error(r, diag::Source_provides_no_match_for_variadic_element_at_position_0_in_target, args![target_position]);
                        }
                        return Ternary::FALSE;
                    }
                    if source_flags.intersects(ElementFlags::VARIADIC)
                        && !target_flags.intersects(ElementFlags::VARIABLE)
                    {
                        if report_errors {
                            self.report_error(
                                r,
                                diag::Variadic_element_at_position_0_in_source_does_not_match_element_at_position_1_in_target,
                                args![source_position, target_position],
                            );
                        }
                        return Ternary::FALSE;
                    }
                    if target_flags.intersects(ElementFlags::REQUIRED)
                        && !source_flags.intersects(ElementFlags::REQUIRED)
                    {
                        if report_errors {
                            self.report_error(r, diag::Source_provides_no_match_for_required_element_at_position_0_in_target, args![target_position]);
                        }
                        return Ternary::FALSE;
                    }
                    // We can only exclude discriminant properties if we have not yet encountered a variable-length element.
                    if can_exclude_discriminants {
                        if source_flags.intersects(ElementFlags::VARIABLE)
                            || target_flags.intersects(ElementFlags::VARIABLE)
                        {
                            can_exclude_discriminants = false;
                        }
                        if can_exclude_discriminants
                            && excluded_properties.contains(&source_position.to_string())
                        {
                            continue;
                        }
                    }
                    let source_type = self.remove_missing_type(
                        source_type_arguments[source_position as usize],
                        (source_flags & target_flags).intersects(ElementFlags::OPTIONAL),
                    );
                    let target_type = target_type_arguments[target_position as usize];
                    let target_check_type: TypeId;
                    if source_flags.intersects(ElementFlags::VARIADIC)
                        && target_flags.intersects(ElementFlags::REST)
                    {
                        target_check_type = self.create_array_type(target_type);
                    } else {
                        target_check_type = self.remove_missing_type(
                            target_type,
                            target_flags.intersects(ElementFlags::OPTIONAL),
                        );
                    }
                    let related = self.is_related_to_ex(
                        r,
                        source_type,
                        target_check_type,
                        RecursionFlags::BOTH,
                        report_errors,
                        None, /*headMessage*/
                        intersection_state,
                    );
                    // SUBMILLI INTERVENTION (O-20): the strict check's
                    // assignability relates a mutable tuple's element back
                    // to the source's (`hook_tuple_element_invariance`,
                    // D-933); Go: checker/relater.go:propertiesRelatedTo.
                    let related = self.hook_tuple_element_invariance(
                        r,
                        (source, target),
                        (source_type, target_check_type),
                        related,
                        (report_errors, intersection_state),
                    );
                    if related == Ternary::FALSE {
                        if report_errors && (target_arity > 1 || source_arity > 1) {
                            if target_has_rest_element
                                && source_position >= target_start_count
                                && source_position_from_end >= target_end_count
                                && target_start_count != source_arity - target_end_count - 1
                            {
                                self.report_error(
                                    r,
                                    diag::Type_at_positions_0_through_1_in_source_is_not_compatible_with_type_at_position_2_in_target,
                                    args![target_start_count, source_arity - target_end_count - 1, target_position],
                                );
                            } else {
                                self.report_error(
                                    r,
                                    diag::Type_at_position_0_in_source_is_not_compatible_with_type_at_position_1_in_target,
                                    args![source_position, target_position],
                                );
                            }
                        }
                        return Ternary::FALSE;
                    }
                    result &= related;
                }
                return result;
            }
            if self
                .target_tuple_type(target)
                .combined_flags
                .intersects(ElementFlags::VARIABLE)
            {
                return Ternary::FALSE;
            }
        }
        let require_optional_properties = (relation == RelationKind::Subtype
            || relation == RelationKind::StrictSubtype)
            && !self.is_object_literal_type(source)
            && !self.is_empty_array_literal_type(source)
            && !self.is_tuple_type(source);
        let unmatched_property = self.get_unmatched_property(
            source,
            target,
            require_optional_properties,
            false, /*matchDiscriminantProperties*/
        );
        if unmatched_property.is_some() {
            if report_errors && self.should_report_unmatched_property_error(source, target) {
                self.report_unmatched_property(
                    r,
                    source,
                    target,
                    unmatched_property,
                    require_optional_properties,
                );
            }
            return Ternary::FALSE;
        }
        // SUBMILLI INTERVENTION (O-33): the strict check's assignability
        // requires the target's optional members of a source but a fresh
        // literal (`hook_optional_member_width`, D-933); Go:
        // checker/relater.go:propertiesRelatedTo.
        if !require_optional_properties
            && self.hook_optional_member_width(r, source, target, report_errors)
        {
            return Ternary::FALSE;
        }
        // SUBMILLI INTERVENTION (O-40): a cast's proof asks of the target's
        // optional members and index signatures what the source declares of
        // them (`hook_members_a_cast_adds`, D-1892, D-2062); Go:
        // checker/relater.go:propertiesRelatedTo.
        result &= self.hook_members_a_cast_adds(r, source, target);
        if result == Ternary::FALSE {
            return Ternary::FALSE;
        }
        if self.is_object_literal_type(target) {
            let source_props = self.get_properties_of_type(source);
            for source_prop in self.exclude_properties(source_props, excluded_properties) {
                let name = self.sym(source_prop).name.clone();
                if self.get_property_of_object_type(target, &name).is_nil() {
                    if report_errors {
                        let prop_str = self.symbol_to_string(source_prop);
                        let target_str = self.type_to_string_exported(target);
                        self.report_error(
                            r,
                            diag::Property_0_does_not_exist_on_type_1,
                            args![prop_str, target_str],
                        );
                    }
                    return Ternary::FALSE;
                }
            }
        }
        // We only call this for union target types when we're attempting to do excess property checking - in those cases, we want to get _all possible props_
        // from the target union, across all members
        let properties = self.get_properties_of_type(target);
        let numeric_names_only = self.is_tuple_type(source) && self.is_tuple_type(target);
        for target_prop in self.exclude_properties(properties, excluded_properties) {
            let name = self.sym(target_prop).name.clone();
            let target_prop_flags = self.sym(target_prop).flags;
            if !target_prop_flags.intersects(SymbolFlags::PROTOTYPE)
                && (!numeric_names_only
                    || is_numeric_literal_name(self.ast.names.text(&name))
                    || name == Name::LENGTH)
                && (!optionals_only || target_prop_flags.intersects(SymbolFlags::OPTIONAL))
            {
                let source_prop = self.get_property_of_type(source, &name);
                // SUBMILLI INTERVENTION (O-95): an array and an iterator have
                // the member of the prelude's `Iterable` (`hook_iterable_member`,
                // D-1288); Go: checker/relater.go:propertiesRelatedTo.
                let source_prop = self.hook_iterable_member(source, source_prop, target_prop);
                if source_prop.is_some() && source_prop != target_prop {
                    let skip_optional = relation == RelationKind::Comparable;
                    let related = self.property_related_to(
                        r,
                        source,
                        target,
                        source_prop,
                        target_prop,
                        &mut |c: &mut Checker, s: SymbolId| c.get_non_missing_type_of_symbol(s),
                        report_errors,
                        intersection_state,
                        skip_optional,
                    );
                    if related == Ternary::FALSE {
                        return Ternary::FALSE;
                    }
                    result &= related;
                }
            }
        }
        result
    }

    // Go: checker/relater.go:4303 propertyRelatedTo
    pub fn property_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        source_prop: SymbolId,
        target_prop: SymbolId,
        get_type_of_source_property: &mut dyn FnMut(&mut Checker, SymbolId) -> TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
        skip_optional: bool,
    ) -> Ternary {
        let relation = r.borrow().kind;
        let source_prop_flags = self.get_declaration_modifier_flags_from_symbol(source_prop);
        let target_prop_flags = self.get_declaration_modifier_flags_from_symbol(target_prop);
        if source_prop_flags.intersects(ModifierFlags::PRIVATE)
            || target_prop_flags.intersects(ModifierFlags::PRIVATE)
        {
            if self.sym(source_prop).value_declaration != self.sym(target_prop).value_declaration {
                if report_errors {
                    if source_prop_flags.intersects(ModifierFlags::PRIVATE)
                        && target_prop_flags.intersects(ModifierFlags::PRIVATE)
                    {
                        let prop_str = self.symbol_to_string(target_prop);
                        self.report_error(
                            r,
                            diag::Types_have_separate_declarations_of_a_private_property_0,
                            args![prop_str],
                        );
                    } else {
                        let prop_str = self.symbol_to_string(target_prop);
                        let source_is_private =
                            source_prop_flags.intersects(ModifierFlags::PRIVATE);
                        let first = self.type_to_string_exported(if source_is_private {
                            source
                        } else {
                            target
                        });
                        let second = self.type_to_string_exported(if source_is_private {
                            target
                        } else {
                            source
                        });
                        self.report_error(
                            r,
                            diag::Property_0_is_private_in_type_1_but_not_in_type_2,
                            args![prop_str, first, second],
                        );
                    }
                }
                return Ternary::FALSE;
            }
        } else if target_prop_flags.intersects(ModifierFlags::PROTECTED) {
            if !self.is_valid_override_of(source_prop, target_prop) {
                if report_errors {
                    let mut source_type = self.get_declaring_class(source_prop);
                    if source_type.is_nil() {
                        source_type = source;
                    }
                    let mut target_type = self.get_declaring_class(target_prop);
                    if target_type.is_nil() {
                        target_type = target;
                    }
                    let prop_str = self.symbol_to_string(target_prop);
                    let source_str = self.type_to_string_exported(source_type);
                    let target_str = self.type_to_string_exported(target_type);
                    self.report_error(
                        r,
                        diag::Property_0_is_protected_but_type_1_is_not_a_class_derived_from_2,
                        args![prop_str, source_str, target_str],
                    );
                }
                return Ternary::FALSE;
            }
        } else if source_prop_flags.intersects(ModifierFlags::PROTECTED) {
            if report_errors {
                let prop_str = self.symbol_to_string(target_prop);
                let source_str = self.type_to_string_exported(source);
                let target_str = self.type_to_string_exported(target);
                self.report_error(
                    r,
                    diag::Property_0_is_protected_in_type_1_but_public_in_type_2,
                    args![prop_str, source_str, target_str],
                );
            }
            return Ternary::FALSE;
        }
        // Ensure {readonly a: whatever} is not a subtype of {a: whatever},
        // while {a: whatever} is a subtype of {readonly a: whatever}.
        // This ensures the subtype relationship is ordered, and preventing declaration order
        // from deciding which type "wins" in union subtype reduction.
        // They're still assignable to one another, since `readonly` doesn't affect assignability.
        // This is only applied during the strictSubtypeRelation -- currently used in subtype reduction
        if relation == RelationKind::StrictSubtype
            && self.is_readonly_symbol(source_prop)
            && !self.is_readonly_symbol(target_prop)
        {
            return Ternary::FALSE;
        }
        // SUBMILLI INTERVENTION (O-20): a method of an array literal
        // held at its site alone relates as the pin's, its elements
        // related at its index signature (`enter_member_hooks`, D-933);
        // Go: checker/relater.go:propertyRelatedTo.
        // SUBMILLI INTERVENTION (O-21): so does a member a class
        // redeclares over a base class's, which O-163 checks
        // (`is_checked_redeclaration`, D-933); Go:
        // checker/relater.go:propertyRelatedTo.
        // SUBMILLI INTERVENTION (I-799): and a function expression, arrow
        // or method an object literal held at its site alone writes as
        // the member is the held source of the member's relation
        // (`held_member_function`); Go: checker/relater.go:propertyRelatedTo.
        let member_hooks = self.enter_member_hooks(r, source, (source_prop, target_prop));
        // If the target comes from a partial union prop, allow `undefined` in the target type
        let related = self.is_property_symbol_type_related(
            r,
            source_prop,
            target_prop,
            get_type_of_source_property,
            report_errors,
            intersection_state,
        );
        self.leave_member_hooks(member_hooks);
        if related == Ternary::FALSE {
            if report_errors {
                let prop_str = self.symbol_to_string(target_prop);
                self.report_error(
                    r,
                    diag::Types_of_property_0_are_incompatible,
                    args![prop_str],
                );
            }
            return Ternary::FALSE;
        }
        // When checking for comparability, be more lenient with optional properties.
        let source_flags = self.sym(source_prop).flags;
        let target_flags = self.sym(target_prop).flags;
        if !skip_optional
            && source_flags.intersects(SymbolFlags::OPTIONAL)
            && target_flags.intersects(SymbolFlags::CLASS_MEMBER)
            && !target_flags.intersects(SymbolFlags::OPTIONAL)
        {
            // TypeScript 1.0 spec (April 2014): 3.8.3
            // S is a subtype of a type T, and T is a supertype of S if ...
            // S' and T are object types and, for each member M in T..
            // M is a property and S' contains a property N where
            // if M is a required property, N is also a required property
            // (M - property in T)
            // (N - property in S)
            if report_errors {
                let prop_str = self.symbol_to_string(target_prop);
                let source_str = self.type_to_string_exported(source);
                let target_str = self.type_to_string_exported(target);
                self.report_error(
                    r,
                    diag::Property_0_is_optional_in_type_1_but_required_in_type_2,
                    args![prop_str, source_str, target_str],
                );
            }
            return Ternary::FALSE;
        }
        // SUBMILLI INTERVENTION (O-21): the strict check's
        // assignability relates a writable property's type back to the
        // source's, and no readonly source property to it
        // (`hook_member_variance`, D-933); Go:
        // checker/relater.go:propertyRelatedTo.
        // SUBMILLI INTERVENTION (O-120): nor a property with a setter
        // alone to one that reads at a type with no `undefined`
        // (`is_unreadable_at`); Go: checker/relater.go:propertyRelatedTo.
        self.hook_member_variance(
            r,
            source,
            (source_prop, target_prop),
            get_type_of_source_property,
            (related, member_hooks),
            (report_errors, intersection_state),
        )
    }

    // Go: checker/relater.go:4367 isPropertySymbolTypeRelated
    pub fn is_property_symbol_type_related(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source_prop: SymbolId,
        target_prop: SymbolId,
        get_type_of_source_property: &mut dyn FnMut(&mut Checker, SymbolId) -> TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let relation = r.borrow().kind;
        let target_is_optional = self.strict_null_checks
            && self
                .sym(target_prop)
                .check_flags
                .intersects(CheckFlags::PARTIAL);
        let target_type = self.get_non_missing_type_of_symbol(target_prop);
        let effective_target =
            self.add_optionality_ex(target_type, false /*isProperty*/, target_is_optional);
        // source could resolve to `any` and that's not related to `unknown` target under strict subtype relation
        let mask = if relation == RelationKind::StrictSubtype {
            TypeFlags::ANY
        } else {
            TypeFlags::ANY_OR_UNKNOWN
        };
        if self.ty(effective_target).flags.intersects(mask) {
            return Ternary::TRUE;
        }
        let effective_source = get_type_of_source_property(self, source_prop);
        self.is_related_to_ex(
            r,
            effective_source,
            effective_target,
            RecursionFlags::BOTH,
            report_errors,
            None, /*headMessage*/
            intersection_state,
        )
    }

    // Go: checker/relater.go:4378 reportUnmatchedProperty
    pub fn report_unmatched_property(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        unmatched_property: SymbolId,
        require_optional_properties: bool,
    ) {
        // give specific error in case where private names have the same description
        let value_declaration = self.sym(unmatched_property).value_declaration;
        let source_symbol = self.ty(source).symbol;
        if value_declaration.is_some()
            && value_declaration.name(self.ast).is_some()
            && is_private_identifier(self.ast, value_declaration.name(self.ast))
            && source_symbol.is_some()
            && self.sym(source_symbol).flags.intersects(SymbolFlags::CLASS)
        {
            let private_identifier_description =
                value_declaration.name(self.ast).text(self.ast).to_string();
            let symbol_table_key =
                self.private_identifier_symbol_name(source_symbol, &private_identifier_description);
            if self
                .get_property_of_type(source, &self.ast.names.intern(&symbol_table_key))
                .is_some()
            {
                let source_str = self.symbol_to_string_exported(source_symbol);
                let target_symbol = self.ty(target).symbol;
                let target_str = self.symbol_to_string_exported(target_symbol);
                self.report_error(
                    r,
                    diag::Property_0_in_type_1_refers_to_a_different_member_that_cannot_be_accessed_from_within_type_2,
                    args![private_identifier_description, source_str, target_str],
                );
                return;
            }
        }
        let props = self.get_unmatched_properties(
            source,
            target,
            require_optional_properties,
            false, /*matchDiscriminantProperties*/
        );
        if props.len() == 1 {
            let (source_type, target_type) = self.get_type_names_for_error_display(source, target);
            let prop_name = self.symbol_to_string(unmatched_property);
            self.report_error(
                r,
                diag::Property_0_is_missing_in_type_1_but_required_in_type_2,
                args![prop_name, source_type, target_type],
            );
            let declarations = self.sym(unmatched_property).declarations.clone();
            if !declarations.is_empty() {
                let d = create_diagnostic_for_node(
                    self.ast,
                    declarations[0],
                    diag::X_0_is_declared_here,
                    args![prop_name],
                );
                r.borrow_mut().related_info.push(d);
            }
        } else if self
            .try_elaborate_array_like_errors(r, source, target, false /*reportErrors*/)
        {
            let (source_type, target_type) = self.get_type_names_for_error_display(source, target);
            if props.len() > 5 {
                let names: Vec<String> = props[..4]
                    .iter()
                    .map(|&p| self.symbol_to_string(p))
                    .collect();
                let prop_names = names.join(", ");
                self.report_error(
                    r,
                    diag::Type_0_is_missing_the_following_properties_from_type_1_Colon_2_and_3_more,
                    args![source_type, target_type, prop_names, props.len() - 4],
                );
            } else {
                let names: Vec<String> = props.iter().map(|&p| self.symbol_to_string(p)).collect();
                let prop_names = names.join(", ");
                self.report_error(
                    r,
                    diag::Type_0_is_missing_the_following_properties_from_type_1_Colon_2,
                    args![source_type, target_type, prop_names],
                );
            }
        }
    }

    // Go: checker/relater.go:4412 tryElaborateArrayLikeErrors
    pub fn try_elaborate_array_like_errors(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> bool {
        /*
         * The spec for elaboration is:
         * - If the source is a readonly tuple and the target is a mutable array or tuple, elaborate on mutability and skip property elaborations.
         * - If the source is a tuple then skip property elaborations if the target is an array or tuple.
         * - If the source is a readonly array and the target is a mutable array or tuple, elaborate on mutability and skip property elaborations.
         * - If the source an array then skip property elaborations if the target is a tuple.
         */
        if self.is_tuple_type(source) {
            if self.target_tuple_type(source).readonly && self.is_mutable_array_or_tuple(target) {
                if report_errors {
                    let source_str = self.type_to_string_exported(source);
                    let target_str = self.type_to_string_exported(target);
                    self.report_error(
                        r,
                        diag::The_type_0_is_readonly_and_cannot_be_assigned_to_the_mutable_type_1,
                        args![source_str, target_str],
                    );
                }
                return false;
            }
            return self.is_array_or_tuple_type(target);
        }
        if self.is_readonly_array_type(source) && self.is_mutable_array_or_tuple(target) {
            if report_errors {
                let source_str = self.type_to_string_exported(source);
                let target_str = self.type_to_string_exported(target);
                self.report_error(
                    r,
                    diag::The_type_0_is_readonly_and_cannot_be_assigned_to_the_mutable_type_1,
                    args![source_str, target_str],
                );
            }
            return false;
        }
        if self.is_tuple_type(target) {
            return self.is_array_type(source);
        }
        true
    }

    // Go: checker/relater.go:4441 tryElaborateErrorsForPrimitivesAndObjects
    pub fn try_elaborate_errors_for_primitives_and_objects(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) {
        let matches = (source == self.global_string_type && target == self.string_type)
            || (source == self.global_number_type && target == self.number_type)
            || (source == self.global_boolean_type && target == self.boolean_type)
            || {
                let get_global_es_symbol_type = self.get_global_es_symbol_type.clone();
                source == get_global_es_symbol_type(self) && target == self.es_symbol_type
            };
        if matches {
            let target_str = self.type_to_string_exported(target);
            let source_str = self.type_to_string_exported(source);
            self.report_error(
                r,
                diag::X_0_is_a_primitive_but_1_is_a_wrapper_object_Prefer_using_0_when_possible,
                args![target_str, source_str],
            );
        }
    }

    // Go: checker/relater.go:4450 propertiesIdenticalTo
    pub fn properties_identical_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        excluded_properties: &FxHashSet<String>,
    ) -> Ternary {
        if !self.ty(source).flags.intersects(TypeFlags::OBJECT)
            || !self.ty(target).flags.intersects(TypeFlags::OBJECT)
        {
            return Ternary::FALSE;
        }
        let source_props = self.get_properties_of_object_type(source);
        let source_properties = self.exclude_properties(source_props, excluded_properties);
        let target_props = self.get_properties_of_object_type(target);
        let target_properties = self.exclude_properties(target_props, excluded_properties);
        if source_properties.len() != target_properties.len() {
            return Ternary::FALSE;
        }
        let mut result = Ternary::TRUE;
        for &source_prop in &source_properties {
            let name = self.sym(source_prop).name.clone();
            let target_prop = self.get_property_of_object_type(target, &name);
            if target_prop.is_nil() {
                return Ternary::FALSE;
            }
            let related = self.compare_properties(
                source_prop,
                target_prop,
                &mut |c: &mut Checker, s: TypeId, t: TypeId| c.is_related_to_simple(r, s, t),
            );
            if related == Ternary::FALSE {
                return Ternary::FALSE;
            }
            result &= related;
        }
        result
    }

    // Go: checker/relater.go:4474 signaturesRelatedTo
    pub fn signatures_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        kind: SignatureKind,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let relation = r.borrow().kind;
        if relation == RelationKind::Identity {
            return self.signatures_identical_to(r, source, target, kind);
        }
        // With respect to signatures, the anyFunctionType wildcard is a subtype of every other function type.
        if source == self.any_function_type {
            return Ternary::TRUE;
        }
        if target == self.any_function_type {
            return Ternary::FALSE;
        }
        let source_signatures = self.get_signatures_of_type(source, kind);
        let target_signatures = self.get_signatures_of_type(target, kind);
        if kind == SignatureKind::CONSTRUCT
            && !source_signatures.is_empty()
            && !target_signatures.is_empty()
        {
            let source_is_abstract = self
                .sig(source_signatures[0])
                .flags
                .intersects(SignatureFlags::ABSTRACT);
            let target_is_abstract = self
                .sig(target_signatures[0])
                .flags
                .intersects(SignatureFlags::ABSTRACT);
            if source_is_abstract && !target_is_abstract {
                // An abstract constructor type is not assignable to a non-abstract constructor type
                // as it would otherwise be possible to new an abstract class. Note that the assignability
                // check we perform for an extends clause excludes construct signatures from the target,
                // so this check never proceeds.
                if report_errors {
                    self.report_error(r, diag::Cannot_assign_an_abstract_constructor_type_to_a_non_abstract_constructor_type, args![]);
                }
                return Ternary::FALSE;
            }
            if !self.constructor_visibilities_are_compatible(
                r,
                source_signatures[0],
                target_signatures[0],
                report_errors,
            ) {
                return Ternary::FALSE;
            }
        }
        let mut result = Ternary::TRUE;
        let (source_object_flags, source_symbol) =
            (self.ty(source).object_flags, self.ty(source).symbol);
        let (target_object_flags, target_symbol) =
            (self.ty(target).object_flags, self.ty(target).symbol);
        if source_object_flags.intersects(ObjectFlags::INSTANTIATED)
            && target_object_flags.intersects(ObjectFlags::INSTANTIATED)
            && source_symbol == target_symbol
            || source_object_flags.intersects(ObjectFlags::REFERENCE)
                && target_object_flags.intersects(ObjectFlags::REFERENCE)
                && self.ty(source).target() == self.ty(target).target()
        {
            // We have instantiations of the same anonymous type (which typically will be the type of a
            // method). Simply do a pairwise comparison of the signatures in the two signature lists instead
            // of the much more expensive N * M comparison matrix we explore below. We erase type parameters
            // as they are known to always be the same.
            for i in 0..target_signatures.len() {
                let related = self.signature_related_to(
                    r,
                    source_signatures[i],
                    target_signatures[i],
                    true, /*erase*/
                    report_errors,
                    intersection_state,
                );
                if related == Ternary::FALSE {
                    return Ternary::FALSE;
                }
                result &= related;
            }
        } else if source_signatures.len() == 1 && target_signatures.len() == 1 {
            // For simple functions (functions with a single signature) we only erase type parameters for
            // the comparable relation. Otherwise, if the source signature is generic, we instantiate it
            // in the context of the target signature before checking the relationship. Ideally we'd do
            // this regardless of the number of signatures, but the potential costs are prohibitive due
            // to the quadratic nature of the logic below.
            let erase_generics = relation == RelationKind::Comparable;
            result = self.signature_related_to(
                r,
                source_signatures[0],
                target_signatures[0],
                erase_generics,
                report_errors,
                intersection_state,
            );
        } else {
            'outer: for &t in &target_signatures {
                let save_error_state = self.get_error_state(r);
                // Only elaborate errors from the first failure
                let mut should_elaborate_errors = report_errors;
                for &s in &source_signatures {
                    let related = self.signature_related_to(
                        r,
                        s,
                        t,
                        true, /*erase*/
                        should_elaborate_errors,
                        intersection_state,
                    );
                    if related != Ternary::FALSE {
                        result &= related;
                        self.restore_error_state(r, save_error_state);
                        continue 'outer;
                    }
                    should_elaborate_errors = false;
                }
                if should_elaborate_errors {
                    let source_str = self.type_to_string_exported(source);
                    let sig_str = self.signature_to_string(t);
                    self.report_error(
                        r,
                        diag::Type_0_provides_no_match_for_the_signature_1,
                        args![source_str, sig_str],
                    );
                }
                return Ternary::FALSE;
            }
        }
        result
    }

    // Go: checker/relater.go:4551 constructorVisibilitiesAreCompatible
    pub fn constructor_visibilities_are_compatible(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source_signature: SignatureId,
        target_signature: SignatureId,
        report_errors: bool,
    ) -> bool {
        let source_declaration = self.sig(source_signature).declaration;
        let target_declaration = self.sig(target_signature).declaration;
        if source_declaration.is_nil() || target_declaration.is_nil() {
            return true;
        }
        let source_accessibility = source_declaration.modifier_flags(self.ast)
            & ModifierFlags::NON_PUBLIC_ACCESSIBILITY_MODIFIER;
        let target_accessibility = target_declaration.modifier_flags(self.ast)
            & ModifierFlags::NON_PUBLIC_ACCESSIBILITY_MODIFIER;
        // A public, protected and private signature is assignable to a private signature.
        if target_accessibility == ModifierFlags::PRIVATE {
            return true;
        }
        // A public and protected signature is assignable to a protected signature.
        if target_accessibility == ModifierFlags::PROTECTED
            && source_accessibility != ModifierFlags::PRIVATE
        {
            return true;
        }
        // Only a public signature is assignable to public signature.
        if target_accessibility != ModifierFlags::PROTECTED && source_accessibility.is_empty() {
            return true;
        }
        if report_errors {
            self.report_error(
                r,
                diag::Cannot_assign_a_0_constructor_type_to_a_1_constructor_type,
                args![
                    visibility_to_string(source_accessibility),
                    visibility_to_string(target_accessibility)
                ],
            );
        }
        false
    }

    // See signatureAssignableTo, compareSignaturesIdentical
    // Go: checker/relater.go:4576 signatureRelatedTo
    pub fn signature_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        mut source: SignatureId,
        mut target: SignatureId,
        erase: bool,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        // SUBMILLI INTERVENTION (D-918): the relater's strictness is read
        // with its kind, in the one borrow, for the signature hooks below;
        // Go: checker/relater.go:signatureRelatedTo.
        let (relation, strictness) = {
            let rb = r.borrow();
            (rb.kind, rb.strictness)
        };
        let mut check_mode = SignatureCheckMode::NONE;
        if relation == RelationKind::Subtype {
            check_mode = SignatureCheckMode::STRICT_TOP_SIGNATURE;
        } else if relation == RelationKind::StrictSubtype {
            check_mode =
                SignatureCheckMode::STRICT_TOP_SIGNATURE | SignatureCheckMode::STRICT_ARITY;
        }
        if erase {
            source = self.get_erased_signature(source);
            target = self.get_erased_signature(target);
        }
        // PORT: the Go closure `isRelatedToWorker` is a `TypeComparer`
        // (`Rc<dyn Fn>`), so it holds its own clone of the relater handle.
        let rr = r.clone();
        let is_related_to_worker: TypeComparer = Rc::new(
            move |c: &mut Checker,
                  source: TypeId,
                  target: TypeId,
                  report_errors: bool|
                  -> Ternary {
                c.is_related_to_ex(
                    &rr,
                    source,
                    target,
                    RecursionFlags::BOTH,
                    report_errors,
                    None, /*headMessage*/
                    intersection_state,
                )
            },
        );
        let report_unreliable_mapper = self.report_unreliable_mapper;
        // SUBMILLI INTERVENTION (D-918): the strict check's assignability
        // runs its signature hooks (`signature_hooks_of`); Go:
        // checker/relater.go:signatureRelatedTo.
        let hooks = Self::signature_hooks_of(relation, strictness);
        // SUBMILLI INTERVENTION (O-185): the strict check's assignability
        // relates a source of no type parameters of its own to a generic
        // target's instance at fresh type parameters, and where that fails
        // and the pin's relation of the pair holds (related with O-185
        // inert), the source holds one of the target's type parameters (row
        // `shared-type-parameter-assignment`,
        // `hook_shared_type_parameters`, D-935); a nested pair's fresh
        // failure is decided by the enclosing pair's (`in_fresh_instance`);
        // Go: checker/relater.go:signatureRelatedTo.
        let fresh = self.hook_shared_type_parameters(hooks, source, target);
        let enclosing = fresh.map(|_| self.enter_fresh_instance());
        let result = self.compare_signatures_related(
            source,
            fresh.unwrap_or(target),
            check_mode,
            report_errors,
            Some(
                &mut |c: &mut Checker, message: &'static Message, args: Vec<String>| {
                    c.report_error(r, message, args)
                },
            ),
            is_related_to_worker.clone(),
            report_unreliable_mapper,
            hooks,
        );
        if let Some(enclosing) = enclosing {
            self.leave_fresh_instance(enclosing);
        }
        if enclosing == Some(false) && result == Ternary::FALSE {
            let scope = self.enter_fired_scope();
            let pin_signatures = self.enter_pin_signatures();
            let pin = self.compare_signatures_related(
                source,
                target,
                check_mode,
                false, /*reportErrors*/
                None,
                is_related_to_worker,
                report_unreliable_mapper,
                hooks,
            );
            self.leave_pin_signatures(pin_signatures);
            // (What the pin's relation of the pair found is dropped where
            // it holds. Where it fails, a hook but O-185's that fired in
            // it is the pair's cause: the fresh relation stopped at a
            // nested pair's fresh failure, which names no cause, before
            // meeting it.)
            self.leave_fired_scope(scope, pin != Ternary::FALSE);
            self.note_shared_type_parameters(source, target, pin != Ternary::FALSE, report_errors);
        }
        result
    }

    // Go: checker/relater.go:4594 signaturesIdenticalTo
    pub fn signatures_identical_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        kind: SignatureKind,
    ) -> Ternary {
        let source_signatures = self.get_signatures_of_type(source, kind);
        let target_signatures = self.get_signatures_of_type(target, kind);
        if source_signatures.len() != target_signatures.len() {
            return Ternary::FALSE;
        }
        let mut result = Ternary::TRUE;
        for i in 0..source_signatures.len() {
            let related = self.compare_signatures_identical(
                source_signatures[i],
                target_signatures[i],
                false, /*partialMatch*/
                false, /*ignoreThisTypes*/
                false, /*ignoreReturnTypes*/
                &mut |c: &mut Checker, s: TypeId, t: TypeId| c.is_related_to_simple(r, s, t),
            );
            if related == Ternary::FALSE {
                return Ternary::FALSE;
            }
            result &= related;
        }
        result
    }

    // Go: checker/relater.go:4611 indexSignaturesRelatedTo
    pub fn index_signatures_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        source_is_primitive: bool,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let relation = r.borrow().kind;
        if relation == RelationKind::Identity {
            return self.index_signatures_identical_to(r, source, target);
        }
        let index_infos = self.get_index_infos_of_type(target);
        let target_has_string_index = index_infos
            .iter()
            .any(|&info| self.index_info(info).key_type == self.string_type);
        let mut result = Ternary::TRUE;
        for &target_info in &index_infos {
            let related: Ternary;
            let target_value_type = self.index_info(target_info).value_type;
            if relation != RelationKind::StrictSubtype
                && !source_is_primitive
                && target_has_string_index
                && self.ty(target_value_type).flags.intersects(TypeFlags::ANY)
            {
                related = Ternary::TRUE;
            } else if self.is_generic_mapped_type(source) && target_has_string_index {
                let template = self.get_template_type_from_mapped_type(source);
                let pin = self.is_related_to(
                    r,
                    template,
                    target_value_type,
                    RecursionFlags::BOTH,
                    report_errors,
                );
                // SUBMILLI INTERVENTION (O-47): the strict check's
                // assignability relates a mutable index signature's type
                // back to the mapped type's template, and none of a
                // readonly mapped type (`hook_index_variance`, D-933); Go:
                // checker/relater.go:indexSignaturesRelatedTo.
                related = self.hook_mapped_index_variance(
                    r,
                    (source, template),
                    target_info,
                    pin,
                    (report_errors, intersection_state),
                );
            } else {
                related = self.type_related_to_index_info(
                    r,
                    source,
                    target_info,
                    report_errors,
                    intersection_state,
                );
            }
            if related == Ternary::FALSE {
                return Ternary::FALSE;
            }
            result &= related;
        }
        result
    }

    // Go: checker/relater.go:4636 typeRelatedToIndexInfo
    pub fn type_related_to_index_info(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target_info: IndexInfoId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let relation = r.borrow().kind;
        let target_key_type = self.index_info(target_info).key_type;
        let source_info = self.get_applicable_index_info(source, target_key_type);
        if source_info.is_some() {
            return self.index_info_related_to(
                r,
                source,
                source_info,
                target_info,
                report_errors,
                intersection_state,
            );
        }
        // Intersection constituents are never considered to have an inferred index signature. Also, in the strict subtype relation,
        // only fresh object literals are considered to have inferred index signatures. This ensures { [x: string]: xxx } <: {} but
        // not vice-versa. Without this rule, those types would be mutual strict subtypes.
        if !intersection_state.intersects(IntersectionState::SOURCE)
            && (relation != RelationKind::StrictSubtype
                || self
                    .ty(source)
                    .object_flags
                    .intersects(ObjectFlags::FRESH_LITERAL))
            && self.is_object_type_with_inferable_index(source)
        {
            return self.members_related_to_index_info(
                r,
                source,
                target_info,
                report_errors,
                intersection_state,
            );
        }
        if report_errors {
            let key_str = self.type_to_string_exported(target_key_type);
            let source_str = self.type_to_string_exported(source);
            self.report_error(
                r,
                diag::Index_signature_for_type_0_is_missing_in_type_1,
                args![key_str, source_str],
            );
        }
        Ternary::FALSE
    }

    // Return true if the type was inferred from
    //   - an object literal, object type literal, enum type, or a value module and has no call or construct signatures, or
    //   - a JS expando object literal or a rest type, or
    //   - a reverse mapped type with a source for which one of the above is true.
    // Go: checker/relater.go:4657 isObjectTypeWithInferableIndex
    pub fn is_object_type_with_inferable_index(&mut self, t: TypeId) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            return (0..self.ty(t).types().len())
                .all(|i| self.is_object_type_with_inferable_index(self.type_at(t, i)));
        }
        let symbol = self.ty(t).symbol;
        let object_flags = self.ty(t).object_flags;
        symbol.is_some()
            && self.sym(symbol).flags.intersects(
                SymbolFlags::OBJECT_LITERAL
                    | SymbolFlags::TYPE_LITERAL
                    | SymbolFlags::ENUM
                    | SymbolFlags::VALUE_MODULE,
            )
            && !self.sym(symbol).flags.intersects(SymbolFlags::CLASS)
            && !self.type_has_call_or_construct_signatures(t)
            || object_flags.intersects(ObjectFlags::OBJECT_REST_TYPE)
            || object_flags.intersects(ObjectFlags::REVERSE_MAPPED) && {
                let reverse_source = self.ty(t).as_reverse_mapped_type().source;
                self.is_object_type_with_inferable_index(reverse_source)
            }
    }

    // Go: checker/relater.go:4667 membersRelatedToIndexInfo
    pub fn members_related_to_index_info(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target_info: IndexInfoId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let mut result = Ternary::TRUE;
        let key_type = self.index_info(target_info).key_type;
        let target_value_type = self.index_info(target_info).value_type;
        let props: SharedList<SymbolId>;
        if self.ty(source).flags.intersects(TypeFlags::INTERSECTION) {
            props = self.get_properties_of_union_or_intersection_type(source);
        } else {
            props = self.get_properties_of_object_type(source);
        }
        for &prop in &props {
            // Skip over symbol-named members (Go also skips ignored JSX
            // members; JSX is deleted, R-11)
            let literal = self.get_literal_type_from_property(
                prop,
                TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                false,
            );
            if self.is_applicable_index_type(literal, key_type) {
                let prop_type = self.get_non_missing_type_of_symbol(prop);
                let t: TypeId;
                if self.exact_optional_property_types
                    || self.ty(prop_type).flags.intersects(TypeFlags::UNDEFINED)
                    || key_type == self.number_type
                    || !self.sym(prop).flags.intersects(SymbolFlags::OPTIONAL)
                {
                    t = prop_type;
                } else {
                    // SUBMILLI INTERVENTION (O-254): the value an optional
                    // property holds is without `void` as at the pin
                    // (`hook_void_left_out`, row `void-member-narrowing`); Go:
                    // checker/relater.go:membersRelatedToIndexInfo
                    let present = self.hook_void_left_out(prop_type);
                    t = self.get_type_with_facts(present, TypeFacts::NE_UNDEFINED);
                }
                let related = self.is_related_to_ex(
                    r,
                    t,
                    target_value_type,
                    RecursionFlags::BOTH,
                    report_errors,
                    None, /*headMessage*/
                    intersection_state,
                );
                // SUBMILLI INTERVENTION (O-120): the strict check's
                // assignability relates no property with a setter alone to
                // an index signature whose type holds no `undefined`
                // (`hook_setter_only_index`); Go:
                // checker/relater.go:membersRelatedToIndexInfo.
                let related =
                    self.hook_setter_only_index(r, prop, target_info, related, report_errors);
                // SUBMILLI INTERVENTION (O-47): the strict check's
                // assignability relates a mutable index signature's type
                // back to each member's it takes, and none of a readonly
                // member (`hook_index_variance`, D-933); Go:
                // checker/relater.go:membersRelatedToIndexInfo.
                let readonly = self
                    .is_readonly_symbol(prop)
                    .then_some(ReadonlyHeld::Property(prop));
                let related = self.hook_index_variance(
                    r,
                    source,
                    (t, readonly),
                    target_info,
                    related,
                    (report_errors, intersection_state),
                );
                if related == Ternary::FALSE {
                    if report_errors {
                        let prop_str = self.symbol_to_string(prop);
                        self.report_error(
                            r,
                            diag::Property_0_is_incompatible_with_index_signature,
                            args![prop_str],
                        );
                    }
                    return Ternary::FALSE;
                }
                result &= related;
            }
        }
        for info in self.get_index_infos_of_type(source) {
            let info_key_type = self.index_info(info).key_type;
            if self.is_applicable_index_type(info_key_type, key_type) {
                let related = self.index_info_related_to(
                    r,
                    source,
                    info,
                    target_info,
                    report_errors,
                    intersection_state,
                );
                if !(related != Ternary::FALSE) {
                    return Ternary::FALSE;
                }
                result &= related;
            }
        }
        result
    }

    // Go: checker/relater.go:4711 indexInfoRelatedTo
    // PORT: `source`, the type of `source_info`, is the strict check's
    // (D-933).
    pub fn index_info_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        source_info: IndexInfoId,
        target_info: IndexInfoId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let source_value_type = self.index_info(source_info).value_type;
        let target_value_type = self.index_info(target_info).value_type;
        let related = self.is_related_to_ex(
            r,
            source_value_type,
            target_value_type,
            RecursionFlags::BOTH,
            report_errors,
            None, /*headMessage*/
            intersection_state,
        );
        // SUBMILLI INTERVENTION (O-47): the strict check's
        // assignability relates a mutable index signature's type back to
        // the source signature's, and none of a readonly one
        // (`hook_index_variance`, D-933); Go:
        // checker/relater.go:indexInfoRelatedTo.
        let readonly = self
            .index_info(source_info)
            .is_readonly
            .then_some(ReadonlyHeld::IndexSignature);
        let related = self.hook_index_variance(
            r,
            source,
            (source_value_type, readonly),
            target_info,
            related,
            (report_errors, intersection_state),
        );
        if related == Ternary::FALSE && report_errors {
            let source_key_type = self.index_info(source_info).key_type;
            let target_key_type = self.index_info(target_info).key_type;
            if source_key_type == target_key_type {
                let key_str = self.type_to_string_exported(source_key_type);
                self.report_error(
                    r,
                    diag::X_0_index_signatures_are_incompatible,
                    args![key_str],
                );
            } else {
                let source_str = self.type_to_string_exported(source_key_type);
                let target_str = self.type_to_string_exported(target_key_type);
                self.report_error(
                    r,
                    diag::X_0_and_1_index_signatures_are_incompatible,
                    args![source_str, target_str],
                );
            }
        }
        related
    }

    // Go: checker/relater.go:4723 indexSignaturesIdenticalTo
    pub fn index_signatures_identical_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> Ternary {
        let source_infos = self.get_index_infos_of_type(source);
        let target_infos = self.get_index_infos_of_type(target);
        if source_infos.len() != target_infos.len() {
            return Ternary::FALSE;
        }
        for &target_info in &target_infos {
            let target_key_type = self.index_info(target_info).key_type;
            let source_info = self.get_index_info_of_type(source, target_key_type);
            if !(source_info.is_some() && {
                let source_value_type = self.index_info(source_info).value_type;
                let target_value_type = self.index_info(target_info).value_type;
                self.is_related_to(
                    r,
                    source_value_type,
                    target_value_type,
                    RecursionFlags::BOTH,
                    false,
                ) != Ternary::FALSE
                    && self.index_info(source_info).is_readonly
                        == self.index_info(target_info).is_readonly
            }) {
                return Ternary::FALSE;
            }
        }
        Ternary::TRUE
    }
}
