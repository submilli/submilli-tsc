//! Narrowing by conditions, predicates, `typeof`, `instanceof`, `in`, equality,
//! discriminants and switches.

use crate::checker::profile::Equality;
use crate::prelude::*;
use std::sync::LazyLock;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:32128 getTargetType
    // PORT: Go has both a package func `getTargetType` (checker.go:20002, ported in
    // `checker/types/base_types.rs` as `Checker::get_target_type`) and this method with identical logic.
    // Both would be `get_target_type` on `Checker`, so this one gets a `_method` suffix.
    // Callers of either Go form can use `get_target_type`.
    pub fn get_target_type_method(&self, t: TypeId) -> TypeId {
        if self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE) {
            return self.ty(t).as_type_reference().object.target;
        }
        t
    }

    // Go: checker/checker.go:32135 getNarrowableTypeForReference
    pub fn get_narrowable_type_for_reference(
        &mut self,
        t: TypeId,
        reference: Node,
        check_mode: CheckMode,
    ) -> TypeId {
        let mut t = t;
        if self.is_no_infer_type(t) {
            t = self.ty(t).as_substitution_type().base_type;
        }
        // When the type of a reference is or contains an instantiable type with a union type constraint, and
        // when the reference is in a constraint position (where it is known we'll obtain the apparent type) or
        // has a contextual type containing no top-level instantiables (meaning constraints will determine
        // assignability), we substitute constraints for all instantiables in the type of the reference to give
        // control flow analysis an opportunity to narrow it further. For example, for a reference of a type
        // parameter type 'T extends string | undefined' with a contextual type 'string', we substitute
        // 'string | undefined' to give control flow analysis the opportunity to narrow to type 'string'.
        let substitute_constraints = !check_mode.intersects(CheckMode::INFERENTIAL)
            && self.some_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.is_generic_type_with_union_constraint(t)
            })
            && (self.is_constraint_position(t, reference)
                || self.has_contextual_type_with_no_generic_types(reference, check_mode));
        if substitute_constraints {
            return self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.get_base_constraint_or_type(t)
            });
        }
        t
    }

    // Go: checker/checker.go:32153 isConstraintPosition
    pub fn is_constraint_position(&mut self, t: TypeId, node: Node) -> bool {
        let parent = node.parent(self.ast);
        // In an element access obj[x], we consider obj to be in a constraint position, except when obj is of
        // a generic type without a nullable constraint and x is a generic type. This is because when both obj
        // and x are of generic types T and K, we want the resulting type to be T[K].
        if is_property_access_expression(self.ast, parent) || is_qualified_name(self.ast, parent) {
            return true;
        }
        if (is_call_expression(self.ast, parent) || is_new_expression(self.ast, parent))
            && parent.expression(self.ast) == node
        {
            return true;
        }
        is_element_access_expression(self.ast, parent)
            && parent.expression(self.ast) == node
            && !(self.some_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.is_generic_type_without_nullable_constraint(t)
            }) && {
                let index_type = self.get_type_of_expression(parent.argument_expression(self.ast));
                self.is_generic_index_type(index_type)
            })
    }

    // Go: checker/checker.go:32163 isGenericTypeWithUnionConstraint
    pub fn is_generic_type_with_union_constraint(&mut self, t: TypeId) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            return (0..self.ty(t).types().len())
                .any(|i| self.is_generic_type_with_union_constraint(self.type_at(t, i)));
        }
        if !self.ty(t).flags.intersects(TypeFlags::INSTANTIABLE) {
            return false;
        }
        let constraint = self.get_base_constraint_or_type(t);
        self.ty(constraint)
            .flags
            .intersects(TypeFlags::NULLABLE | TypeFlags::UNION)
    }

    // Go: checker/checker.go:32170 isGenericTypeWithoutNullableConstraint
    pub fn is_generic_type_without_nullable_constraint(&mut self, t: TypeId) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            return (0..self.ty(t).types().len())
                .any(|i| self.is_generic_type_without_nullable_constraint(self.type_at(t, i)));
        }
        if !self.ty(t).flags.intersects(TypeFlags::INSTANTIABLE) {
            return false;
        }
        let constraint = self.get_base_constraint_or_type(t);
        !self.maybe_type_of_kind(constraint, TypeFlags::NULLABLE)
    }

    // Go: checker/checker.go:32177 hasContextualTypeWithNoGenericTypes
    pub fn has_contextual_type_with_no_generic_types(
        &mut self,
        node: Node,
        check_mode: CheckMode,
    ) -> bool {
        // If check mode has `CheckMode.RestBindingElement`, we skip binding pattern contextual types,
        // as we want the type of a rest element to be generic when possible.
        // PORT: Go also excludes a JSX tag name (JSX is deleted, R-11).
        if is_identifier(self.ast, node)
            || is_property_access_expression(self.ast, node)
            || is_element_access_expression(self.ast, node)
        {
            let context_flags = if check_mode.intersects(CheckMode::REST_BINDING_ELEMENT) {
                ContextFlags::SKIP_BINDING_PATTERNS
            } else {
                ContextFlags::NONE
            };
            let contextual_type = self.get_contextual_type(node, context_flags);
            if contextual_type.is_some() {
                return !self.is_generic_type(contextual_type);
            }
        }
        false
    }

    // Go: checker/checker.go:32192 getNonUndefinedType
    pub fn get_non_undefined_type(&mut self, t: TypeId) -> TypeId {
        let mut type_or_constraint = t;
        if self.some_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.is_generic_type_with_undefined_constraint(t)
        }) {
            type_or_constraint = self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                if c.ty(t).flags.intersects(TypeFlags::INSTANTIABLE) {
                    return c.get_base_constraint_or_type(t);
                }
                t
            });
        }
        self.get_type_with_facts(type_or_constraint, TypeFacts::NE_UNDEFINED)
    }

    // Go: checker/checker.go:32205 isGenericTypeWithUndefinedConstraint
    pub fn is_generic_type_with_undefined_constraint(&mut self, t: TypeId) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::INSTANTIABLE) {
            let constraint = self.get_base_constraint_of_type(t);
            if constraint.is_some() {
                return self.maybe_type_of_kind(constraint, TypeFlags::UNDEFINED);
            }
        }
        false
    }

    // Go: checker/checker.go:32215 getActualTypeVariable
    pub fn get_actual_type_variable(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::SUBSTITUTION) {
            let base_type = self.ty(t).as_substitution_type().base_type;
            return self.get_actual_type_variable(base_type);
        }
        if flags.intersects(TypeFlags::INDEXED_ACCESS) {
            let t_object_type = self.ty(t).as_indexed_access_type().object_type;
            let t_index_type = self.ty(t).as_indexed_access_type().index_type;
            let object_type = self.get_actual_type_variable(t_object_type);
            let index_type = self.get_actual_type_variable(t_index_type);
            if object_type != t_object_type || index_type != t_index_type {
                // constvar1: this call can read lazy state that
                // `ConstTypeVariableMemo` does not guard.
                self.const_type_variable_memo.mark += 1;
                return self.get_indexed_access_type(object_type, index_type);
            }
        }
        self.get_non_distributed_type_parameter(t)
    }

    // Go: checker/flow.go:316 narrowTypeByTypePredicate
    pub fn narrow_type_by_type_predicate(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        predicate: TypePredicateId,
        call_expression: Node,
        assume_true: bool,
    ) -> TypeId {
        let mut t = t;
        // SUBMILLI INTERVENTION (O-43): the predicate of a call that the
        // layer's rule of a written type predicate leaves out narrows
        // nothing while it asks (`swap_left_out_tests`, row
        // `user-predicates`), none in `pin` mode; Go:
        // checker/flow.go:narrowTypeByTypePredicate
        if self.left_out_tests.has(call_expression) {
            return t;
        }
        let predicate_t = self.pred(predicate).t;
        // Don't narrow from 'any' if the predicate type is exactly 'Object' or 'Function'
        if predicate_t.is_some()
            && !(self.is_type_any(t)
                && (predicate_t == self.global_object_type
                    || predicate_t == self.global_function_type))
        {
            let predicate_argument = self.get_type_predicate_argument(predicate, call_expression);
            if predicate_argument.is_some() {
                let reference = f.reference;
                if self.is_matching_flow_reference(f, predicate_argument) {
                    return self.get_narrowed_type(
                        t,
                        predicate_t,
                        assume_true,
                        false, /*checkDerived*/
                    );
                }
                if self.strict_null_checks
                    && self.optional_chain_contains_reference(predicate_argument, reference)
                    && (assume_true && !self.has_type_facts(predicate_t, TypeFacts::EQ_UNDEFINED)
                        || !assume_true
                            && self.every_type(predicate_t, &mut |c, t| c.is_nullable_type(t)))
                {
                    t = self.get_adjusted_type_with_facts(t, TypeFacts::NE_UNDEFINED_OR_NULL);
                }
                let access = self.get_discriminant_property_access(f, predicate_argument, t);
                if access.is_some() {
                    return self.narrow_type_by_discriminant(t, access, &mut |c, t| {
                        c.get_narrowed_type(
                            t,
                            predicate_t,
                            assume_true,
                            false, /*checkDerived*/
                        )
                    });
                }
            }
        }
        t
    }

    // Go: checker/flow.go:338 narrowTypeByAssertion
    pub fn narrow_type_by_assertion(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        expr: Node,
    ) -> TypeId {
        let node = skip_parentheses(self.ast, expr);
        if node.kind(self.ast) == SyntaxKind::FalseKeyword {
            return self.unreachable_never_type;
        }
        if node.kind(self.ast) == SyntaxKind::BinaryExpression {
            if node.operator_token(self.ast).kind(self.ast) == SyntaxKind::AmpersandAmpersandToken {
                // SUBMILLI INTERVENTION (O-588): the left side tells nothing
                // of what the right one writes after it
                // (`left_side_is_silent`, row `later-operand-write`); Go:
                // checker/flow.go:narrowTypeByAssertion
                let left = if self.left_side_is_silent(f, t, node, true) {
                    t
                } else {
                    self.narrow_type_by_assertion(f, t, node.left(self.ast))
                };
                return self.narrow_type_by_assertion(f, left, node.right(self.ast));
            }
            if node.operator_token(self.ast).kind(self.ast) == SyntaxKind::BarBarToken {
                let left = self.narrow_type_by_assertion(f, t, node.left(self.ast));
                let right = self.narrow_type_by_assertion(f, t, node.right(self.ast));
                return self.get_union_type(&[left, right]);
            }
        }
        self.narrow_type(f, t, node, true /*assumeTrue*/)
    }

    // Go: checker/flow.go:377 narrowType
    // Narrow the given type based on the given expression having the assumed boolean value. The returned type
    // will be a subtype or the same type as the argument.
    pub fn narrow_type(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        expr: Node,
        assume_true: bool,
    ) -> TypeId {
        // for `a?.b`, we emulate a synthetic `a !== null && a !== undefined` condition for `a`
        // PERF: chkA. The parent, its kind and its operator are read once
        // (`node_parent_and_kind`), and the kind of `expr` once.
        // flowcost1: Go `ast.IsExpressionOfOptionalChainRoot(expr)` on the
        // same read of the parent: `IsOptionalChainRoot` is an optional
        // chain flag, a property or element access or call kind (not a
        // non-null expression) and a question dot token.
        let (parent, parent_kind) = node_parent_and_kind(self.ast, expr);
        if match parent_kind {
            SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::CallExpression => {
                !parent
                    .parser_flags(self.ast, NodeFlags::OPTIONAL_CHAIN)
                    .is_empty()
                    && parent.question_dot_token(self.ast).is_some()
                    && parent.expression(self.ast) == expr
            }
            SyntaxKind::BinaryExpression => {
                matches!(
                    parent.operator_token(self.ast).kind(self.ast),
                    SyntaxKind::QuestionQuestionToken | SyntaxKind::QuestionQuestionEqualsToken
                ) && parent.left(self.ast) == expr
            }
            _ => false,
        } {
            debug_assert!(
                is_expression_of_optional_chain_root(self.ast, expr)
                    || parent_kind == SyntaxKind::BinaryExpression
            );
            return self.narrow_type_by_optionality(f, t, expr, assume_true);
        }
        debug_assert!(!is_expression_of_optional_chain_root(self.ast, expr));
        let expr_kind = expr.kind(self.ast);
        match expr_kind {
            SyntaxKind::Identifier
            | SyntaxKind::ThisKeyword
            | SyntaxKind::SuperKeyword
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => {
                if expr_kind == SyntaxKind::Identifier {
                    // When narrowing a reference to a const variable, non-assigned parameter, or readonly property, we inline
                    // up to five levels of aliased conditional expressions that are themselves declared as const variables.
                    let reference = f.reference;
                    if !self.is_matching_flow_reference(f, expr) && self.inline_level < 5 {
                        let symbol = self.get_resolved_symbol(expr);
                        if self.is_constant_variable(symbol) {
                            let declaration = self.sym(symbol).value_declaration;
                            if declaration.is_some()
                                && is_variable_declaration(self.ast, declaration)
                                && declaration.type_(self.ast).is_nil()
                                && declaration.initializer(self.ast).is_some()
                                // SUBMILLI INTERVENTION (O-43): while the
                                // layer's rule of a written type predicate
                                // asks (row `user-predicates`), a condition is
                                // read through its name for a member too
                                // (`Checker::proves_members`), and one tested
                                // before a write for none
                                // (`swap_left_out_tests`); as at the pin at
                                // any other time; Go:
                                // checker/flow.go:narrowType
                                && (self.proves_members || self.is_constant_reference(reference))
                                && !self.left_out_tests.has_name(declaration)
                            {
                                self.inline_level += 1;
                                let result = self.narrow_type(
                                    f,
                                    t,
                                    declaration.initializer(self.ast),
                                    assume_true,
                                );
                                self.inline_level -= 1;
                                return result;
                            }
                        }
                    }
                    // fallthrough
                }
                return self.narrow_type_by_truthiness(f, t, expr, assume_true);
            }
            SyntaxKind::CallExpression => {
                return self.narrow_type_by_call_expression(f, t, expr, assume_true);
            }
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => {
                return self.narrow_type(f, t, expr.expression(self.ast), assume_true);
            }
            SyntaxKind::BinaryExpression => {
                return self.narrow_type_by_binary_expression(f, t, expr, assume_true);
            }
            SyntaxKind::PrefixUnaryExpression => {
                if expr.operator(self.ast) == SyntaxKind::ExclamationToken {
                    return self.narrow_type(f, t, expr.operand(self.ast), !assume_true);
                }
            }
            _ => {}
        }
        t
    }

    // Go: checker/flow.go:415 narrowTypeByOptionality
    pub fn narrow_type_by_optionality(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        expr: Node,
        assume_present: bool,
    ) -> TypeId {
        let reference = f.reference;
        if self.is_matching_flow_reference(f, expr) {
            return self.get_adjusted_type_with_facts(
                t,
                if assume_present {
                    TypeFacts::NE_UNDEFINED_OR_NULL
                } else {
                    TypeFacts::EQ_UNDEFINED_OR_NULL
                },
            );
        }
        let access = self.get_discriminant_property_access(f, expr, t);
        if access.is_some() {
            return self.narrow_type_by_discriminant(t, access, &mut |c, t| {
                c.get_type_with_facts(
                    t,
                    if assume_present {
                        TypeFacts::NE_UNDEFINED_OR_NULL
                    } else {
                        TypeFacts::EQ_UNDEFINED_OR_NULL
                    },
                )
            });
        }
        t
    }

    // Go: checker/flow.go:428 narrowTypeByTruthiness
    pub fn narrow_type_by_truthiness(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        expr: Node,
        assume_true: bool,
    ) -> TypeId {
        let mut t = t;
        let reference = f.reference;
        // SUBMILLI INTERVENTION (O-190): where the walk asks what a type
        // predicate's body shows, the truth of a value or a member is
        // TypeScript's (`hook_truth_in_walk`, row
        // `empty-object-route-truthiness`, D-1209); Go:
        // checker/flow.go:narrowTypeByTruthiness
        let truth = self.hook_truth_in_walk(
            f,
            if assume_true {
                TypeFacts::TRUTHY
            } else {
                TypeFacts::FALSY
            },
        );
        if self.is_matching_flow_reference(f, expr) {
            return self.get_adjusted_type_with_facts(t, truth);
        }
        if self.strict_null_checks
            && assume_true
            && self.optional_chain_contains_reference(expr, reference)
        {
            t = self.get_adjusted_type_with_facts(t, TypeFacts::NE_UNDEFINED_OR_NULL);
        }
        let access = self.get_discriminant_property_access(f, expr, t);
        if access.is_some() {
            return self.narrow_type_by_discriminant(t, access, &mut |c, t| {
                c.get_type_with_facts(t, truth)
            });
        }
        t
    }

    // Go: checker/flow.go:444 narrowTypeByCallExpression
    pub fn narrow_type_by_call_expression(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        call_expression: Node,
        assume_true: bool,
    ) -> TypeId {
        // SUBMILLI INTERVENTION (O-43): `Boolean(v)` is the test `!!v` of a
        // predicate's value (`is_boolean_call`, row `user-predicates`); Go:
        // checker/flow.go:narrowTypeByCallExpression
        if self.is_boolean_call(call_expression) {
            return self.narrow_type(
                f,
                t,
                call_expression.arguments(self.ast).get(0),
                assume_true,
            );
        }
        let reference = f.reference;
        if self.has_matching_argument(call_expression, reference) {
            let mut predicate = TypePredicateId::NIL;
            if assume_true || !is_call_chain(self.ast, call_expression) {
                let signature = self.get_effects_signature(call_expression);
                if signature.is_some() {
                    predicate = self.get_type_predicate_of_signature(signature);
                }
            }
            if predicate.is_some()
                && (self.pred(predicate).kind == TypePredicateKind::THIS
                    || self.pred(predicate).kind == TypePredicateKind::IDENTIFIER)
            {
                return self.narrow_type_by_type_predicate(
                    f,
                    t,
                    predicate,
                    call_expression,
                    assume_true,
                );
            }
        }
        if self.contains_missing_type(t)
            && is_access_expression(self.ast, reference)
            && is_property_access_expression(self.ast, call_expression.expression(self.ast))
        {
            let call_access = call_expression.expression(self.ast);
            let candidate = self.get_reference_candidate(call_access.expression(self.ast));
            if self.is_matching_reference(reference.expression(self.ast), candidate)
                && is_identifier(self.ast, call_access.name(self.ast))
                && call_access.name(self.ast).text(self.ast) == "hasOwnProperty"
                && call_expression.arguments(self.ast).len() == 1
            {
                let argument = call_expression.arguments(self.ast).get(0);
                let (accessed_name, ok) = self.get_accessed_property_name(reference);
                if ok
                    && is_string_literal_like(self.ast, argument)
                    && self.ast.names.text(&accessed_name) == argument.text(self.ast)
                {
                    return self.get_type_with_facts(
                        t,
                        if assume_true {
                            TypeFacts::NE_UNDEFINED
                        } else {
                            TypeFacts::EQ_UNDEFINED
                        },
                    );
                }
            }
        }
        t
    }

    // Go: checker/flow.go:469 narrowTypeByBinaryExpression
    // PORT: Go takes `*ast.BinaryExpression`; this takes the node.
    pub fn narrow_type_by_binary_expression(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        expr: Node,
        assume_true: bool,
    ) -> TypeId {
        let mut t = t;
        let reference = f.reference;
        // PERF: flowcost1. The operator kind is read once (Go reads the
        // `OperatorToken.Kind` field for the switch and again for `operator`).
        let operator = expr.operator_token(self.ast).kind(self.ast);
        match operator {
            SyntaxKind::EqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken => {
                // SUBMILLI INTERVENTION (O-211): the right side tells nothing
                // of what the assignment writes, nor of anything where the
                // value may be the left's (`right_side_is_silent`, rows
                // `assigned-condition-old-value`, and O-205's and O-210's
                // `coalesce-` and `and-assignment-narrowing`); Go:
                // checker/flow.go:narrowTypeByBinaryExpression
                let outcome = Outcome::of_branch(assume_true);
                let narrowed = if self.right_side_is_silent(f, t, (expr, operator), outcome) {
                    t
                } else {
                    self.narrow_type(f, t, expr.right(self.ast), assume_true)
                };
                return self.narrow_type_by_truthiness(
                    f,
                    narrowed,
                    expr.left(self.ast),
                    assume_true,
                );
            }
            SyntaxKind::EqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken
            | SyntaxKind::EqualsEqualsEqualsToken
            | SyntaxKind::ExclamationEqualsEqualsToken => {
                let left = self.get_reference_candidate(expr.left(self.ast));
                let right = self.get_reference_candidate(expr.right(self.ast));
                // PERF: flowcost1. The kinds of `left` and `right` are read
                // once, for the `typeof` tests and the reference matches.
                let (left_kind, right_kind) = (left.kind(self.ast), right.kind(self.ast));
                if left_kind == SyntaxKind::TypeOfExpression
                    && is_string_literal_like(self.ast, right)
                {
                    return self.narrow_type_by_typeof(f, t, left, operator, right, assume_true);
                }
                if right_kind == SyntaxKind::TypeOfExpression
                    && is_string_literal_like(self.ast, left)
                {
                    return self.narrow_type_by_typeof(f, t, right, operator, left, assume_true);
                }
                if self.is_matching_reference_kinds(reference, f.reference_kind, left, left_kind) {
                    // SUBMILLI INTERVENTION (O-253): in `submilli` mode with
                    // the members that the one object of both sides may be of
                    // (`narrow_type_by_equality_in`, row
                    // `narrowing-equality-overlap`), here and below; Go:
                    // checker/flow.go:narrowTypeByBinaryExpression
                    let test = Equality {
                        at: expr,
                        operator,
                        value: right,
                    };
                    return self.narrow_type_by_equality_in(f, t, test, assume_true);
                }
                if self.is_matching_reference_kinds(reference, f.reference_kind, right, right_kind)
                {
                    let test = Equality {
                        at: expr,
                        operator,
                        value: left,
                    };
                    return self.narrow_type_by_equality_in(f, t, test, assume_true);
                }
                if self.strict_null_checks {
                    if self.optional_chain_contains_reference(left, reference) {
                        t = self.narrow_type_by_optional_chain_containment(
                            f,
                            t,
                            operator,
                            right,
                            assume_true,
                        );
                    } else if self.optional_chain_contains_reference(right, reference) {
                        t = self.narrow_type_by_optional_chain_containment(
                            f,
                            t,
                            operator,
                            left,
                            assume_true,
                        );
                    }
                }
                let left_access = self.get_discriminant_property_access(f, left, t);
                if left_access.is_some() {
                    let test = Equality {
                        at: expr,
                        operator,
                        value: right,
                    };
                    return self.narrow_type_by_discriminant_property(
                        f,
                        t,
                        left_access,
                        test,
                        assume_true,
                    );
                }
                let right_access = self.get_discriminant_property_access(f, right, t);
                if right_access.is_some() {
                    let test = Equality {
                        at: expr,
                        operator,
                        value: left,
                    };
                    return self.narrow_type_by_discriminant_property(
                        f,
                        t,
                        right_access,
                        test,
                        assume_true,
                    );
                }
                if self.is_matching_constructor_reference(f, left) {
                    return self.narrow_type_by_constructor(t, operator, right, assume_true);
                }
                if self.is_matching_constructor_reference(f, right) {
                    return self.narrow_type_by_constructor(t, operator, left, assume_true);
                }
                if is_boolean_literal(self.ast, right) && !is_access_expression(self.ast, left) {
                    let sides = (left, right);
                    return self.narrow_type_by_boolean_comparison(f, t, expr, sides, assume_true);
                }
                if is_boolean_literal(self.ast, left) && !is_access_expression(self.ast, right) {
                    let sides = (right, left);
                    return self.narrow_type_by_boolean_comparison(f, t, expr, sides, assume_true);
                }
            }
            SyntaxKind::InstanceOfKeyword => {
                return self.narrow_type_by_instanceof(f, t, expr, assume_true);
            }
            SyntaxKind::InKeyword => {
                if is_private_identifier(self.ast, expr.left(self.ast)) {
                    return self.narrow_type_by_private_identifier_in_in_expression(
                        f,
                        t,
                        expr,
                        assume_true,
                    );
                }
                let target = self.get_reference_candidate(expr.right(self.ast));
                if self.contains_missing_type(t)
                    && is_access_expression(self.ast, reference)
                    && self.is_matching_reference(reference.expression(self.ast), target)
                {
                    let left_type = self.get_type_of_expression(expr.left(self.ast));
                    if self.is_type_usable_as_property_name(left_type) {
                        let (accessed_name, ok) = self.get_accessed_property_name(reference);
                        if ok
                            && self.ast.names.text(&accessed_name)
                                == self.get_property_name_from_type(left_type)
                        {
                            return self.get_type_with_facts(
                                t,
                                if assume_true {
                                    TypeFacts::NE_UNDEFINED
                                } else {
                                    TypeFacts::EQ_UNDEFINED
                                },
                            );
                        }
                    }
                }
                if self.is_matching_flow_reference(f, target) {
                    let left_type = self.get_type_of_expression(expr.left(self.ast));
                    if self.is_type_usable_as_property_name(left_type) {
                        return self.narrow_type_by_in_keyword(f, t, left_type, assume_true);
                    }
                }
            }
            SyntaxKind::CommaToken => {
                return self.narrow_type(f, t, expr.right(self.ast), assume_true);
            }
            SyntaxKind::AmpersandAmpersandToken => {
                // Ordinarily we won't see && and || expressions in control flow analysis because the Binder breaks those
                // expressions down to individual conditional control flows. However, we may encounter them when analyzing
                // aliased conditional expressions.
                if assume_true {
                    // SUBMILLI INTERVENTION (O-588): where both sides ran, the
                    // left one tells nothing of what the right one writes
                    // (`left_side_is_silent`, row `later-operand-write`),
                    // here and of the `||` below; Go:
                    // checker/flow.go:narrowTypeByBinaryExpression
                    let left = if self.left_side_is_silent(f, t, expr, true) {
                        t
                    } else {
                        self.narrow_type(f, t, expr.left(self.ast), true /*assumeTrue*/)
                    };
                    return self.narrow_type(
                        f,
                        left,
                        expr.right(self.ast),
                        true, /*assumeTrue*/
                    );
                }
                let left = self.narrow_type(f, t, expr.left(self.ast), false /*assumeTrue*/);
                let right = self.narrow_type(f, t, expr.right(self.ast), false /*assumeTrue*/);
                return self.get_union_type(&[left, right]);
            }
            SyntaxKind::BarBarToken => {
                if assume_true {
                    let left =
                        self.narrow_type(f, t, expr.left(self.ast), true /*assumeTrue*/);
                    let right =
                        self.narrow_type(f, t, expr.right(self.ast), true /*assumeTrue*/);
                    return self.get_union_type(&[left, right]);
                }
                let left = if self.left_side_is_silent(f, t, expr, false) {
                    t
                } else {
                    self.narrow_type(f, t, expr.left(self.ast), false /*assumeTrue*/)
                };
                return self.narrow_type(f, left, expr.right(self.ast), false /*assumeTrue*/);
            }
            _ => {}
        }
        t
    }
    // Go: checker/flow.go:556 narrowTypeByEquality
    pub fn narrow_type_by_equality(
        &mut self,
        t: TypeId,
        operator: SyntaxKind,
        value: Node,
        assume_true: bool,
    ) -> TypeId {
        let mut assume_true = assume_true;
        if self.ty(t).flags.intersects(TypeFlags::ANY) {
            return t;
        }
        if operator == SyntaxKind::ExclamationEqualsToken
            || operator == SyntaxKind::ExclamationEqualsEqualsToken
        {
            assume_true = !assume_true;
        }
        let value_type = self.get_type_of_expression(value);
        // SUBMILLI INTERVENTION (O-11): in `submilli` mode `==` and `!=`
        // narrow as `===` and `!==` (`hook_loose_eq_as_strict`, row
        // `loose-eq-as-strict`, D-887), but against a value all `null` and
        // `undefined` (row `eq-null`'s); Go: checker/flow.go:narrowTypeByEquality
        let operator = self.hook_loose_eq_as_strict(operator, value_type);
        let double_equals = operator == SyntaxKind::EqualsEqualsToken
            || operator == SyntaxKind::ExclamationEqualsToken;
        let value_flags = self.ty(value_type).flags;
        if value_flags.intersects(TypeFlags::NULLABLE) {
            if !self.strict_null_checks {
                return t;
            }
            let facts = if double_equals {
                if assume_true {
                    TypeFacts::EQ_UNDEFINED_OR_NULL
                } else {
                    TypeFacts::NE_UNDEFINED_OR_NULL
                }
            } else if value_flags.intersects(TypeFlags::NULL) {
                if assume_true {
                    TypeFacts::EQ_NULL
                } else {
                    TypeFacts::NE_NULL
                }
            } else if assume_true {
                TypeFacts::EQ_UNDEFINED
            } else {
                TypeFacts::NE_UNDEFINED
            };
            return self.get_adjusted_type_with_facts(t, facts);
        }
        if assume_true {
            // PORT: perf. A union is compared with itself: what the scan looks for
            // decides nothing where the value is a union, and each member stays
            // (D-2113).
            let is_same_union = t == value_type && self.ty(t).flags.intersects(TypeFlags::UNION);
            if !double_equals
                && !is_same_union
                && (self.ty(t).flags.intersects(TypeFlags::UNKNOWN)
                    || self.some_type(t, &mut |c, t| c.is_empty_anonymous_object_type(t)))
            {
                if value_flags.intersects(TypeFlags::PRIMITIVE | TypeFlags::NON_PRIMITIVE)
                    || self.is_empty_anonymous_object_type(value_type)
                {
                    return value_type;
                }
                if value_flags.intersects(TypeFlags::OBJECT) {
                    return self.non_primitive_type;
                }
            }
            if !double_equals
                && value_flags.intersects(TypeFlags::PRIMITIVE)
                && self.is_uniform_union_type(t)
            {
                let regular_type = self.get_regular_type_of_literal_type(value_type);
                if self.union_contains_type(t, regular_type, false /*matchSymbol*/) {
                    return regular_type;
                }
            }
            // PORT: perf. A member of a union is comparable to the union, which the
            // relation finds at the end of its walk (D-2113): a chain of
            // `if (a === b)` asks it of each member at each `if`, through those
            // before it.
            let filtered_type = if is_same_union {
                t
            } else {
                self.filter_type(t, &mut |c, t| {
                    c.is_union_member(t, value_type)
                        || c.are_types_comparable(t, value_type)
                        || double_equals && c.is_coercible_under_double_equals(t, value_type)
                })
            };
            // PORT: perf. (A union of objects has no primitive to replace.)
            if self.holds_only(filtered_type, TypeFlags::OBJECT) {
                return filtered_type;
            }
            return self.replace_primitives_with_literals(filtered_type, value_type);
        }
        if self.is_unit_type(value_type) {
            if self.is_uniform_union_type(t) {
                let regular_type = self.get_regular_type_of_literal_type(value_type);
                let filtered_type = self.remove_type(t, regular_type);
                if filtered_type != t {
                    return filtered_type;
                }
                // PORT: perf. A string literal that is none of a union of them
                // is comparable to none (D-2113): a chain of tests of N
                // discriminants asks it of N unions at each.
                if value_flags == TypeFlags::STRING_LITERAL
                    && self.holds_only(t, TypeFlags::STRING_LITERAL)
                {
                    return t;
                }
            }
            return self.filter_type(t, &mut |c, t| {
                !(c.is_unit_like_type(t) && c.are_types_comparable(t, value_type))
            });
        }
        t
    }

    /// Whether the type `t` is a member of `of`, a union.
    fn is_union_member(&self, t: TypeId, of: TypeId) -> bool {
        let of = self.ty(of);
        of.flags.intersects(TypeFlags::UNION) && self.contains_type(of.types(), t)
    }

    /// Whether `t` is a union each of whose members has the flags `flags` and no
    /// others (a string literal that is no enum member, an object). The members are
    /// sorted by their flags first (`compare_types`), so the first and the last say
    /// it of them all.
    fn holds_only(&self, t: TypeId, flags: TypeFlags) -> bool {
        let t = self.ty(t);
        if !t.flags.intersects(TypeFlags::UNION) {
            return false;
        }
        let members = t.types_list();
        [members.first(), members.last()]
            .into_iter()
            .all(|member| member.is_some_and(|&member| self.ty(member).flags == flags))
    }

    // Go: checker/flow.go:614 narrowTypeByTypeof
    // PORT: Go takes `*ast.TypeOfExpression`; this takes the node.
    pub fn narrow_type_by_typeof(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        type_of_expr: Node,
        operator: SyntaxKind,
        literal: Node,
        assume_true: bool,
    ) -> TypeId {
        let mut t = t;
        let mut assume_true = assume_true;
        // We have '==', '!=', '===', or !==' operator with 'typeof xxx' and string literal operands
        if operator == SyntaxKind::ExclamationEqualsToken
            || operator == SyntaxKind::ExclamationEqualsEqualsToken
        {
            assume_true = !assume_true;
        }
        let reference = f.reference;
        let target = self.get_reference_candidate(type_of_expr.expression(self.ast));
        if !self.is_matching_flow_reference(f, target) {
            if self.strict_null_checks
                && self.optional_chain_contains_reference(target, reference)
                && assume_true == (literal.text(self.ast) != "undefined")
            {
                t = self.get_adjusted_type_with_facts(t, TypeFacts::NE_UNDEFINED_OR_NULL);
            }
            let property_access = self.get_discriminant_property_access(f, target, t);
            if property_access.is_some() {
                return self.narrow_type_by_discriminant(t, property_access, &mut |c, t| {
                    c.narrow_type_by_literal_expression(t, literal, assume_true)
                });
            }
            return t;
        }
        // SUBMILLI INTERVENTION (O-661): in `submilli` mode a literal type
        // beside `void` is left as the primitive type that the test names
        // (`hook_void_value_test`, row `void-value-test`); Go:
        // checker/flow.go:narrowTypeByTypeof
        let tested = self.narrow_type_by_literal_expression(t, literal, assume_true);
        self.hook_void_value_test(f, type_of_expr, t, tested)
    }
}

// Go: checker/flow.go:635 typeofNEFacts
// PORT: Go package map var; read with `TYPEOF_NE_FACTS.get(name)`.
pub static TYPEOF_NE_FACTS: LazyLock<FxHashMap<&'static str, TypeFacts>> = LazyLock::new(|| {
    let mut m = FxHashMap::default();
    m.insert("string", TypeFacts::TYPEOF_NE_STRING);
    m.insert("number", TypeFacts::TYPEOF_NE_NUMBER);
    m.insert("bigint", TypeFacts::TYPEOF_NE_BIG_INT);
    m.insert("boolean", TypeFacts::TYPEOF_NE_BOOLEAN);
    m.insert("symbol", TypeFacts::TYPEOF_NE_SYMBOL);
    m.insert("undefined", TypeFacts::NE_UNDEFINED);
    m.insert("object", TypeFacts::TYPEOF_NE_OBJECT);
    m.insert("function", TypeFacts::TYPEOF_NE_FUNCTION);
    m
});

impl<'a> Checker<'a> {
    // Go: checker/flow.go:646 narrowTypeByLiteralExpression
    pub fn narrow_type_by_literal_expression(
        &mut self,
        t: TypeId,
        literal: Node,
        assume_true: bool,
    ) -> TypeId {
        if assume_true {
            return self.narrow_type_by_type_name(t, literal.text(self.ast));
        }
        let facts = match TYPEOF_NE_FACTS.get(literal.text(self.ast)) {
            Some(facts) => *facts,
            None => TypeFacts::TYPEOF_NE_HOST_OBJECT,
        };
        self.get_adjusted_type_with_facts(t, facts)
    }

    // Go: checker/flow.go:657 narrowTypeByTypeName
    pub fn narrow_type_by_type_name(&mut self, t: TypeId, type_name: &str) -> TypeId {
        // SUBMILLI INTERVENTION (O-586): in `submilli` mode `void`, whose
        // value may be of any type, stays (`hook_void_of_type_name`, row
        // `void-object-test`); Go: checker/flow.go:narrowTypeByTypeName
        if let Some(kept) = self.hook_void_of_type_name(t, type_name) {
            return kept;
        }
        match type_name {
            "string" => {
                let implied = self.string_type;
                return self.narrow_type_by_type_facts(t, implied, TypeFacts::TYPEOF_EQ_STRING);
            }
            "number" => {
                let implied = self.number_type;
                return self.narrow_type_by_type_facts(t, implied, TypeFacts::TYPEOF_EQ_NUMBER);
            }
            "bigint" => {
                let implied = self.bigint_type;
                return self.narrow_type_by_type_facts(t, implied, TypeFacts::TYPEOF_EQ_BIG_INT);
            }
            "boolean" => {
                let implied = self.boolean_type;
                return self.narrow_type_by_type_facts(t, implied, TypeFacts::TYPEOF_EQ_BOOLEAN);
            }
            "symbol" => {
                let implied = self.es_symbol_type;
                return self.narrow_type_by_type_facts(t, implied, TypeFacts::TYPEOF_EQ_SYMBOL);
            }
            "object" => {
                if self.ty(t).flags.intersects(TypeFlags::ANY) {
                    return t;
                }
                let non_primitive_type = self.non_primitive_type;
                let null_type = self.null_type;
                let object_part = self.narrow_type_by_type_facts(
                    t,
                    non_primitive_type,
                    TypeFacts::TYPEOF_EQ_OBJECT,
                );
                let null_part = self.narrow_type_by_type_facts(t, null_type, TypeFacts::EQ_NULL);
                return self.get_union_type(&[object_part, null_part]);
            }
            "function" => {
                if self.ty(t).flags.intersects(TypeFlags::ANY) {
                    return t;
                }
                let implied = self.global_function_type;
                return self.narrow_type_by_type_facts(t, implied, TypeFacts::TYPEOF_EQ_FUNCTION);
            }
            "undefined" => {
                let implied = self.undefined_type;
                return self.narrow_type_by_type_facts(t, implied, TypeFacts::EQ_UNDEFINED);
            }
            _ => {}
        }
        let implied = self.non_primitive_type;
        self.narrow_type_by_type_facts(t, implied, TypeFacts::TYPEOF_EQ_HOST_OBJECT)
    }

    // Go: checker/flow.go:685 narrowTypeByTypeFacts
    pub fn narrow_type_by_type_facts(
        &mut self,
        t: TypeId,
        implied_type: TypeId,
        facts: TypeFacts,
    ) -> TypeId {
        let strict_subtype_relation = self.strict_subtype_relation.clone();
        self.map_type(t, &mut |c, t| {
            if c.is_type_related_to(t, implied_type, &strict_subtype_relation) {
                if c.has_type_facts(t, facts) {
                    return t;
                }
                // SUBMILLI INTERVENTION (O-18): a type that a test of
                // `typeof x === "function"` narrowed to the global
                // `Function` keeps itself at the same test again
                // (`hook_function_again`, row `no-function-type`, I-778); Go:
                // checker/flow.go:narrowTypeByTypeFacts
                if c.hook_function_again(t, implied_type) {
                    return t;
                }
                return c.never_type;
            } else if c.is_type_subtype_of(implied_type, t) {
                return implied_type;
            } else if c.has_type_facts(t, facts) {
                return c.get_intersection_type(&[t, implied_type]);
            }
            c.never_type
        })
    }

    // Go: checker/flow.go:702 narrowTypeByDiscriminantProperty
    pub(crate) fn narrow_type_by_discriminant_property(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        access: Node,
        test: Equality,
        assume_true: bool,
    ) -> TypeId {
        let Equality {
            operator, value, ..
        } = test;
        if (operator == SyntaxKind::EqualsEqualsEqualsToken
            || operator == SyntaxKind::ExclamationEqualsEqualsToken)
            && self.ty(t).flags.intersects(TypeFlags::UNION)
        {
            let key_property_name = self.get_key_property_name(t);
            // SUBMILLI INTERVENTION (O-135): the map by the key property is
            // of the stated types, so a union with a brand whose key is
            // phantom is narrowed by the reads' types below
            // (`hook_phantom_key`, row `brand-member`, D-987); Go:
            // checker/flow.go:narrowTypeByDiscriminantProperty
            if !key_property_name.is_empty() && !self.hook_phantom_key(t, &key_property_name) {
                let (accessed_name, ok) = self.get_accessed_property_name(access);
                if ok && key_property_name == self.ast.names.text(&accessed_name) {
                    let value_type = self.get_type_of_expression(value);
                    let candidate = self.get_constituent_type_for_key_type(t, value_type);
                    if candidate.is_some() {
                        if assume_true && operator == SyntaxKind::EqualsEqualsEqualsToken
                            || !assume_true && operator == SyntaxKind::ExclamationEqualsEqualsToken
                        {
                            return candidate;
                        }
                        let prop_type = self.get_type_of_property_of_type(
                            candidate,
                            &self.ast.names.intern(&key_property_name),
                        );
                        if prop_type.is_some() && self.is_unit_type(prop_type) {
                            return self.remove_type(t, candidate);
                        }
                        return t;
                    }
                }
            }
        }
        // SUBMILLI INTERVENTION (O-253): a property's type too keeps, in
        // `submilli` mode, the members that the one object of both sides may
        // be of (`narrow_type_by_property_equality_in`, row
        // `narrowing-equality-overlap`); Go:
        // checker/flow.go:narrowTypeByDiscriminantProperty
        self.narrow_type_by_property_equality_in(f, t, access, test, assume_true)
    }

    // Go: checker/flow.go:725 narrowTypeByDiscriminant
    pub fn narrow_type_by_discriminant(
        &mut self,
        t: TypeId,
        access: Node,
        narrow_type: &mut dyn FnMut(&mut Checker, TypeId) -> TypeId,
    ) -> TypeId {
        let (prop_name, ok) = self.get_accessed_property_name(access);
        if !ok {
            return t;
        }
        let optional_chain = is_optional_chain(self.ast, access);
        let remove_nullable = self.strict_null_checks
            && (optional_chain || is_non_null_access(self.ast, access))
            && self.maybe_type_of_kind(t, TypeFlags::NULLABLE);
        let mut non_null_type = t;
        if remove_nullable {
            non_null_type = self.get_type_with_facts(t, TypeFacts::NE_UNDEFINED_OR_NULL);
        }
        let mut prop_type = self.get_type_of_property_of_type(non_null_type, &prop_name);
        if prop_type.is_nil() {
            return t;
        }
        // SUBMILLI INTERVENTION (O-135): the discriminant of a brand is the
        // read's, `undefined` where it is phantom (`hook_brand_member`, row
        // `brand-member`, D-987); Go: checker/flow.go:narrowTypeByDiscriminant
        prop_type = self.hook_brand_member(non_null_type, &prop_name, prop_type);
        if remove_nullable && optional_chain {
            prop_type = self.get_optional_type(prop_type, false);
        }
        let narrowed_prop_type = narrow_type(self, prop_type);
        self.filter_type(t, &mut |c, t| {
            let mut discriminant_type =
                c.get_type_of_property_or_index_signature_of_type(t, &prop_name);
            if discriminant_type.is_nil() {
                discriminant_type = c.unknown_type;
            } else {
                // SUBMILLI INTERVENTION (O-135): as the property's above; Go:
                // checker/flow.go:narrowTypeByDiscriminant
                discriminant_type = c.hook_brand_member(t, &prop_name, discriminant_type);
            }
            !c.ty(discriminant_type).flags.intersects(TypeFlags::NEVER)
                && !c.ty(narrowed_prop_type).flags.intersects(TypeFlags::NEVER)
                && c.are_types_comparable(narrowed_prop_type, discriminant_type)
        })
    }

    // Go: checker/flow.go:750 isMatchingConstructorReference
    pub fn is_matching_constructor_reference(&mut self, f: &mut FlowState<'a>, expr: Node) -> bool {
        let mut name = Node::NIL;
        if is_property_access_expression(self.ast, expr) {
            name = expr.name(self.ast);
        } else if is_element_access_expression(self.ast, expr)
            && is_string_literal_like(self.ast, expr.argument_expression(self.ast))
        {
            name = expr.argument_expression(self.ast);
        }
        let reference = f.reference;
        name.is_some()
            && name.text(self.ast) == "constructor"
            && self.is_matching_flow_reference(f, expr.expression(self.ast))
    }

    // Go: checker/flow.go:760 narrowTypeByConstructor
    pub fn narrow_type_by_constructor(
        &mut self,
        t: TypeId,
        operator: SyntaxKind,
        identifier: Node,
        assume_true: bool,
    ) -> TypeId {
        // Do not narrow when checking inequality.
        if assume_true
            && operator != SyntaxKind::EqualsEqualsToken
            && operator != SyntaxKind::EqualsEqualsEqualsToken
            || !assume_true
                && operator != SyntaxKind::ExclamationEqualsToken
                && operator != SyntaxKind::ExclamationEqualsEqualsToken
        {
            return t;
        }
        // Get the type of the constructor identifier expression, if it is not a function then do not narrow.
        let identifier_type = self.get_type_of_expression(identifier);
        if !self.is_function_type(identifier_type) && !self.is_constructor_type(identifier_type) {
            return t;
        }
        // Get the prototype property of the type identifier so we can find out its type.
        let prototype_property = self.get_property_of_type(identifier_type, &Name::PROTOTYPE);
        if prototype_property.is_nil() {
            return t;
        }
        // Get the type of the prototype, if it is undefined, or the global `Object` or `Function` types then do not narrow.
        let prototype_type = self.get_type_of_symbol(prototype_property);
        let mut candidate = TypeId::NIL;
        if !self.is_type_any(prototype_type) {
            candidate = prototype_type;
        }
        if candidate.is_nil()
            || candidate == self.global_object_type
            || candidate == self.global_function_type
        {
            return t;
        }
        // If the type that is being narrowed is `any` then just return the `candidate` type since every type is a subtype of `any`.
        if self.is_type_any(t) {
            return candidate;
        }
        // Filter out types that are not considered to be "constructed by" the `candidate` type.
        self.filter_type(t, &mut |c, t| c.is_constructed_by(t, candidate))
    }

    // Go: checker/flow.go:794 isConstructedBy
    pub fn is_constructed_by(&mut self, source: TypeId, target: TypeId) -> bool {
        // If either the source or target type are a class type then we need to check that they are the same exact type.
        // This is because you may have a class `A` that defines some set of properties, and another class `B`
        // that defines the same set of properties as class `A`, in that case they are structurally the same
        // type, but when you do something like `instanceOfA.constructor === B` it will return false.
        let (source_flags, source_symbol) = {
            let s = self.ty(source);
            (s.flags, s.symbol)
        };
        let (target_flags, target_symbol) = {
            let t = self.ty(target);
            (t.flags, t.symbol)
        };
        // SUBMILLI INTERVENTION (O-30): in `submilli` mode a class that the
        // global scope renders as an interface beside a value of its name is
        // a class here too (`is_class_type`); Go:
        // checker/flow.go:isConstructedBy
        if source_flags.intersects(TypeFlags::OBJECT) && self.is_class_type(source)
            || target_flags.intersects(TypeFlags::OBJECT) && self.is_class_type(target)
        {
            return source_symbol == target_symbol;
        }
        // For all other types just check that the `source` type is a subtype of the `target` type.
        self.is_type_subtype_of(source, target)
    }

    // Go: checker/flow.go:806 narrowTypeByBooleanComparison
    // PORT: takes the comparison and its sides, the value and the boolean, for
    // Go's expression, boolean and operator.
    pub fn narrow_type_by_boolean_comparison(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        comparison: Node,
        (expr, bool_value): (Node, Node),
        assume_true: bool,
    ) -> TypeId {
        let operator = comparison.operator_token(self.ast).kind(self.ast);
        let are_equal = assume_true
            == (operator != SyntaxKind::ExclamationEqualsEqualsToken
                && operator != SyntaxKind::ExclamationEqualsToken);
        // SUBMILLI INTERVENTION (O-587): in `submilli` mode a value that is
        // not `true` may be truthy, and one that is not `false` falsy
        // (`hook_boolean_comparison`, row `boolean-comparison-truthiness`);
        // Go: checker/flow.go:narrowTypeByBooleanComparison
        let with_true = bool_value.kind(self.ast) == SyntaxKind::TrueKeyword;
        self.hook_boolean_comparison(f, t, (comparison, expr), with_true, are_equal)
    }

    // Go: checker/flow.go:811 narrowTypeByInstanceof
    // PORT: Go takes `*ast.BinaryExpression`; this takes the node.
    pub fn narrow_type_by_instanceof(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        expr: Node,
        assume_true: bool,
    ) -> TypeId {
        let reference = f.reference;
        let left = self.get_reference_candidate(expr.left(self.ast));
        if !self.is_matching_flow_reference(f, left) {
            if assume_true
                && self.strict_null_checks
                && self.optional_chain_contains_reference(left, reference)
            {
                return self.get_adjusted_type_with_facts(t, TypeFacts::NE_UNDEFINED_OR_NULL);
            }
            return t;
        }
        let right = expr.right(self.ast);
        let right_type = self.get_type_of_expression(right);
        let global_object_type = self.global_object_type;
        if !self.is_type_derived_from(right_type, global_object_type) {
            return t;
        }
        // if the right-hand side has an object type with a custom `[Symbol.hasInstance]` method, and that method
        // has a type predicate, use the type predicate to perform narrowing. This allows normal `object` types to
        // participate in `instanceof`, as per Step 2 of https://tc39.es/ecma262/#sec-instanceofoperator.
        let mut predicate = TypePredicateId::NIL;
        let signature = self.get_effects_signature(expr);
        if signature.is_some() {
            predicate = self.get_type_predicate_of_signature(signature);
        }
        if predicate.is_some()
            && self.pred(predicate).kind == TypePredicateKind::IDENTIFIER
            && self.pred(predicate).parameter_index == 0
        {
            let predicate_t = self.pred(predicate).t;
            return self.get_narrowed_type(t, predicate_t, assume_true, true /*checkDerived*/);
        }
        let global_function_type = self.global_function_type;
        if !self.is_type_derived_from(right_type, global_function_type) {
            return t;
        }
        let instance_type = self.map_type(right_type, &mut |c, t| c.get_instance_type(t));
        // Don't narrow from `any` if the target type is exactly `Object` or `Function`, and narrow
        // in the false branch only if the target is a non-empty object type.
        if self.is_type_any(t)
            && (instance_type == self.global_object_type
                || instance_type == self.global_function_type)
            || !assume_true
                && !(self.ty(instance_type).flags.intersects(TypeFlags::OBJECT)
                    && !self.is_empty_anonymous_object_type(instance_type))
        {
            return t;
        }
        self.get_narrowed_type(t, instance_type, assume_true, true /*checkDerived*/)
    }

    // Go: checker/flow.go:846 getNarrowedType
    pub fn get_narrowed_type(
        &mut self,
        t: TypeId,
        candidate: TypeId,
        assume_true: bool,
        check_derived: bool,
    ) -> TypeId {
        if !self.ty(t).flags.intersects(TypeFlags::UNION) {
            return self.get_narrowed_type_worker(t, candidate, assume_true, check_derived);
        }
        let key = NarrowedTypeKey {
            t,
            candidate,
            assume_true,
            check_derived,
        };
        if let Some(narrowed_type) = self.narrowed_types.get(&key) {
            return *narrowed_type;
        }
        let narrowed_type = self.get_narrowed_type_worker(t, candidate, assume_true, check_derived);
        self.narrowed_types.insert(key, narrowed_type);
        narrowed_type
    }

    // Go: checker/flow.go:859 getNarrowedTypeWorker
    pub fn get_narrowed_type_worker(
        &mut self,
        t: TypeId,
        candidate: TypeId,
        assume_true: bool,
        check_derived: bool,
    ) -> TypeId {
        let mut t = t;
        if !assume_true {
            if t == candidate {
                return self.never_type;
            }
            if check_derived {
                return self.filter_type(t, &mut |c, t| !c.is_type_derived_from(t, candidate));
            }
            if self.ty(t).flags.intersects(TypeFlags::UNKNOWN) {
                t = self.unknown_union_type;
            }
            let true_type = self.get_narrowed_type(
                t, candidate, true,  /*assumeTrue*/
                false, /*checkDerived*/
            );
            let filtered = self.filter_type(t, &mut |c, t| !c.is_type_subset_of(t, true_type));
            return self.recombine_unknown_type(filtered);
        }
        if self.ty(t).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
            return candidate;
        }
        if t == candidate {
            return candidate;
        }
        // We first attempt to filter the current type, narrowing constituents as appropriate and removing
        // constituents that are unrelated to the candidate.
        let mut key_property_name = String::new();
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            key_property_name = self.get_key_property_name(t);
        }
        let outer_t = t;
        let narrowed_type = self.map_type(candidate, &mut |c, n| {
            // If a discriminant property is available, use that to reduce the type.
            let mut matching = outer_t;
            if !key_property_name.is_empty() {
                let discriminant =
                    c.get_type_of_property_of_type(n, &c.ast.names.intern(&key_property_name));
                if discriminant.is_some() {
                    let constituent = c.get_constituent_type_for_key_type(outer_t, discriminant);
                    if constituent.is_some() {
                        matching = constituent;
                    }
                }
            }
            // For each constituent t in the current type, if t and c are directly related, pick the most
            // specific of the two. When t and c are related in both directions, we prefer c for type predicates
            // because that is the asserted type, but t for `instanceof` because generics aren't reflected in
            // prototype object types.
            let directly_related = c.map_type(matching, &mut |c, t| {
                if check_derived {
                    if c.is_type_derived_from(t, n) {
                        return t;
                    } else if c.is_type_derived_from(n, t) {
                        return n;
                    }
                    return c.never_type;
                }
                if c.is_type_strict_subtype_of(t, n) {
                    return t;
                } else if c.is_type_strict_subtype_of(n, t) {
                    return n;
                } else if c.is_type_subtype_of(t, n) {
                    return t;
                } else if c.is_type_subtype_of(n, t) {
                    return n;
                }
                c.never_type
            });
            if !c.ty(directly_related).flags.intersects(TypeFlags::NEVER) {
                // SUBMILLI INTERVENTION (O-437): in `submilli` mode each other
                // member that may be of the guard's type stays too, narrowed
                // to both (`hook_members_of_guard`, D-1331); Go:
                // checker/flow.go:getNarrowedTypeWorker
                if !check_derived {
                    return c.hook_members_of_guard(matching, n, directly_related);
                }
                return directly_related;
            }
            // If no constituents are directly related, create intersections for any generic constituents that
            // are related by constraint.
            // PORT: Go picks `isRelated` as a func value (isTypeDerivedFrom or
            // isTypeSubtypeOf); the choice is made inline on `check_derived`.
            c.map_type(outer_t, &mut |c, t| {
                if c.maybe_type_of_kind(t, TypeFlags::INSTANTIABLE) {
                    let constraint = c.get_base_constraint_of_type(t);
                    if constraint.is_nil()
                        || if check_derived {
                            c.is_type_derived_from(n, constraint)
                        } else {
                            c.is_type_subtype_of(n, constraint)
                        }
                    {
                        return c.get_intersection_type(&[t, n]);
                    }
                }
                c.never_type
            })
        });
        // If filtering produced a non-empty type, return that. Otherwise, pick the most specific of the two
        // based on assignability, or as a last resort produce an intersection.
        if !self.ty(narrowed_type).flags.intersects(TypeFlags::NEVER) {
            return narrowed_type;
        } else if self.is_type_subtype_of(candidate, t) {
            return candidate;
        } else if self.is_type_assignable_to(t, candidate) {
            return t;
        } else if self.is_type_assignable_to(candidate, t) {
            return candidate;
        }
        self.get_intersection_type(&[t, candidate])
    }
    // Go: checker/flow.go:966 getInstanceType
    pub fn get_instance_type(&mut self, constructor_type: TypeId) -> TypeId {
        let prototype_property_type =
            self.get_type_of_property_of_type(constructor_type, &Name::PROTOTYPE);
        if prototype_property_type.is_some() && !self.is_type_any(prototype_property_type) {
            return prototype_property_type;
        }
        let construct_signatures =
            self.get_signatures_of_type(constructor_type, SignatureKind::CONSTRUCT);
        // SUBMILLI INTERVENTION (O-30): in `submilli` mode the value beside a
        // class that the global scope renders as an interface constructs that
        // class, whatever else its interface inherits
        // (`hook_constructed_class`); Go: checker/flow.go:getInstanceType
        if let Some(instance) = self.hook_constructed_class(constructor_type, &construct_signatures)
        {
            return instance;
        }
        if !construct_signatures.is_empty() {
            let mut types = Vec::with_capacity(construct_signatures.len());
            for signature in construct_signatures {
                let erased = self.get_erased_signature(signature);
                types.push(self.get_return_type_of_signature(erased));
            }
            return self.get_union_type(&types);
        }
        // We use the empty object type to indicate we don't know the type of objects created by
        // this constructor function.
        self.empty_object_type
    }

    // Go: checker/flow.go:982 narrowTypeByPrivateIdentifierInInExpression
    // PORT: Go `*ast.BinaryExpression` is the binary expression `Node`.
    pub fn narrow_type_by_private_identifier_in_in_expression(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        expr: Node,
        assume_true: bool,
    ) -> TypeId {
        let target = self.get_reference_candidate(expr.right(self.ast));
        let reference = f.reference;
        if !self.is_matching_flow_reference(f, target) {
            return t;
        }
        let symbol = self.get_symbol_for_private_identifier_expression(expr.left(self.ast));
        if symbol.is_nil() {
            return t;
        }
        let class_symbol = self.sym(symbol).parent;
        let value_declaration = self.sym(symbol).value_declaration;
        let target_type = if has_static_modifier(self.ast, value_declaration) {
            self.get_type_of_symbol(class_symbol)
        } else {
            self.get_declared_type_of_symbol(class_symbol)
        };
        self.get_narrowed_type(t, target_type, assume_true, true /*checkDerived*/)
    }

    // Go: checker/flow.go:1001 narrowTypeByInKeyword
    pub fn narrow_type_by_in_keyword(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        name_type: TypeId,
        assume_true: bool,
    ) -> TypeId {
        // SUBMILLI INTERVENTION (O-43): a test of a member before a write
        // narrows nothing while the layer's rule of a written type predicate
        // asks (`swap_left_out_tests`, row `user-predicates`), none in `pin`
        // mode; Go: checker/flow.go:narrowTypeByInKeyword
        if self.left_out_tests.has_members() {
            return t;
        }
        // SUBMILLI INTERVENTION (O-586): in `submilli` mode `void`, whose
        // value may have any member, stays beside what the test leaves of the
        // others (`hook_beside_void`, row `void-object-test`); Go:
        // checker/flow.go:narrowTypeByInKeyword
        if let Some(rest) = self.hook_beside_void(t) {
            let narrowed = self.narrow_type_by_in_keyword(f, rest, name_type, assume_true);
            return self.get_union_type(&[narrowed, self.void_type]);
        }
        // PERF: namekeys1. The interned name, so the lookup in each
        // constituent (`is_type_presence_possible`) goes by id.
        let name = self.get_property_name_from_type_as_name(name_type);
        let is_known_property = self.some_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.is_type_presence_possible(t, &name, true /*assumeTrue*/)
        });
        if is_known_property {
            // If the check is for a known property (i.e. a property declared in some constituent of
            // the target type), we filter the target type by presence of absence of the property.
            return self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.is_type_presence_possible(t, &name, assume_true)
            });
        }
        if assume_true {
            // If the check is for an unknown property, we intersect the target type with `Record<X, unknown>`,
            // where X is the name of the property.
            let get_global_record_symbol = self.get_global_record_symbol.clone();
            let record_symbol = get_global_record_symbol(self);
            if record_symbol.is_some() {
                let unknown_type = self.unknown_type;
                let record = self.get_type_alias_instantiation(
                    record_symbol,
                    &[name_type, unknown_type],
                    None,
                );
                return self.get_intersection_type(&[t, record]);
            }
        }
        t
    }

    // Go: checker/flow.go:1024 isTypePresencePossible
    pub fn is_type_presence_possible(
        &mut self,
        t: TypeId,
        prop_name: &Name,
        assume_true: bool,
    ) -> bool {
        let prop = self.get_property_of_type(t, prop_name);
        if prop.is_some() {
            return self.sym(prop).flags.intersects(SymbolFlags::OPTIONAL)
                || self.sym(prop).check_flags.intersects(CheckFlags::PARTIAL)
                || assume_true;
        }
        self.get_applicable_index_info_for_name(t, self.ast.names.text(prop_name))
            .is_some()
            || !assume_true
    }

    // Go: checker/flow.go:1032 narrowTypeByOptionalChainContainment
    pub fn narrow_type_by_optional_chain_containment(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        operator: SyntaxKind,
        value: Node,
        assume_true: bool,
    ) -> TypeId {
        // We are in a branch of obj?.foo === value (or any one of the other equality operators). We narrow obj as follows:
        // When operator is === and type of value excludes undefined, null and undefined is removed from type of obj in true branch.
        // When operator is !== and type of value excludes undefined, null and undefined is removed from type of obj in false branch.
        // When operator is == and type of value excludes null and undefined, null and undefined is removed from type of obj in true branch.
        // When operator is != and type of value excludes null and undefined, null and undefined is removed from type of obj in false branch.
        // When operator is === and type of value is undefined, null and undefined is removed from type of obj in false branch.
        // When operator is !== and type of value is undefined, null and undefined is removed from type of obj in true branch.
        // When operator is == and type of value is null or undefined, null and undefined is removed from type of obj in false branch.
        // When operator is != and type of value is null or undefined, null and undefined is removed from type of obj in true branch.
        // (The value's type first: the flags below are of the operator
        // alone, which `submilli` mode reads by the value.)
        let value_type = self.get_type_of_expression(value);
        // SUBMILLI INTERVENTION (O-11): in `submilli` mode `==` and `!=`
        // narrow as `===` and `!==` (`hook_loose_eq_as_strict`, row
        // `loose-eq-as-strict`, D-887), but against a value all `null` and
        // `undefined` (row `eq-null`'s); Go:
        // checker/flow.go:narrowTypeByOptionalChainContainment
        let operator = self.hook_loose_eq_as_strict(operator, value_type);
        let equals_operator = operator == SyntaxKind::EqualsEqualsToken
            || operator == SyntaxKind::EqualsEqualsEqualsToken;
        let nullable_flags = if operator == SyntaxKind::EqualsEqualsToken
            || operator == SyntaxKind::ExclamationEqualsToken
        {
            TypeFlags::NULLABLE
        } else {
            TypeFlags::UNDEFINED
        };
        // Note that we include any and unknown in the exclusion test because their domain includes null and undefined.
        let remove_nullable = equals_operator != assume_true
            && self.every_type(value_type, &mut |c: &mut Checker, t: TypeId| {
                c.ty(t).flags.intersects(nullable_flags)
            })
            || equals_operator == assume_true
                && self.every_type(value_type, &mut |c: &mut Checker, t: TypeId| {
                    !c.ty(t)
                        .flags
                        .intersects(TypeFlags::ANY_OR_UNKNOWN | nullable_flags)
                });
        if remove_nullable {
            return self.get_adjusted_type_with_facts(t, TypeFacts::NE_UNDEFINED_OR_NULL);
        }
        t
    }

    // Go: checker/flow.go:1091 narrowTypeBySwitchOnDiscriminant
    pub fn narrow_type_by_switch_on_discriminant(
        &mut self,
        t: TypeId,
        data: &FlowSwitchClauseData,
    ) -> TypeId {
        // We only narrow if all case expressions specify
        // values with unit types, except for the case where
        // `type` is unknown. In this instance we map object
        // types to the nonPrimitive type and narrow with that.
        let switch_types = self.get_switch_clause_types(data.switch_statement);
        if switch_types.is_empty() {
            return t;
        }
        let clause_types: Vec<TypeId> =
            switch_types[data.clause_start as usize..data.clause_end as usize].to_vec();
        let never_type = self.never_type;
        let has_default_clause =
            data.clause_start == data.clause_end || clause_types.contains(&never_type);
        if self.ty(t).flags.intersects(TypeFlags::UNKNOWN) && !has_default_clause {
            let mut ground_clause_types: Option<Vec<TypeId>> = None;
            for (i, &s) in clause_types.iter().enumerate() {
                let s_flags = self.ty(s).flags;
                if s_flags.intersects(TypeFlags::PRIMITIVE | TypeFlags::NON_PRIMITIVE) {
                    if let Some(ground) = ground_clause_types.as_mut() {
                        ground.push(s);
                    }
                } else if s_flags.intersects(TypeFlags::OBJECT) {
                    if ground_clause_types.is_none() {
                        ground_clause_types = Some(clause_types[..i].to_vec());
                    }
                    let non_primitive_type = self.non_primitive_type;
                    ground_clause_types
                        .as_mut()
                        .unwrap()
                        .push(non_primitive_type);
                } else {
                    return t;
                }
            }
            return match ground_clause_types {
                None => self.get_union_type(&clause_types),
                Some(ground) => self.get_union_type(&ground),
            };
        }
        let discriminant_type = self.get_union_type(&clause_types);
        let mut case_type = TypeId::NIL;
        if self
            .ty(discriminant_type)
            .flags
            .intersects(TypeFlags::NEVER)
        {
            case_type = self.never_type;
        } else {
            if self
                .ty(discriminant_type)
                .flags
                .intersects(TypeFlags::PRIMITIVE)
                && self.is_uniform_union_type(t)
            {
                let regular_type = self.get_regular_type_of_literal_type(discriminant_type);
                if self.union_contains_type(t, regular_type, false /*matchSymbol*/) {
                    case_type = regular_type;
                }
            }
            if case_type.is_nil() {
                let filtered = self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
                    c.are_types_comparable(discriminant_type, t)
                });
                case_type = self.replace_primitives_with_literals(filtered, discriminant_type);
            }
        }
        if !has_default_clause {
            return case_type;
        }
        let default_type = self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
            if !c.is_unit_like_type(t) {
                return true;
            }
            let mut u = c.undefined_type;
            if !c.ty(t).flags.intersects(TypeFlags::UNDEFINED) {
                let unit = c.extract_unit_type(t);
                u = c.get_regular_type_of_literal_type(unit);
            }
            !switch_types
                .iter()
                .any(|&st| c.is_unit_type(st) && c.are_types_comparable(st, u))
        });
        if self.ty(case_type).flags.intersects(TypeFlags::NEVER) {
            return default_type;
        }
        self.get_union_type(&[case_type, default_type])
    }

    // Go: checker/flow.go:1157 narrowTypeBySwitchOnTypeOf
    pub fn narrow_type_by_switch_on_type_of(
        &mut self,
        t: TypeId,
        data: &FlowSwitchClauseData,
    ) -> TypeId {
        let witnesses = self.get_switch_clause_type_of_witnesses(data.switch_statement);
        // PORT: Go distinguishes a nil witness slice (a non-string case exists) from an
        // empty one (no clauses). `SwitchStatementLinks.witnesses` is a `Vec`, so both
        // read as empty. With no clauses Go takes the default-clause path with no
        // facts, which keeps every constituent and so also yields `t`.
        if witnesses.is_empty() {
            return t;
        }
        let clauses = data
            .switch_statement
            .case_block(self.ast)
            .clauses(self.ast)
            .nodes(self.ast)
            .to_vec();
        // Equal start and end denotes implicit fallthrough; undefined marks explicit default clause.
        let default_index = clauses
            .iter()
            .position(|clause| clause.kind(self.ast) == SyntaxKind::DefaultClause)
            .map_or(-1, |i| i as i32);
        let clause_start = data.clause_start;
        let clause_end = data.clause_end;
        let has_default_clause = clause_start == clause_end
            || (default_index >= clause_start && default_index < clause_end);
        if has_default_clause {
            // In the default clause we filter constituents down to those that are not-equal to all handled cases.
            let not_equal_facts =
                self.get_not_equal_facts_from_typeof_switch(clause_start, clause_end, &witnesses);
            return self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.get_type_facts(t, not_equal_facts) == not_equal_facts
            });
        }
        // In the non-default cause we create a union of the type narrowed by each of the listed cases.
        let clause_witnesses: Vec<String> =
            witnesses[clause_start as usize..clause_end as usize].to_vec();
        let mut types = Vec::with_capacity(clause_witnesses.len());
        for text in &clause_witnesses {
            if !text.is_empty() {
                types.push(self.narrow_type_by_type_name(t, text));
            } else {
                types.push(self.never_type);
            }
        }
        self.get_union_type(&types)
    }

    // Go: checker/flow.go:1187 narrowTypeBySwitchOnTrue
    pub fn narrow_type_by_switch_on_true(
        &mut self,
        f: &mut FlowState<'a>,
        mut t: TypeId,
        data: &FlowSwitchClauseData,
    ) -> TypeId {
        let clauses = data
            .switch_statement
            .case_block(self.ast)
            .clauses(self.ast)
            .nodes(self.ast)
            .to_vec();
        let default_index = clauses
            .iter()
            .position(|clause| clause.kind(self.ast) == SyntaxKind::DefaultClause)
            .map_or(-1, |i| i as i32);
        let clause_start = data.clause_start;
        let clause_end = data.clause_end;
        let has_default_clause = clause_start == clause_end
            || (default_index >= clause_start && default_index < clause_end);
        // First, narrow away all of the cases that preceded this set of cases.
        for i in 0..clause_start as usize {
            let clause = clauses[i];
            if clause.kind(self.ast) == SyntaxKind::CaseClause {
                // SUBMILLI INTERVENTION (O-212): a test that did not find
                // `true` tells nothing by a value that may be truthy
                // (`narrow_type_past_case`, row `switch-true-truthy-case`);
                // Go: checker/flow.go:narrowTypeBySwitchOnTrue
                t = self.narrow_type_past_case(f, t, clause.expression(self.ast));
            }
        }
        // If our current set has a default, then none the other cases were hit either.
        // There's no point in narrowing by the other cases in the set, since we can
        // get here through other paths.
        if has_default_clause {
            for i in clause_end as usize..clauses.len() {
                let clause = clauses[i];
                if clause.kind(self.ast) == SyntaxKind::CaseClause {
                    // SUBMILLI INTERVENTION (O-212): as above; Go:
                    // checker/flow.go:narrowTypeBySwitchOnTrue
                    t = self.narrow_type_past_case(f, t, clause.expression(self.ast));
                }
            }
            return t;
        }
        // Now, narrow based on the cases in this set.
        let mut types = Vec::with_capacity((clause_end - clause_start) as usize);
        for &clause in &clauses[clause_start as usize..clause_end as usize] {
            if clause.kind(self.ast) == SyntaxKind::CaseClause {
                types.push(self.narrow_type(
                    f,
                    t,
                    clause.expression(self.ast),
                    true, /*assumeTrue*/
                ));
            } else {
                types.push(self.never_type);
            }
        }
        self.get_union_type(&types)
    }

    // Go: checker/flow.go:1223 narrowTypeBySwitchOptionalChainContainment
    pub fn narrow_type_by_switch_optional_chain_containment(
        &mut self,
        t: TypeId,
        data: &FlowSwitchClauseData,
        clause_check: &mut dyn FnMut(&mut Checker, TypeId) -> bool,
    ) -> TypeId {
        let every_clause_checks = data.clause_start != data.clause_end && {
            let switch_types = self.get_switch_clause_types(data.switch_statement);
            let mut every = true;
            for &s in &switch_types[data.clause_start as usize..data.clause_end as usize] {
                if !clause_check(self, s) {
                    every = false;
                    break;
                }
            }
            every
        };
        if every_clause_checks {
            return self.get_type_with_facts(t, TypeFacts::NE_UNDEFINED_OR_NULL);
        }
        t
    }

    // Go: checker/flow.go:1231 narrowTypeBySwitchOnDiscriminantProperty
    // PORT: takes the walk, none where the lowering asks of a type.
    pub fn narrow_type_by_switch_on_discriminant_property(
        &mut self,
        f: Option<&mut FlowState<'a>>,
        t: TypeId,
        access: Node,
        data: &FlowSwitchClauseData,
    ) -> TypeId {
        if data.clause_start < data.clause_end && self.ty(t).flags.intersects(TypeFlags::UNION) {
            let (accessed_name, _) = self.get_accessed_property_name(access);
            // SUBMILLI INTERVENTION (O-135): as an equality's above
            // (`hook_phantom_key`, row `brand-member`, D-987); Go:
            // checker/flow.go:narrowTypeBySwitchOnDiscriminantProperty
            if !accessed_name.is_empty()
                && self.get_key_property_name(t) == self.ast.names.text(&accessed_name)
                && !self.hook_phantom_key(t, self.ast.names.text(&accessed_name))
            {
                let clause_types: Vec<TypeId> = self.get_switch_clause_types(data.switch_statement)
                    [data.clause_start as usize..data.clause_end as usize]
                    .to_vec();
                let mut types = Vec::with_capacity(clause_types.len());
                for s in clause_types {
                    let result = self.get_constituent_type_for_key_type(t, s);
                    if result.is_some() {
                        types.push(result);
                    } else {
                        types.push(self.unknown_type);
                    }
                }
                let candidate = self.get_union_type(&types);
                if candidate != self.unknown_type {
                    return candidate;
                }
            }
        }
        // SUBMILLI INTERVENTION (O-585): a property's type too keeps, in
        // `submilli` mode, the members that the one object of it and of a
        // `case` may be of (`narrow_type_by_property_switch_in`, row
        // `switch-equality-overlap`); Go:
        // checker/flow.go:narrowTypeBySwitchOnDiscriminantProperty
        self.narrow_type_by_property_switch_in(f, t, access, data)
    }

    // Go: checker/flow.go:1436 getDiscriminantPropertyAccess
    pub fn get_discriminant_property_access(
        &mut self,
        f: &mut FlowState<'a>,
        expr: Node,
        computed_type: TypeId,
    ) -> Node {
        // As long as the computed type is a subset of the declared type, we use the full declared type to detect
        // a discriminant property. In cases where the computed type isn't a subset, e.g because of a preceding type
        // predicate narrowing, we use the actual computed type.
        let declared_type = f.declared_type;
        if self.ty(declared_type).flags.intersects(TypeFlags::UNION)
            || self.ty(computed_type).flags.intersects(TypeFlags::UNION)
        {
            let access = self.get_candidate_discriminant_property_access(f, expr);
            if access.is_some() {
                let (name, ok) = self.get_accessed_property_name(access);
                if ok {
                    let mut t = computed_type;
                    if self.ty(declared_type).flags.intersects(TypeFlags::UNION)
                        && self.is_type_subset_of(computed_type, declared_type)
                    {
                        t = declared_type;
                    }
                    if self.is_discriminant_property(t, &name) {
                        return access;
                    }
                }
            }
        }
        Node::NIL
    }

    // Go: checker/flow.go:1457 getCandidateDiscriminantPropertyAccess
    pub fn get_candidate_discriminant_property_access(
        &mut self,
        f: &mut FlowState<'a>,
        expr: Node,
    ) -> Node {
        // SUBMILLI INTERVENTION (O-43): nor does a discriminant's
        // (`swap_left_out_tests`, row `user-predicates`); Go:
        // checker/flow.go:getCandidateDiscriminantPropertyAccess
        if self.left_out_tests.has_members() {
            return Node::NIL;
        }
        let reference = f.reference;
        // PERF: flowcost1. Go `IsBindingPattern`, `IsFunctionExpressionOrArrowFunction`
        // and `IsObjectLiteralMethod` of the reference on the kind that the
        // walk has read (`FlowState::reference_kind`).
        if matches!(
            f.reference_kind,
            SyntaxKind::ObjectBindingPattern
                | SyntaxKind::ArrayBindingPattern
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
        ) || f.reference_kind == SyntaxKind::MethodDeclaration
            && reference.parent(self.ast).kind(self.ast) == SyntaxKind::ObjectLiteralExpression
        {
            // When the reference is a binding pattern or function or arrow expression, we are narrowing a pseudo-reference in
            // getNarrowedTypeOfSymbol. An identifier for a destructuring variable declared in the same binding pattern or
            // parameter declared in the same parameter list is a candidate.
            if is_identifier(self.ast, expr) {
                let symbol = self.get_resolved_symbol(expr);
                let export_symbol = self.get_export_symbol_of_value_symbol_if_exported(symbol);
                let declaration = self.sym(export_symbol).value_declaration;
                if declaration.is_some()
                    && (is_binding_element(self.ast, declaration)
                        || is_parameter_declaration(self.ast, declaration))
                    && reference == declaration.parent(self.ast)
                    && declaration.initializer(self.ast).is_nil()
                    && !has_dot_dot_dot_token(self.ast, declaration)
                {
                    return declaration;
                }
            }
        } else if is_access_expression(self.ast, expr) {
            // An access expression is a candidate if the reference matches the left hand expression.
            if self.is_matching_flow_reference(f, expr.expression(self.ast)) {
                return expr;
            }
        } else if is_identifier(self.ast, expr) {
            let symbol = self.get_resolved_symbol(expr);
            if self.is_constant_variable(symbol) {
                let declaration = self.sym(symbol).value_declaration;
                // SUBMILLI INTERVENTION (O-43): nor through the name of a
                // member read before a write (`swap_left_out_tests`, row
                // `user-predicates`); Go:
                // checker/flow.go:getCandidateDiscriminantPropertyAccess
                if self.left_out_tests.has_name(declaration) {
                    return Node::NIL;
                }
                let mut initializer =
                    get_candidate_variable_declaration_initializer(self.ast, declaration);
                // Given 'const x = obj.kind', allow 'x' as an alias for 'obj.kind'
                if initializer.is_some()
                    && is_access_expression(self.ast, initializer)
                    && self.is_matching_flow_reference(f, initializer.expression(self.ast))
                {
                    return initializer;
                }
                // Given 'const { kind: x } = obj', allow 'x' as an alias for 'obj.kind'
                if is_binding_element(self.ast, declaration)
                    && declaration.initializer(self.ast).is_nil()
                {
                    initializer = get_candidate_variable_declaration_initializer(
                        self.ast,
                        declaration.parent(self.ast).parent(self.ast),
                    );
                    if initializer.is_some()
                        && (is_identifier(self.ast, initializer)
                            || is_access_expression(self.ast, initializer))
                        && self.is_matching_flow_reference(f, initializer)
                    {
                        return declaration;
                    }
                }
            }
        }
        Node::NIL
    }
}

// Go: checker/flow.go:1496 getCandidateVariableDeclarationInitializer
pub fn get_candidate_variable_declaration_initializer(ast: &Ast, node: Node) -> Node {
    if is_variable_declaration(ast, node) && node.type_(ast).is_nil() {
        let initializer = node.initializer(ast);
        if initializer.is_some() {
            return skip_parentheses(ast, initializer);
        }
    }
    Node::NIL
}

impl<'a> Checker<'a> {
    // Return a new type in which occurrences of the string, number and bigint primitives and placeholder template
    // literal types in typeWithPrimitives have been replaced with occurrences of compatible and more specific types
    // from typeWithLiterals. This is essentially a limited form of intersection between the two types. We avoid a
    // true intersection because it is more costly and, when applied to union types, generates a large number of
    // types we don't actually care about.
    // Go: checker/flow.go:1907 replacePrimitivesWithLiterals
    pub fn replace_primitives_with_literals(
        &mut self,
        type_with_primitives: TypeId,
        type_with_literals: TypeId,
    ) -> TypeId {
        if self.maybe_type_of_kind(
            type_with_primitives,
            TypeFlags::STRING
                | TypeFlags::TEMPLATE_LITERAL
                | TypeFlags::NUMBER
                | TypeFlags::BIG_INT,
        ) && self.maybe_type_of_kind(
            type_with_literals,
            TypeFlags::STRING_LITERAL
                | TypeFlags::TEMPLATE_LITERAL
                | TypeFlags::STRING_MAPPING
                | TypeFlags::NUMBER_LITERAL
                | TypeFlags::BIG_INT_LITERAL,
        ) {
            return self.map_type(type_with_primitives, &mut |c: &mut Checker,
                                                             t: TypeId|
             -> TypeId {
                let flags = c.ty(t).flags;
                if flags.intersects(TypeFlags::STRING) {
                    return c.extract_types_of_kind(
                        type_with_literals,
                        TypeFlags::STRING
                            | TypeFlags::STRING_LITERAL
                            | TypeFlags::TEMPLATE_LITERAL
                            | TypeFlags::STRING_MAPPING,
                    );
                }
                if c.is_pattern_literal_type(t)
                    && !c.maybe_type_of_kind(
                        type_with_literals,
                        TypeFlags::STRING | TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING,
                    )
                {
                    return c.extract_types_of_kind(type_with_literals, TypeFlags::STRING_LITERAL);
                }
                if flags.intersects(TypeFlags::NUMBER) {
                    return c.extract_types_of_kind(
                        type_with_literals,
                        TypeFlags::NUMBER | TypeFlags::NUMBER_LITERAL,
                    );
                }
                if flags.intersects(TypeFlags::BIG_INT) {
                    return c.extract_types_of_kind(
                        type_with_literals,
                        TypeFlags::BIG_INT | TypeFlags::BIG_INT_LITERAL,
                    );
                }
                t
            });
        }
        type_with_primitives
    }

    // Go: checker/flow.go:1928 isCoercibleUnderDoubleEquals
    // PORT: Go package function on `*Type`; a `Checker` method here so it can
    // read the type arena.
    pub fn is_coercible_under_double_equals(&self, source: TypeId, target: TypeId) -> bool {
        self.ty(source)
            .flags
            .intersects(TypeFlags::NUMBER | TypeFlags::STRING | TypeFlags::BOOLEAN_LITERAL)
            && self
                .ty(target)
                .flags
                .intersects(TypeFlags::NUMBER | TypeFlags::STRING | TypeFlags::BOOLEAN)
    }
}
