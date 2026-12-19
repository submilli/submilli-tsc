//! Check-and-report entry points, and turning error chains into diagnostics.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/relater.go:339 checkTypeAssignableTo
    pub fn check_type_assignable_to(
        &mut self,
        source: TypeId,
        target: TypeId,
        error_node: Node,
        head_message: Option<&'static Message>,
    ) -> bool {
        let relation = self.assignable_relation.clone();
        self.check_type_related_to_ex(source, target, &relation, error_node, head_message, None)
    }

    // Go: checker/relater.go:343 checkTypeAssignableToEx
    pub fn check_type_assignable_to_ex(
        &mut self,
        source: TypeId,
        target: TypeId,
        error_node: Node,
        head_message: Option<&'static Message>,
        diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        let relation = self.assignable_relation.clone();
        self.check_type_related_to_ex(
            source,
            target,
            &relation,
            error_node,
            head_message,
            diagnostic_output,
        )
    }

    // Go: checker/relater.go:347 checkTypeComparableTo
    pub fn check_type_comparable_to(
        &mut self,
        source: TypeId,
        target: TypeId,
        error_node: Node,
        head_message: Option<&'static Message>,
    ) -> bool {
        let relation = self.comparable_relation.clone();
        self.check_type_related_to_ex(source, target, &relation, error_node, head_message, None)
    }

    // Go: checker/relater.go:351 checkTypeRelatedTo
    pub fn check_type_related_to(
        &mut self,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        error_node: Node,
    ) -> bool {
        self.check_type_related_to_ex(source, target, relation, error_node, None, None)
    }

    // Go: checker/relater.go:358 checkTypeRelatedToEx
    // Check that source is related to target according to the given relation. When errorNode is non-nil, errors are
    // reported to the checker's diagnostic collection or through diagnosticOutput when non-nil. Callers can assume that
    // this function only reports zero or one error to diagnosticOutput (unlike checkTypeRelatedToAndOptionallyElaborate).
    // PORT: `Relater` is `Rc<RefCell<Relater>>` (see `Checker::free_relater`).
    // Relater methods take the checker as their first argument, since the
    // Go `r.c` back pointer cannot be stored.
    pub fn check_type_related_to_ex(
        &mut self,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        error_node: Node,
        head_message: Option<&'static Message>,
        mut diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        // SUBMILLI INTERVENTION (D-906): the body is
        // `check_type_related_to_hooked`, of the strictness of `relation`;
        // where the pin's relation holds and reports at `error_node`, the
        // strict check runs too and may add its error, and the pin's answer
        // stands (`profile::relations`); Go: checker/relater.go:checkTypeRelatedToEx.
        // SUBMILLI INTERVENTION (I-783): in the strict check's elaboration
        // of an error, each part's error names the row of the hook that
        // fired on its own path (`profile::relations`); Go:
        // checker/relater.go:checkTypeRelatedToEx.
        let part = self.enter_elaborated_part(relation, diagnostic_output.as_deref());
        let related = self.check_type_related_to_hooked(
            source,
            target,
            relation,
            error_node,
            head_message,
            diagnostic_output.as_deref_mut(),
        );
        self.leave_elaborated_part(part, diagnostic_output.as_deref_mut());
        if related {
            self.strict_check_related(
                (source, target),
                relation,
                error_node,
                Node::NIL,
                head_message,
                diagnostic_output,
            );
        }
        related
    }

    /// `checkTypeRelatedToEx` by a relater of `relation`'s strictness
    /// (D-906): the pin's relation, or the strict check's.
    // Go: checker/relater.go:358 checkTypeRelatedToEx
    pub(crate) fn check_type_related_to_hooked(
        &mut self,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        error_node: Node,
        head_message: Option<&'static Message>,
        diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        let strictness = self.strictness_of(relation);
        let mut error_node = error_node;
        // SUBMILLI INTERVENTION (D-906): a relation of the pin's runs no
        // hook of a cast's strict check around it; Go: none.
        let cast = if strictness == crate::checker::profile::Strictness::Pin {
            Some(self.enter_pin_relation())
        } else {
            None
        };
        let r = self.get_relater();
        {
            let kind = self.relation_kind(relation);
            let relation_size = relation.borrow().size();
            let mut rb = r.borrow_mut();
            rb.kind = kind;
            rb.error_node = error_node;
            rb.relation_count = (16_000_000 - relation_size) / 8;
            // SUBMILLI INTERVENTION (D-906): the relater's strictness; Go: none.
            rb.strictness = strictness;
        }
        let result = self.is_related_to_ex(
            &r,
            source,
            target,
            RecursionFlags::BOTH,
            error_node.is_some(), /*reportErrors*/
            head_message,
            IntersectionState::NONE,
        );
        let (overflow, has_error_chain) = {
            let rb = r.borrow();
            (rb.overflow, rb.error_chain.is_some())
        };
        if overflow {
            // Record this relation as having failed such that we don't attempt the overflowing operation again.
            let is_identity = Rc::ptr_eq(relation, &self.identity_relation);
            let (id, _) = self.get_relation_key(
                source,
                target,
                IntersectionState::NONE,
                is_identity,
                false, /*ignoreConstraints*/
            );
            // SUBMILLI INTERVENTION (D-907): a strict relater's key of its
            // cast orientation (`oriented_key`); Go:
            // checker/relater.go:checkTypeRelatedToEx.
            let id = self.oriented_key(strictness, id, source);
            relation.borrow_mut().set(
                id,
                RelationComparisonResult::FAILED | RelationComparisonResult::COMPLEXITY_OVERFLOW,
            );
            // SUBMILLI INTERVENTION (D-907): an unreported strict run reports
            // no overflow of its own (the strict relation relates more than
            // the pin's); Go: checker/relater.go:checkTypeRelatedToEx.
            if strictness == crate::checker::profile::Strictness::Pin || error_node.is_some() {
                if error_node.is_nil() {
                    error_node = self.current_node;
                }
                let source_string = self.type_to_string(source);
                let target_string = self.type_to_string(target);
                let diagnostic = new_diagnostic_for_node(
                    self.ast,
                    error_node,
                    diag::Excessive_complexity_comparing_types_0_and_1,
                    args![source_string, target_string],
                );
                self.report_diagnostic(diagnostic, diagnostic_output);
            }
        } else if has_error_chain {
            // Check if we should issue an extra diagnostic to produce a quickfix for a slightly incorrect import statement
            let source_symbol = self.ty(source).symbol;
            if head_message.is_some()
                && error_node.is_some()
                && result == Ternary::FALSE
                && source_symbol.is_some()
                && self.export_type_links.has(source_symbol)
            {
                let (originating_import, links_target) = {
                    let links = self.export_type_links.get(source_symbol);
                    (links.originating_import, links.target)
                };
                if originating_import.is_some() && !is_import_call(self.ast, originating_import) {
                    let links_target_type = self.get_type_of_symbol(links_target);
                    let helpful_retry = self.check_type_related_to(
                        links_target_type,
                        target,
                        relation,
                        Node::NIL, /*errorNode*/
                    );
                    if helpful_retry {
                        // Likely an incorrect import. Issue a helpful diagnostic to produce a quickfix to change the import
                        r.borrow_mut().related_info.push(create_diagnostic_for_node(self.ast,
                            originating_import,
                            diag::Type_originates_at_this_import_A_namespace_style_import_cannot_be_called_or_constructed_and_will_cause_a_failure_at_runtime_Consider_using_a_default_import_or_import_require_here_instead,
                            args![],
                        ));
                    }
                }
            }
            let diagnostic = {
                let rb = r.borrow();
                create_diagnostic_chain_from_error_chain(
                    self.ast,
                    rb.error_chain.as_deref(),
                    rb.error_node,
                    rb.related_info.as_slice(),
                )
            };
            // PORT: Go `reportDiagnostic` ignores a nil diagnostic.
            if let Some(diagnostic) = diagnostic {
                self.report_diagnostic(diagnostic, diagnostic_output);
            }
        }
        self.put_relater(r);
        // SUBMILLI INTERVENTION (D-906): the cast's state given back; Go: none.
        if let Some(cast) = cast {
            self.leave_pin_relation(cast);
        }
        result != Ternary::FALSE
    }
}

// Go: checker/relater.go:400 createDiagnosticChainFromErrorChain
// PORT: Go `*ErrorChain` is read through `Option<&ErrorChain>`; callers pass
// `relater.error_chain.as_deref()`. A nil result is `None`.
pub fn create_diagnostic_chain_from_error_chain(
    ast: &Ast,
    chain: Option<&ErrorChain>,
    error_node: Node,
    related_info: &[Diagnostic],
) -> Option<Diagnostic> {
    let mut chain = chain;
    while let Some(c) = chain {
        if !c.message.elided_in_compatibility_pyramid() {
            break;
        }
        chain = c.next.as_deref();
    }
    let chain = chain?;
    let next = create_diagnostic_chain_from_error_chain(
        ast,
        chain.next.as_deref(),
        error_node,
        related_info,
    );
    match next {
        None => {
            let mut diagnostic =
                new_diagnostic_for_node(ast, error_node, chain.message, chain.args.clone());
            diagnostic.set_related_info(related_info.to_vec());
            Some(diagnostic)
        }
        Some(next) => Some(new_diagnostic_chain(
            Some(next),
            chain.message,
            chain.args.clone(),
        )),
    }
}

impl<'a> Checker<'a> {
    // Go: checker/relater.go:414 reportDiagnostic
    // PORT: Go takes a nil-able `*ast.Diagnostic`; every Go caller except
    // `checkTypeRelatedToEx` passes a non-nil value, so this takes an owned
    // `Diagnostic` and that caller checks for nil itself.
    pub fn report_diagnostic(
        &mut self,
        diagnostic: Diagnostic,
        diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) {
        if let Some(diagnostic_output) = diagnostic_output {
            diagnostic_output.push(diagnostic);
        } else {
            self.add_diagnostic(diagnostic);
        }
    }

    // Go: checker/relater.go:424 checkTypeAssignableToAndOptionallyElaborate
    pub fn check_type_assignable_to_and_optionally_elaborate(
        &mut self,
        source: TypeId,
        target: TypeId,
        error_node: Node,
        expr: Node,
        head_message: Option<&'static Message>,
        diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        let relation = self.assignable_relation.clone();
        self.check_type_related_to_and_optionally_elaborate(
            source,
            target,
            &relation,
            error_node,
            expr,
            head_message,
            diagnostic_output,
        )
    }

    // Go: checker/relater.go:428 checkTypeRelatedToAndOptionallyElaborate
    pub fn check_type_related_to_and_optionally_elaborate(
        &mut self,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        error_node: Node,
        expr: Node,
        head_message: Option<&'static Message>,
        mut diagnostic_output: Option<&mut Vec<Diagnostic>>,
    ) -> bool {
        if self.is_type_related_to(source, target, relation) {
            // SUBMILLI INTERVENTION (D-906): where the pin's relation holds
            // and reports at `error_node`, the strict check runs too and
            // may add its error; the pin's answer stands; Go:
            // checker/relater.go:checkTypeRelatedToAndOptionallyElaborate.
            self.strict_check_related(
                (source, target),
                relation,
                error_node,
                expr,
                head_message,
                diagnostic_output,
            );
            return true;
        }
        // SUBMILLI INTERVENTION (I-820): the elaboration's checks of the
        // value's parts again replace no record (`elaborating_quietly`); Go:
        // checker/relater.go:checkTypeRelatedToAndOptionallyElaborate.
        if error_node.is_some()
            && !self.elaborating_quietly(|c| {
                c.elaborate_error(
                    expr,
                    source,
                    target,
                    relation,
                    head_message,
                    diagnostic_output.as_deref_mut(),
                )
            })
        {
            return self.check_type_related_to_ex(
                source,
                target,
                relation,
                error_node,
                head_message,
                diagnostic_output,
            );
        }
        false
    }

    // Go: checker/relater.go:1270 getTypeNamesForErrorDisplay
    pub fn get_type_names_for_error_display(
        &mut self,
        left: TypeId,
        right: TypeId,
    ) -> (String, String) {
        let mut left_str: String;
        let left_symbol = self.ty(left).symbol;
        if self.symbol_value_declaration_is_context_sensitive(left_symbol) {
            let decl = self.sym(left_symbol).value_declaration;
            left_str = self.type_to_string_enclosing(left, decl);
        } else {
            left_str = self.type_to_string_exported(left);
        }
        let mut right_str: String;
        let right_symbol = self.ty(right).symbol;
        if self.symbol_value_declaration_is_context_sensitive(right_symbol) {
            let decl = self.sym(right_symbol).value_declaration;
            right_str = self.type_to_string_enclosing(right, decl);
        } else {
            right_str = self.type_to_string_exported(right);
        }
        if left_str == right_str {
            left_str = self.get_type_name_for_error_display(left);
            right_str = self.get_type_name_for_error_display(right);
        }
        (left_str, right_str)
    }

    // Go: checker/relater.go:1290 getTypeNameForErrorDisplay
    pub fn get_type_name_for_error_display(&mut self, t: TypeId) -> String {
        self.type_to_string_ex(
            t,
            Node::NIL, /*enclosingDeclaration*/
            TypeFormatFlags::USE_FULLY_QUALIFIED_TYPE,
            None,
        )
    }

    // Go: checker/relater.go:4738 reportErrorResults
    pub fn report_error_results(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        original_source: TypeId,
        original_target: TypeId,
        mut source: TypeId,
        mut target: TypeId,
        head_message: Option<&'static Message>,
    ) {
        let source_has_base = self
            .get_single_base_for_non_augmenting_subtype(original_source)
            .is_some();
        let target_has_base = self
            .get_single_base_for_non_augmenting_subtype(original_target)
            .is_some();
        if self.ty(original_source).alias.is_some() || source_has_base {
            source = original_source;
        }
        if self.ty(original_target).alias.is_some() || target_has_base {
            target = original_target;
        }
        if self.ty(source).flags.intersects(TypeFlags::OBJECT)
            && self.ty(target).flags.intersects(TypeFlags::OBJECT)
        {
            self.try_elaborate_array_like_errors(r, source, target, true /*reportErrors*/);
        }
        let source_flags = self.ty(source).flags;
        let target_flags = self.ty(target).flags;
        if source_flags.intersects(TypeFlags::OBJECT)
            && target_flags.intersects(TypeFlags::PRIMITIVE)
        {
            self.try_elaborate_errors_for_primitives_and_objects(r, source, target);
        } else if self.ty(source).symbol.is_some()
            && source_flags.intersects(TypeFlags::OBJECT)
            && self.global_object_type == source
        {
            self.report_error(r, diag::The_Object_type_is_assignable_to_very_few_other_types_Did_you_mean_to_use_the_any_type_instead, args![]);
        } else if self
            .ty(original_target)
            .flags
            .intersects(TypeFlags::INTERSECTION)
            && self
                .ty(original_target)
                .object_flags
                .intersects(ObjectFlags::IS_NEVER_INTERSECTION)
        {
            let mut message = diag::The_intersection_0_was_reduced_to_never_because_property_1_has_conflicting_types_in_some_constituents;
            let props = self.get_properties_of_union_or_intersection_type(original_target);
            let mut prop = SymbolId::NIL;
            for &p in &props {
                if self.is_discriminant_with_never_type(p) {
                    prop = p;
                    break;
                }
            }
            if prop.is_nil() {
                message = diag::The_intersection_0_was_reduced_to_never_because_property_1_exists_in_multiple_constituents_and_is_private_in_some;
                let props = self.get_properties_of_union_or_intersection_type(original_target);
                for &p in &props {
                    if self.is_conflicting_private_property(p) {
                        prop = p;
                        break;
                    }
                }
            }
            if prop.is_some() {
                let target_str = self.type_to_string_ex(
                    original_target,
                    Node::NIL, /*enclosingDeclaration*/
                    TypeFormatFlags::NO_TYPE_REDUCTION,
                    None,
                );
                let prop_str = self.symbol_to_string(prop);
                self.report_error(r, message, args![target_str, prop_str]);
            }
        }
        self.report_relation_error(r, head_message, source, target);
        let source_symbol = self.ty(source).symbol;
        if self.ty(source).flags.intersects(TypeFlags::TYPE_PARAMETER)
            && source_symbol.is_some()
            && !self.sym(source_symbol).declarations.is_empty()
            && self.get_constraint_of_type(source).is_nil()
        {
            let synthetic_param = self.clone_type_parameter(source);
            let mapper = self.new_simple_type_mapper(source, synthetic_param);
            let constraint = self.instantiate_type(target, mapper);
            self.ty_mut(synthetic_param)
                .as_type_parameter_mut()
                .constraint = constraint;
            if self.has_non_circular_base_constraint(synthetic_param) {
                let target_constraint_string = self.type_to_string_exported(target);
                let declaration = self.sym(source_symbol).declarations[0];
                let d = new_diagnostic_for_node(
                    self.ast,
                    declaration,
                    diag::This_type_parameter_might_need_an_extends_0_constraint,
                    args![target_constraint_string],
                );
                r.borrow_mut().related_info.push(d);
            }
        }
    }

    // Go: checker/relater.go:4784 reportRelationError
    pub fn report_relation_error(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        mut message: Option<&'static Message>,
        source: TypeId,
        target: TypeId,
    ) {
        let (source_type, target_type) = self.get_type_names_for_error_display(source, target);
        let mut generalized_source = source;
        let mut generalized_source_type = source_type.clone();
        // Don't generalize on 'never' - we really want the original type
        // to be displayed for use-cases like 'assertNever'.
        if !self.ty(target).flags.intersects(TypeFlags::NEVER)
            && self.is_literal_type(source)
            && !self.type_could_have_top_level_singleton_types(target)
        {
            generalized_source = self.get_base_type_of_literal_type(source);
            generalized_source_type = self.get_type_name_for_error_display(generalized_source);
        }
        // If `target` is of indexed access type (and `source` it is not), we use the object type of `target` for better error reporting
        let target_flags: TypeFlags;
        if self.ty(target).flags.intersects(TypeFlags::INDEXED_ACCESS)
            && !self.ty(source).flags.intersects(TypeFlags::INDEXED_ACCESS)
        {
            let object_type = self.ty(target).as_indexed_access_type().object_type;
            target_flags = self.ty(object_type).flags;
        } else {
            target_flags = self.ty(target).flags;
        }
        if target_flags.intersects(TypeFlags::TYPE_PARAMETER)
            && target != self.marker_super_type_for_check
            && target != self.marker_sub_type_for_check
        {
            let constraint = self.get_base_constraint_of_type(target);
            if self.is_distributed_type_parameter(target) && {
                let target_constraint = self.ty(target).as_type_parameter().constraint;
                self.is_type_assignable_to(generalized_source, target_constraint)
            } {
                self.report_error(
                    r,
                    diag::X_0_is_only_assignable_to_the_non_distributed_1_but_1_has_been_distributed_here,
                    args![generalized_source_type, target_type],
                );
            } else if constraint.is_some()
                && self.is_type_assignable_to(generalized_source, constraint)
            {
                let constraint_str = self.type_to_string_exported(constraint);
                self.report_error(
                    r,
                    diag::X_0_is_assignable_to_the_constraint_of_type_1_but_1_could_be_instantiated_with_a_different_subtype_of_constraint_2,
                    args![generalized_source_type, target_type, constraint_str],
                );
            } else if constraint.is_some() && self.is_type_assignable_to(source, constraint) {
                let constraint_str = self.type_to_string_exported(constraint);
                self.report_error(
                    r,
                    diag::X_0_is_assignable_to_the_constraint_of_type_1_but_1_could_be_instantiated_with_a_different_subtype_of_constraint_2,
                    args![source_type, target_type, constraint_str],
                );
            } else {
                r.borrow_mut().error_chain = None; // Only report this error once
                self.report_error(
                    r,
                    diag::X_0_could_be_instantiated_with_an_arbitrary_type_which_could_be_unrelated_to_1,
                    args![target_type, generalized_source_type],
                );
            }
        }
        let relation = r.borrow().kind;
        if message.is_none() {
            if relation == RelationKind::Comparable {
                message = Some(diag::Type_0_is_not_comparable_to_type_1);
            } else if source_type == target_type {
                message = Some(diag::Type_0_is_not_assignable_to_type_1_Two_different_types_with_this_name_exist_but_they_are_unrelated);
            } else if self.exact_optional_property_types
                && !self
                    .get_exact_optional_unassignable_properties(source, target)
                    .is_empty()
            {
                message = Some(diag::Type_0_is_not_assignable_to_type_1_with_exactOptionalPropertyTypes_Colon_true_Consider_adding_undefined_to_the_types_of_the_target_s_properties);
            } else {
                if self.ty(source).flags.intersects(TypeFlags::STRING_LITERAL)
                    && self.ty(target).flags.intersects(TypeFlags::UNION)
                {
                    let suggested_type =
                        self.get_suggested_type_for_nonexistent_string_literal_type(source, target);
                    if suggested_type.is_some() {
                        let suggested_str = self.type_to_string_exported(suggested_type);
                        self.report_error(
                            r,
                            diag::Type_0_is_not_assignable_to_type_1_Did_you_mean_2,
                            args![generalized_source_type, target_type, suggested_str],
                        );
                        return;
                    }
                }
                message = Some(diag::Type_0_is_not_assignable_to_type_1);
            }
        } else if msg_eq(
            message,
            diag::Argument_of_type_0_is_not_assignable_to_parameter_of_type_1,
        ) && self.exact_optional_property_types
            && !self
                .get_exact_optional_unassignable_properties(source, target)
                .is_empty()
        {
            message = Some(diag::Argument_of_type_0_is_not_assignable_to_parameter_of_type_1_with_exactOptionalPropertyTypes_Colon_true_Consider_adding_undefined_to_the_types_of_the_target_s_properties);
        }
        let message = message.expect("message is set above");
        let chain_message = self.get_chain_message(r, 0);
        if msg_eq(chain_message, diag::Object_literal_may_only_specify_known_properties_and_0_does_not_exist_in_type_1)
            || msg_eq(chain_message, diag::Object_literal_may_only_specify_known_properties_but_0_does_not_exist_in_type_1_Did_you_mean_to_write_2)
        {
            // Suppress if next message is an excess property error
            return;
        } else if msg_eq(chain_message, diag::Excessive_complexity_comparing_types_0_and_1)
            || msg_eq(chain_message, diag::The_type_0_is_readonly_and_cannot_be_assigned_to_the_mutable_type_1)
        {
            // Suppress if next message is an excessive complexity/stack depth message for source and target or a readonly
            // vs. mutable error for source and target
            if self.chain_args_match(r, &[Some(generalized_source_type.as_str()), Some(target_type.as_str())]) {
                return;
            }
        } else if msg_eq(chain_message, diag::Property_0_is_missing_in_type_1_but_required_in_type_2) {
            // Suppress if next message is a missing property message for source and target and we're not
            // reporting on conversion or interface implementation
            if !is_conversion_or_interface_implementation_message(message)
                && self.chain_args_match(r, &[None, Some(generalized_source_type.as_str()), Some(target_type.as_str())])
            {
                return;
            }
        } else if msg_eq(chain_message, diag::Type_0_is_missing_the_following_properties_from_type_1_Colon_2_and_3_more)
            || msg_eq(chain_message, diag::Type_0_is_missing_the_following_properties_from_type_1_Colon_2)
        {
            // Suppress if next message is a missing property message for source and target and we're not
            // reporting on conversion or interface implementation
            if !is_conversion_or_interface_implementation_message(message)
                && self.chain_args_match(r, &[Some(generalized_source_type.as_str()), Some(target_type.as_str())])
            {
                return;
            }
        }
        self.report_error(r, message, args![generalized_source_type, target_type]);
    }

    // Go: checker/relater.go:4865 reportError
    pub fn report_error(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        mut message: &'static Message,
        mut args: Vec<String>,
    ) {
        if std::ptr::eq(message, diag::Types_of_property_0_are_incompatible) {
            // Suppress if next message is an excess property error
            let chain_message = self.get_chain_message(r, 0);
            if msg_eq(chain_message, diag::Object_literal_may_only_specify_known_properties_and_0_does_not_exist_in_type_1)
                || msg_eq(chain_message, diag::Object_literal_may_only_specify_known_properties_but_0_does_not_exist_in_type_1_Did_you_mean_to_write_2)
            {
                return;
            }
            // Transform a property incompatibility message for property 'x' followed by some elaboration message
            // followed by a signature return type incompatibility message into a single return type incompatibility
            // message for 'x()' or 'x(...)'
            let mut arg = String::new();
            let chain_message = self.get_chain_message(r, 1);
            if msg_eq(
                chain_message,
                diag::Call_signatures_with_no_arguments_have_incompatible_return_types_0_and_1,
            ) {
                arg = get_property_name_arg(&args[0]) + "()";
            } else if msg_eq(
                chain_message,
                diag::Construct_signatures_with_no_arguments_have_incompatible_return_types_0_and_1,
            ) {
                arg = "new ".to_string() + &get_property_name_arg(&args[0]) + "()";
            } else if msg_eq(
                chain_message,
                diag::Call_signature_return_types_0_and_1_are_incompatible,
            ) {
                arg = get_property_name_arg(&args[0]) + "(...)";
            } else if msg_eq(
                chain_message,
                diag::Construct_signature_return_types_0_and_1_are_incompatible,
            ) {
                arg = "new ".to_string() + &get_property_name_arg(&args[0]) + "(...)";
            }
            if !arg.is_empty() {
                message = diag::The_types_returned_by_0_are_incompatible_between_these_types;
                args[0] = arg;
                let mut rb = r.borrow_mut();
                let next_next = rb
                    .error_chain
                    .as_ref()
                    .unwrap()
                    .next
                    .as_ref()
                    .unwrap()
                    .next
                    .clone();
                rb.error_chain = next_next;
            }
            // Transform a property incompatibility message for property 'x' followed by some elaboration message
            // followed by a property incompatibility message for property 'y' into a single property incompatibility
            // message for 'x.y'
            let chain_message = self.get_chain_message(r, 1);
            if msg_eq(chain_message, diag::Types_of_property_0_are_incompatible)
                || msg_eq(
                    chain_message,
                    diag::The_types_of_0_are_incompatible_between_these_types,
                )
                || msg_eq(
                    chain_message,
                    diag::The_types_returned_by_0_are_incompatible_between_these_types,
                )
            {
                let head = get_property_name_arg(&args[0]);
                let arg: String;
                {
                    let mut rb = r.borrow_mut();
                    let next = rb.error_chain.as_ref().unwrap().next.clone().unwrap();
                    let tail = get_property_name_arg(&next.args[0]);
                    arg = add_to_dotted_name(&head, &tail);
                    rb.error_chain = next.next.clone();
                }
                if std::ptr::eq(message, diag::Types_of_property_0_are_incompatible) {
                    message = diag::The_types_of_0_are_incompatible_between_these_types;
                }
                self.report_error(r, message, args![arg]);
                return;
            }
        }
        let mut rb = r.borrow_mut();
        let next = rb.error_chain.take();
        rb.error_chain = Some(Rc::new(ErrorChain {
            next,
            message,
            args,
        }));
    }
}

// Go: checker/relater.go:4913 addToDottedName
pub fn add_to_dotted_name(head: &str, tail: &str) -> String {
    let mut head = head.to_string();
    if head.starts_with("new ") {
        head = "(".to_string() + &head + ")";
    }
    let mut pos = 0;
    loop {
        if tail[pos..].starts_with('(') {
            pos += 1;
        } else if tail[pos..].starts_with("new ") {
            pos += 4;
        } else {
            break;
        }
    }
    let prefix = &tail[..pos];
    let suffix = &tail[pos..];
    if suffix.starts_with('[') {
        return prefix.to_string() + &head + suffix;
    }
    prefix.to_string() + &head + "." + suffix
}

impl<'a> Checker<'a> {
    // Go: checker/relater.go:4935 getChainMessage
    pub fn get_chain_message(
        &self,
        r: &Rc<RefCell<Relater>>,
        mut index: i32,
    ) -> Option<&'static Message> {
        let mut e = r.borrow().error_chain.clone();
        loop {
            let Some(chain) = e else {
                return None;
            };
            if index == 0 {
                return Some(chain.message);
            }
            e = chain.next.clone();
            index -= 1;
        }
    }

    // Return true if the arguments of the first entry on the error chain match the
    // given arguments (where nil acts as a wildcard).
    // PORT: Go `args ...any` holds strings or nil; a nil wildcard is `None`.
    // Go panics on a nil chain or a short args list; so does this port.
    // Go: checker/relater.go:4951 chainArgsMatch
    pub fn chain_args_match(&self, r: &Rc<RefCell<Relater>>, args: &[Option<&str>]) -> bool {
        let rb = r.borrow();
        let chain = rb.error_chain.as_ref().unwrap();
        for (i, a) in args.iter().enumerate() {
            if let Some(a) = a {
                if *a != chain.args[i] {
                    return false;
                }
            }
        }
        true
    }
}

// PORT: Go takes `arg any` and asserts a string; diagnostic args are
// `String` in this port.
// Go: checker/relater.go:4960 getPropertyNameArg
pub fn get_property_name_arg(arg: &str) -> String {
    let s = arg.as_bytes();
    if !s.is_empty() && (s[0] == b'"' || s[0] == b'\'' || s[0] == b'`') {
        return "[".to_string() + arg + "]";
    }
    arg.to_string()
}

// Go: checker/relater.go:4968 isConversionOrInterfaceImplementationMessage
pub fn is_conversion_or_interface_implementation_message(message: &'static Message) -> bool {
    std::ptr::eq(message, diag::Class_0_incorrectly_implements_interface_1)
        || std::ptr::eq(message, diag::Class_0_incorrectly_implements_class_1_Did_you_mean_to_extend_1_and_inherit_its_members_as_a_subclass)
        || std::ptr::eq(message, diag::Conversion_of_type_0_to_type_1_may_be_a_mistake_because_neither_type_sufficiently_overlaps_with_the_other_If_this_was_intentional_convert_the_expression_to_unknown_first)
}

// Go: checker/relater.go:4977 chainDepth
pub fn chain_depth(chain: &Option<Rc<ErrorChain>>) -> i32 {
    let mut depth = 0;
    let mut chain = chain.clone();
    while let Some(c) = chain {
        depth += 1;
        chain = c.next.clone();
    }
    depth
}
