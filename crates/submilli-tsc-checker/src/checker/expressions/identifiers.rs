//! Identifiers: the declared, narrowed and assigned type of a name, and readonly
//! symbols.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:11267 checkSyntheticExpression
    pub fn check_synthetic_expression(&mut self, node: Node) -> TypeId {
        // PORT: Go `node.AsSyntheticExpression().Type.(*Type)` is kept in the
        // synthetic node slot and read with `synthetic_expression_type`.
        let t: TypeId = synthetic_expression_type(self.ast, node);
        if node.is_spread(self.ast) {
            let number_type = self.number_type;
            return self.get_indexed_access_type(t, number_type);
        }
        t
    }

    // Go: checker/checker.go:11275 checkIdentifier
    pub fn check_identifier(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        if is_this_in_type_query(self.ast, node) {
            return self.check_this_expression(node);
        }
        let symbol = self.get_resolved_symbol(node);
        if symbol == self.unknown_symbol {
            return self.error_type;
        }
        if symbol == self.arguments_symbol {
            if self.is_in_property_initializer_or_class_static_block(
                node, true, /*ignoreArrowFunctions*/
            ) {
                self.error(
                    node,
                    diag::X_arguments_cannot_be_referenced_in_property_initializers_or_class_static_initialization_blocks,
                    args![],
                );
                return self.error_type;
            }
            return self.get_type_of_symbol(symbol);
        }
        if should_mark_identifier_alias_referenced(self.ast, node) {
            self.mark_linked_references(
                node,
                ReferenceHint::IDENTIFIER,
                SymbolId::NIL, /*propSymbol*/
                TypeId::NIL,   /*parentType*/
            );
        }
        let local_or_export_symbol = self.get_export_symbol_of_value_symbol_if_exported(symbol);
        let target_symbol = self.resolve_alias_with_deprecation_check(local_or_export_symbol, node);
        if !self.sym(target_symbol).declarations.is_empty()
            && self.is_deprecated_symbol(target_symbol)
            && self.is_uncalled_function_reference(node, target_symbol)
        {
            let declarations = self.sym(target_symbol).declarations.clone();
            self.add_deprecated_suggestion(node, &declarations, node.text(self.ast));
        }
        let mut declaration = self.sym(local_or_export_symbol).value_declaration;
        let immediate_declaration = declaration;
        // If the identifier is declared in a binding pattern for which we're currently computing the implied type and the
        // reference occurs with the same binding pattern, return the non-inferrable any type. This for example occurs in
        // 'const [a, b = a + 1] = [2]' when we're computing the contextual type for the array literal '[2]'.
        if declaration.is_some()
            && declaration.kind(self.ast) == SyntaxKind::BindingElement
            && self
                .contextual_binding_patterns
                .contains(&declaration.parent(self.ast))
            && find_ancestor(self.ast, node, |parent| {
                parent == declaration.parent(self.ast)
            })
            .is_some()
        {
            return self.non_inferrable_any_type;
        }
        let mut t = self.get_narrowed_type_of_symbol(local_or_export_symbol, node);
        let assignment_kind = get_assignment_target_kind(self.ast, node);
        let local_flags = self.sym(local_or_export_symbol).flags;
        if assignment_kind != AssignmentKind::NONE {
            if !local_flags.intersects(SymbolFlags::VARIABLE) {
                let assignment_error: &'static Message;
                if local_flags.intersects(SymbolFlags::ENUM) {
                    assignment_error = diag::Cannot_assign_to_0_because_it_is_an_enum;
                } else if local_flags.intersects(SymbolFlags::CLASS) {
                    assignment_error = diag::Cannot_assign_to_0_because_it_is_a_class;
                } else if local_flags.intersects(SymbolFlags::MODULE) {
                    assignment_error = diag::Cannot_assign_to_0_because_it_is_a_namespace;
                } else if local_flags.intersects(SymbolFlags::FUNCTION) {
                    assignment_error = diag::Cannot_assign_to_0_because_it_is_a_function;
                } else if local_flags.intersects(SymbolFlags::ALIAS) {
                    assignment_error = diag::Cannot_assign_to_0_because_it_is_an_import;
                } else {
                    assignment_error = diag::Cannot_assign_to_0_because_it_is_not_a_variable;
                }
                let symbol_string = self.symbol_to_string(symbol);
                self.error(node, assignment_error, args![symbol_string]);
                return self.error_type;
            }
            if self.is_readonly_symbol(local_or_export_symbol) {
                let symbol_string = self.symbol_to_string(symbol);
                if local_flags.intersects(SymbolFlags::VARIABLE) {
                    self.error(
                        node,
                        diag::Cannot_assign_to_0_because_it_is_a_constant,
                        args![symbol_string],
                    );
                } else {
                    self.error(
                        node,
                        diag::Cannot_assign_to_0_because_it_is_a_read_only_property,
                        args![symbol_string],
                    );
                }
                return self.error_type;
            }
        }
        let is_alias = local_flags.intersects(SymbolFlags::ALIAS);
        // We only narrow variables and parameters occurring in a non-assignment position. For all other
        // entities we simply return the declared type.
        if local_flags.intersects(SymbolFlags::VARIABLE) {
            if assignment_kind == AssignmentKind::DEFINITE {
                if is_in_compound_like_assignment(self.ast, node) {
                    return self.get_base_type_of_literal_type(t);
                }
                return t;
            }
        } else if is_alias {
            declaration = self.get_declaration_of_alias_symbol(symbol);
        } else {
            return t;
        }
        if declaration.is_nil() {
            return t;
        }
        t = self.get_narrowable_type_for_reference(t, node, check_mode);
        // The declaration container is the innermost function that encloses the declaration of the variable
        // or parameter. The flow container is the innermost function starting with which we analyze the control
        // flow graph to determine the control flow based type.
        let is_parameter =
            get_root_declaration(self.ast, declaration).kind(self.ast) == SyntaxKind::Parameter;
        let declaration_container = self.get_control_flow_container(declaration);
        let mut flow_container = self.get_control_flow_container(node);
        let is_outer_variable = flow_container != declaration_container;
        // PERF: chkA. The parent and its kind are read once, for the tests
        // below that read `node.Parent` in Go.
        let (parent, parent_kind) = node_parent_and_kind(self.ast, node);
        let is_spread_destructuring_assignment_target = parent_kind == SyntaxKind::SpreadAssignment
            && {
                let grandparent = parent.parent(self.ast);
                grandparent.is_some() && self.is_destructuring_assignment_target(grandparent)
            };
        let type_is_automatic = t == self.auto_type || t == self.auto_array_type;
        let is_automatic_type_in_non_null =
            type_is_automatic && parent_kind == SyntaxKind::NonNullExpression;
        // When the control flow originates in a function expression, arrow function, method, or accessor, and
        // we are referencing a closed-over const variable or parameter or mutable local variable past its last
        // assignment, we extend the origin of the control flow analysis to include the immediately enclosing
        // control flow container.
        while flow_container != declaration_container
            && (is_function_expression_or_arrow_function(self.ast, flow_container)
                || is_object_literal_or_class_expression_method_or_accessor(
                    self.ast,
                    flow_container,
                ))
            && (self.is_constant_variable(local_or_export_symbol) && t != self.auto_array_type
                || self.is_parameter_or_mutable_local_variable(local_or_export_symbol)
                    && self.is_past_last_assignment(local_or_export_symbol, node))
        {
            flow_container = self.get_control_flow_container(flow_container);
        }
        // We only look for uninitialized variables in strict null checking mode, and only when we can analyze
        // the entire control flow graph from the variable's declaration (i.e. when the flow container and
        // declaration container are the same).
        let is_never_initialized = immediate_declaration.is_some()
            && is_variable_declaration(self.ast, immediate_declaration)
            && !is_for_in_or_of_statement(
                self.ast,
                immediate_declaration.parent(self.ast).parent(self.ast),
            )
            && immediate_declaration.initializer(self.ast).is_nil()
            && immediate_declaration.exclamation_token(self.ast).is_nil()
            && self.is_mutable_local_variable_declaration(immediate_declaration)
            && !self.is_symbol_assigned_definitely(symbol);
        let assume_initialized = is_parameter
            || is_alias
            || (is_outer_variable && !is_never_initialized)
            || is_spread_destructuring_assignment_target
            || self.is_same_scoped_binding_element(node, declaration)
            || t != self.auto_type
                && t != self.auto_array_type
                && (!self.strict_null_checks
                    || self
                        .ty(t)
                        .flags
                        .intersects(TypeFlags::ANY_OR_UNKNOWN | TypeFlags::VOID)
                    || is_in_type_query(self.ast, node)
                    || self.is_in_ambient_or_type_node(node)
                    || parent_kind == SyntaxKind::ExportSpecifier)
            || parent_kind == SyntaxKind::NonNullExpression
            || is_variable_declaration(self.ast, declaration)
                && declaration.exclamation_token(self.ast).is_some()
            || declaration.flags(self.ast).intersects(NodeFlags::AMBIENT)
            // SUBMILLI INTERVENTION (O-19): a catch clause's variable,
            // which `submilli` mode types by a class, holds the caught
            // error from the clause's start, as the pin assumes of the
            // `any` or `unknown` it gives it (`hook_catch_variable_initialized`,
            // rows `catch-binding-error`, `typed-multi-catch`); Go:
            // checker/checker.go:checkIdentifier
            || self.hook_catch_variable_initialized(declaration);
        let initial_type;
        if is_automatic_type_in_non_null {
            // SUBMILLI INTERVENTION (O-186): in `submilli` mode the walk of
            // `x!` that starts at another function's start finds no value of
            // `x`, where the pin's finds `undefined`, which `!` takes away
            // (`hook_automatic_non_null_start`, row
            // `evolving-variable-fallback`); Go: checker.go:checkIdentifier
            initial_type =
                self.hook_automatic_non_null_start(t, flow_container != declaration_container);
        } else if assume_initialized && is_parameter {
            let defaulted = self.remove_optionality_from_declared_type(t, declaration);
            // SUBMILLI INTERVENTION (O-194): in `submilli` mode a closure's
            // read of a parameter with a default that an assignment may set
            // to `undefined` starts at the declared type
            // (`hook_parameter_default_undone`, row
            // `closure-parameter-default`); Go: checker.go:checkIdentifier
            initial_type = if defaulted != t
                && flow_container != declaration_container
                && self.hook_parameter_default_undone(node, local_or_export_symbol)
            {
                t
            } else {
                defaulted
            };
        } else if assume_initialized {
            initial_type = t;
        } else if type_is_automatic {
            initial_type = self.undefined_type;
        } else {
            initial_type = self.get_optional_type(t, false /*isProperty*/);
        }
        let flow_type;
        if is_automatic_type_in_non_null {
            let flow = self.get_flow_type_of_reference_ex(
                node,
                t,
                initial_type,
                flow_container,
                FlowNodeId::NIL,
            );
            flow_type = self.get_non_nullable_type(flow);
        } else {
            flow_type = self.get_flow_type_of_reference_ex(
                node,
                t,
                initial_type,
                flow_container,
                FlowNodeId::NIL,
            );
        }
        // A variable is considered uninitialized when it is possible to analyze the entire control flow graph
        // from declaration to use, and when the variable's declared type doesn't include undefined but the
        // control flow based type does include undefined.
        // PERF: chkA. Go calls `isEvolvingArrayOperationTarget(node)` first,
        // but its answer matters only for an automatic type. For any other
        // type only its element assignment part runs, at the same point,
        // because that part can make types. The length, push and unshift part
        // only reads the tree.
        let is_evolving_array_operation_target = if t == self.auto_type || t == self.auto_array_type
        {
            self.is_evolving_array_operation_target(node)
        } else {
            let root = self.get_reference_root(node);
            self.is_evolving_array_element_assignment(root, root.parent(self.ast));
            false
        };
        // SUBMILLI INTERVENTION (O-127): in `submilli` mode a read of a
        // variable that a container other than the reading one assigns
        // holds no narrowing (rows `narrowing-across-calls`,
        // `captured-reassignment`, `hook_assigned_elsewhere`): a variable
        // TypeScript types by its assignments is then one the walk cannot
        // type here (its evolving marker), as a read the walk leaves
        // undetermined; Go: checker.go:checkIdentifier
        let refused = self.hook_assigned_elsewhere(node, local_or_export_symbol);
        let walked_type = flow_type;
        let flow_type = match refused {
            Some(cause) if type_is_automatic && !is_evolving_array_operation_target => {
                if walked_type != t {
                    self.refused_narrowings.insert(node, cause);
                }
                t
            }
            _ => flow_type,
        };
        // SUBMILLI INTERVENTION (O-186): in `submilli` mode a read of a `let`
        // TypeScript types by its assignments, one of which is after its
        // declaration, that the walk cannot type (or whose type another
        // function may change, `refused`) is `unknown`, with no TS7034 or
        // TS7005, narrowed by the tests of its own function; at the receiver
        // of `x.length`, `x.push(…)` and `x[k] = …` too, where the pin gives
        // an `any` with no error (`hook_undetermined_variable`, row
        // `evolving-variable-fallback`, D-986); Go: checker.go:checkIdentifier
        if let Some(read) =
            self.hook_undetermined_variable(node, symbol, (t, walked_type), refused, flow_container)
        {
            return read;
        }
        if !is_evolving_array_operation_target && (t == self.auto_type || t == self.auto_array_type)
        {
            if flow_type == self.auto_type || flow_type == self.auto_array_type {
                // SUBMILLI INTERVENTION (O-05): in `submilli` mode a read the
                // flow walk cannot type is of the operator's fallback, with
                // no TS7034 or TS7005: `unknown[]` for an array, the one
                // value of a variable nothing assigns (`hook_undetermined_evolving`,
                // row `no-evolving-any`); Go: checker.go:checkIdentifier
                if let Some(fallback) =
                    self.hook_undetermined_evolving(node, symbol, declaration, flow_type)
                {
                    return fallback;
                }
                if self.no_implicit_any {
                    let symbol_string = self.symbol_to_string(symbol);
                    let flow_type_string = self.type_to_string_exported(flow_type);
                    self.error(
                        get_name_of_declaration(self.ast, declaration),
                        diag::Variable_0_implicitly_has_type_1_in_some_locations_where_its_type_cannot_be_determined,
                        args![symbol_string, flow_type_string],
                    );
                    let symbol_string = self.symbol_to_string(symbol);
                    let flow_type_string = self.type_to_string_exported(flow_type);
                    self.error(
                        node,
                        diag::Variable_0_implicitly_has_an_1_type,
                        args![symbol_string, flow_type_string],
                    );
                }
                return self.convert_auto_to_any(flow_type);
            }
        } else if !assume_initialized
            && !self.contains_undefined_type(t)
            && self.contains_undefined_type(flow_type)
        {
            let symbol_string = self.symbol_to_string(symbol);
            self.error(
                node,
                diag::Variable_0_is_used_before_being_assigned,
                args![symbol_string],
            );
            // Return the declared type to reduce follow-on errors
            return t;
        }
        // SUBMILLI INTERVENTION (O-127): such a read (above) of any other
        // variable has the declared type (of a parameter, with the
        // `undefined` its default removes at the walk's start where another
        // container may assign it, `hook_declared_read`), after the pin's
        // test of its definite assignment by the walk; Go:
        // checker.go:checkIdentifier
        let flow_type = match refused {
            Some(cause) if !type_is_automatic => {
                let held = self.hook_declared_read(t, declaration, local_or_export_symbol);
                if held != walked_type {
                    self.refused_narrowings.insert(node, cause);
                }
                held
            }
            _ => flow_type,
        };
        if assignment_kind != AssignmentKind::NONE {
            // Identifier is target of a compound assignment
            return self.get_base_type_of_literal_type(flow_type);
        }
        flow_type
    }
}

/// The parent of `node` and the parent's kind: one store lookup for a node of
/// a published store whose parent is in the same store (`NodeRef`). The
/// kind of a nil parent is `SyntaxKind::Unknown`.
// PERF: noderef1 G1. Through the view, so it is the same inline code as a
// parent step of a `NodeRef` walk.
#[inline]
pub fn node_parent_and_kind(ast: &Ast, node: Node) -> (Node, SyntaxKind) {
    let parent = NodeRef::new(ast, node).parent(ast);
    (parent.node(), parent.kind_or_unknown(ast))
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:11435 isSameScopedBindingElement
    pub fn is_same_scoped_binding_element(&mut self, node: Node, declaration: Node) -> bool {
        if is_binding_element(self.ast, declaration) {
            let binding_element =
                find_ancestor(self.ast, node, |n| is_binding_element(self.ast, n));
            return binding_element.is_some()
                && get_root_declaration(self.ast, binding_element)
                    == get_root_declaration(self.ast, declaration);
        }
        false
    }

    // Go: checker/checker.go:11444 removeOptionalityFromDeclaredType
    // Remove undefined from the annotated type of a parameter when there is an initializer (that doesn't include undefined)
    pub fn remove_optionality_from_declared_type(
        &mut self,
        declared_type: TypeId,
        declaration: Node,
    ) -> TypeId {
        let remove_undefined = self.strict_null_checks
            && is_parameter_declaration(self.ast, declaration)
            && declaration.initializer(self.ast).is_some()
            && self.has_type_facts(declared_type, TypeFacts::IS_UNDEFINED)
            && !self.parameter_initializer_contains_undefined(declaration);
        if remove_undefined {
            return self.get_type_with_facts(declared_type, TypeFacts::NE_UNDEFINED);
        }
        declared_type
    }

    // Go: checker/checker.go:11452 parameterInitializerContainsUndefined
    pub fn parameter_initializer_contains_undefined(&mut self, declaration: Node) -> bool {
        if !self
            .node_links
            .get(declaration)
            .flags
            .intersects(NodeCheckFlags::INITIALIZER_IS_UNDEFINED_COMPUTED)
        {
            if !self.push_type_resolution(
                TypeSystemEntity::Node(declaration),
                TypeSystemPropertyName::INITIALIZER_IS_UNDEFINED,
            ) {
                self.report_circularity_error(declaration.symbol(self.ast));
                return true;
            }
            let initializer_type =
                self.check_declaration_initializer(declaration, CheckMode::NORMAL, TypeId::NIL);
            let contains_undefined = self.has_type_facts(initializer_type, TypeFacts::IS_UNDEFINED);
            if !self.pop_type_resolution() {
                self.report_circularity_error(declaration.symbol(self.ast));
                return true;
            }
            let links = self.node_links.get(declaration);
            if !links
                .flags
                .intersects(NodeCheckFlags::INITIALIZER_IS_UNDEFINED_COMPUTED)
            {
                links.flags |= NodeCheckFlags::INITIALIZER_IS_UNDEFINED_COMPUTED
                    | if contains_undefined {
                        NodeCheckFlags::INITIALIZER_IS_UNDEFINED
                    } else {
                        NodeCheckFlags::NONE
                    };
            }
        }
        self.node_links
            .get(declaration)
            .flags
            .intersects(NodeCheckFlags::INITIALIZER_IS_UNDEFINED)
    }

    // Go: checker/checker.go:11471 isInAmbientOrTypeNode
    // PERF: U4 (CH7). `AMBIENT` is a parser bit (`Node::parser_flags`), and
    // the walk tests kinds from the store tables (`find_ancestor_with_kind`).
    pub fn is_in_ambient_or_type_node(&mut self, node: Node) -> bool {
        !node.parser_flags(self.ast, NodeFlags::AMBIENT).is_empty()
            || find_ancestor_with_kind(self.ast, node, |_, kind| {
                matches!(
                    kind,
                    SyntaxKind::InterfaceDeclaration
                        | SyntaxKind::TypeAliasDeclaration
                        | SyntaxKind::TypeLiteral
                )
            })
            .is_some()
    }

    // Go: checker/checker.go:13991 getNarrowedTypeOfSymbol
    pub fn get_narrowed_type_of_symbol(&mut self, symbol: SymbolId, location: Node) -> TypeId {
        let mut t = self.get_type_of_symbol(symbol);
        // SUBMILLI INTERVENTION (D-313): the check of the read `location`
        // keeps the symbol's type as its declared type, which the links of
        // a parameter of a context-sensitive function do not hold (INT-046);
        // nothing in `pin` mode, and the type is unchanged; Go:
        // checker/checker.go:getNarrowedTypeOfSymbol
        self.note_reference_declared(location, t);
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_some() {
            // If we have a non-rest binding element with no initializer declared as a const variable or a const-like
            // parameter (a parameter for which there are no assignments in the function body), and if the parent type
            // for the destructuring is a union type, one or more of the binding elements may represent discriminant
            // properties, and we want the effects of conditional checks on such discriminants to affect the types of
            // other binding elements from the same destructuring. Consider:
            //
            //   type Action =
            //       | { kind: 'A', payload: number }
            //       | { kind: 'B', payload: string };
            //
            //   function f({ kind, payload }: Action) {
            //       if (kind === 'A') {
            //           payload.toFixed();
            //       }
            //       if (kind === 'B') {
            //           payload.toUpperCase();
            //       }
            //   }
            //
            // Above, we want the conditional checks on 'kind' to affect the type of 'payload'. To facilitate this, we use
            // the binding pattern AST instance for '{ kind, payload }' as a pseudo-reference and narrow this reference
            // as if it occurred in the specified location. We then recompute the narrowed binding element type by
            // destructuring from the narrowed parent type.
            if is_binding_element(self.ast, declaration)
                && declaration.initializer(self.ast).is_nil()
                && !has_dot_dot_dot_token(self.ast, declaration)
                && declaration.parent(self.ast).elements(self.ast).len() >= 2
            {
                let root_declaration = get_root_declaration(self.ast, declaration);
                let root_initializer = root_declaration.initializer(self.ast);
                // Avoid declaration circularity without blocking binding defaults or nested callbacks.
                // PORT: Go `break` leaves the switch case; here the rest of the case is in the `if`.
                if !(root_initializer.is_some()
                    && is_node_descendant_of(self.ast, location, root_initializer)
                    && self.get_control_flow_container(declaration)
                        == self.get_control_flow_container(location))
                {
                    let parent = declaration.parent(self.ast).parent(self.ast);
                    if is_variable_declaration(self.ast, root_declaration)
                        && self
                            .get_combined_node_flags_cached(root_declaration)
                            .intersects(NodeFlags::CONSTANT)
                        || is_parameter_declaration(self.ast, root_declaration)
                    {
                        if !self
                            .node_links
                            .get(parent)
                            .flags
                            .intersects(NodeCheckFlags::IN_CHECK_IDENTIFIER)
                        {
                            self.node_links.get(parent).flags |=
                                NodeCheckFlags::IN_CHECK_IDENTIFIER;
                            let parent_type =
                                self.get_type_for_binding_element_parent(parent, CheckMode::NORMAL);
                            let mut parent_type_constraint = TypeId::NIL;
                            if parent_type.is_some() {
                                parent_type_constraint = self.map_type(
                                    parent_type,
                                    &mut |c: &mut Checker, t: TypeId| {
                                        c.get_base_constraint_or_type(t)
                                    },
                                );
                            }
                            // Guard parent-type resolution only; flow analysis should allow re-entrant narrowing
                            let links = self.node_links.get(parent);
                            links.flags = links.flags.without(NodeCheckFlags::IN_CHECK_IDENTIFIER);
                            if parent_type_constraint.is_some()
                                && self
                                    .ty(parent_type_constraint)
                                    .flags
                                    .intersects(TypeFlags::UNION)
                                && !(is_parameter_declaration(self.ast, root_declaration)
                                    && self.is_some_symbol_assigned(root_declaration))
                            {
                                let pattern = declaration.parent(self.ast);
                                let narrowed_type = self.get_flow_type_of_reference_ex(
                                    pattern,
                                    parent_type_constraint,
                                    parent_type_constraint,
                                    Node::NIL, /*flowContainer*/
                                    get_flow_node_of_node(self.ast, location),
                                );
                                if self.ty(narrowed_type).flags.intersects(TypeFlags::NEVER) {
                                    t = self.never_type;
                                } else {
                                    // Destructurings are validated against the parent type elsewhere. Here we disable tuple bounds
                                    // checks because the narrowed type may have lower arity than the full parent type. For example,
                                    // for the declaration [x, y]: [1, 2] | [3], we may have narrowed the parent type to just [3].
                                    t = self.get_binding_element_type_from_parent_type(
                                        declaration,
                                        narrowed_type,
                                        true, /*noTupleBoundsCheck*/
                                    );
                                }
                            }
                        }
                    }
                }
            // If we have a const-like parameter with no type annotation or initializer, and if the parameter is contextually
            // typed by a signature with a single rest parameter of a union of tuple types, one or more of the parameters may
            // represent discriminant tuple elements, and we want the effects of conditional checks on such discriminants to
            // affect the types of other parameters in the same parameter list. Consider:
            //
            //   type Action = [kind: 'A', payload: number] | [kind: 'B', payload: string];
            //
            //   const f: (...args: Action) => void = (kind, payload) => {
            //       if (kind === 'A') {
            //           payload.toFixed();
            //       }
            //       if (kind === 'B') {
            //           payload.toUpperCase();
            //       }
            //   }
            //
            // Above, we want the conditional checks on 'kind' to affect the type of 'payload'. To facilitate this, we use
            // the arrow function AST node for '(kind, payload) => ...' as a pseudo-reference and narrow this reference as
            // if it occurred in the specified location. We then recompute the narrowed parameter type by indexing into the
            // narrowed tuple type.
            } else if is_parameter_declaration(self.ast, declaration)
                && declaration.type_(self.ast).is_nil()
                && declaration.initializer(self.ast).is_nil()
                && !has_dot_dot_dot_token(self.ast, declaration)
            {
                let func = declaration.parent(self.ast);
                if func.parameters(self.ast).len() >= 2
                    && self.is_context_sensitive_function_or_object_literal_method(func)
                {
                    let contextual_signature = self.get_contextual_signature(func);
                    if contextual_signature.is_some()
                        && self.sig(contextual_signature).parameters.len() == 1
                        && self.signature_has_rest_parameter(contextual_signature)
                    {
                        let mut mapper = MapperId::NIL;
                        let context = self.get_inference_context(func);
                        if context.is_some() {
                            mapper = self.inference_context(context).non_fixing_mapper;
                        }
                        let rest_param = self.sig(contextual_signature).parameters[0];
                        let rest_param_type = self.get_type_of_symbol(rest_param);
                        let instantiated = self.instantiate_type(rest_param_type, mapper);
                        let rest_type = self.get_reduced_apparent_type(instantiated);
                        if self.ty(rest_type).flags.intersects(TypeFlags::UNION)
                            && self.every_type(rest_type, &mut |c: &mut Checker, t: TypeId| {
                                c.is_tuple_type(t)
                            })
                            && !func
                                .parameters(self.ast)
                                .iter()
                                .any(|p| self.is_some_symbol_assigned(p))
                        {
                            let narrowed_type = self.get_flow_type_of_reference_ex(
                                func,
                                rest_type,
                                rest_type,
                                Node::NIL, /*flowContainer*/
                                get_flow_node_of_node(self.ast, location),
                            );
                            let position = match func
                                .parameters(self.ast)
                                .to_vec()
                                .iter()
                                .position(|&p| p == declaration)
                            {
                                Some(i) => i as i64,
                                None => -1,
                            };
                            let index = position
                                - if get_this_parameter(self.ast, func).is_some() {
                                    1
                                } else {
                                    0
                                };
                            let index_type = self
                                .get_number_literal_type(crate::jsnum::Number::from(index as f64));
                            t = self.get_indexed_access_type(narrowed_type, index_type);
                        }
                    }
                }
            }
        }
        t
    }

    // Go: checker/checker.go:14097 isReadonlyAssignmentDeclaration
    pub fn is_readonly_assignment_declaration(&mut self, node: Node) -> bool {
        if !is_call_expression(self.ast, node) {
            return false;
        }
        let property_descriptor_type =
            self.check_expression_cached(node.arguments(self.ast).get(2));
        let value_type = self.get_type_of_property_of_type(property_descriptor_type, &Name::VALUE);
        if value_type.is_some() {
            let writable_prop =
                self.get_property_of_type(property_descriptor_type, &Name::WRITABLE);
            if writable_prop.is_some() {
                let value_declaration = self.sym(writable_prop).value_declaration;
                let writable_type = if value_declaration.is_some()
                    && is_property_assignment(self.ast, value_declaration)
                {
                    self.check_expression(value_declaration.initializer(self.ast))
                } else {
                    self.get_type_of_symbol(writable_prop)
                };
                return self
                    .ty(writable_type)
                    .flags
                    .intersects(TypeFlags::BOOLEAN_LITERAL)
                    && !self.get_boolean_literal_value(writable_type);
            }
            return true;
        }
        self.get_type_of_property_of_type(property_descriptor_type, &Name::SET)
            .is_nil()
    }

    // Go: checker/checker.go:14117 isReadonlySymbol
    pub fn is_readonly_symbol(&mut self, symbol: SymbolId) -> bool {
        // The following symbols are considered read-only:
        // Properties with a 'readonly' modifier
        // Variables declared with 'const'
        // Get accessors without matching set accessors
        // Enum members
        // Object.defineProperty assignments with writable false or no setter
        // Unions and intersections of the above (unions and intersections eagerly set isReadonly on creation)
        let (flags, check_flags) = {
            let s = self.sym(symbol);
            (s.flags, s.check_flags)
        };
        if check_flags.intersects(CheckFlags::READONLY) {
            return true;
        }
        if flags.intersects(SymbolFlags::PROPERTY)
            && self
                .get_declaration_modifier_flags_from_symbol(symbol)
                .intersects(ModifierFlags::READONLY)
        {
            return true;
        }
        if flags.intersects(SymbolFlags::VARIABLE)
            && self
                .get_declaration_node_flags_from_symbol(symbol)
                .intersects(NodeFlags::CONSTANT)
        {
            return true;
        }
        if flags.intersects(SymbolFlags::ACCESSOR) && !flags.intersects(SymbolFlags::SET_ACCESSOR) {
            return true;
        }
        if flags.intersects(SymbolFlags::ENUM_MEMBER) {
            return true;
        }
        // PORT: isReadonlyAssignmentDeclaration is false for anything but a
        // call expression, so the list is only copied when it has one.
        if !self
            .sym(symbol)
            .declarations
            .iter()
            .any(|&d| is_call_expression(self.ast, d))
        {
            return false;
        }
        let declarations = self.sym(symbol).declarations.clone();
        declarations
            .iter()
            .any(|&d| self.is_readonly_assignment_declaration(d))
    }
}
