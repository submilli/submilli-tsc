//! Grammar of declarations, signatures, parameters, accessors, heritage clauses
//! and class members.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:120 checkGrammarMappedType
    pub fn check_grammar_mapped_type(&mut self, node: Node) -> bool {
        // PORT: Go reads the `Members` field (a `*NodeList`); the Go
        // `Members()` method returns the same nodes for a mapped type.
        let members = node.members(self.ast);
        if members.len() > 0 {
            return self.grammar_error_on_node(
                members.get(0),
                diag::A_mapped_type_may_not_declare_properties_or_methods,
                args![],
            );
        }
        false
    }

    // Go: checker/grammarchecks.go:671 checkGrammarForDisallowedTrailingComma
    pub fn check_grammar_for_disallowed_trailing_comma(
        &mut self,
        list: NodeList,
        diag: &'static Message,
    ) -> bool {
        if list.is_some() && list.has_trailing_comma(self.ast) {
            let len_comma = ",".len() as i32;
            return self.grammar_error_at_pos(
                list.nodes(self.ast).get(0),
                list.end(self.ast) - len_comma,
                len_comma,
                diag,
                args![],
            );
        }
        false
    }

    // Go: checker/grammarchecks.go:678 checkGrammarTypeParameterList
    pub fn check_grammar_type_parameter_list(
        &mut self,
        type_parameters: NodeList,
        file: Node,
    ) -> bool {
        if type_parameters.is_some() && type_parameters.nodes(self.ast).len() == 0 {
            let start = type_parameters.pos(self.ast) - "<".len() as i32;
            let end = skip_trivia(
                &source_file_text(self.ast, file),
                type_parameters.end(self.ast),
            ) + ">".len() as i32;
            return self.grammar_error_at_pos(
                file,
                start,
                end - start,
                diag::Type_parameter_list_cannot_be_empty,
                args![],
            );
        }
        false
    }

    // Go: checker/grammarchecks.go:687 checkGrammarParameterList
    pub fn check_grammar_parameter_list(&mut self, parameters: NodeList) -> bool {
        let mut seen_optional_parameter = false;
        let parameter_nodes = parameters.nodes(self.ast);
        let parameter_count = parameter_nodes.len();

        for i in 0..parameter_count {
            let parameter = parameter_nodes.get(i);
            // PERF: portonly1 item 3. Go reads the fields of
            // `parameters.Nodes[i].AsParameterDeclaration()` (grammarchecks.go:692)
            // from one struct; `parameter_parts` reads them with one node data
            // load. A parameter list holds only ParameterDeclaration nodes.
            // For another kind, Go panics too: `AsParameterDeclaration`
            // (ast_generated.go:9158) is the type assertion
            // `n.data.(*ParameterDeclaration)`. The fallback below keeps the
            // old reads (3 field accessors at once). Of these, only
            // `dot_dot_dot_token` fails (`missing_field` latches an internal
            // error and answers NIL), for a kind other than Parameter,
            // BindingElement and NamedTupleMember; `question_token` and
            // `initializer` return NIL. So the port fails for fewer kinds
            // than Go panics for here, but no such kind can be in a
            // parameter list.
            let parts = parameter_parts(self.ast, parameter).unwrap_or_else(|| ParameterParts {
                dot_dot_dot_token: parameter.dot_dot_dot_token(self.ast),
                question_token: parameter.question_token(self.ast),
                initializer: parameter.initializer(self.ast),
            });
            if parts.dot_dot_dot_token.is_some() {
                if i != parameter_count - 1 {
                    return self.grammar_error_on_node(
                        parts.dot_dot_dot_token,
                        diag::A_rest_parameter_must_be_last_in_a_parameter_list,
                        args![],
                    );
                }
                if !parameter.flags(self.ast).intersects(NodeFlags::AMBIENT) {
                    self.check_grammar_for_disallowed_trailing_comma(
                        parameters,
                        diag::A_rest_parameter_or_binding_pattern_may_not_have_a_trailing_comma,
                    );
                }

                if parts.question_token.is_some() {
                    return self.grammar_error_on_node(
                        parts.question_token,
                        diag::A_rest_parameter_cannot_be_optional,
                        args![],
                    );
                }

                if parts.initializer.is_some() {
                    return self.grammar_error_on_node(
                        parameter.name(self.ast),
                        diag::A_rest_parameter_cannot_have_an_initializer,
                        args![],
                    );
                }
            } else if is_optional_declaration(self.ast, parameter) {
                seen_optional_parameter = true;
                if parts.question_token.is_some() && parts.initializer.is_some() {
                    return self.grammar_error_on_node(
                        parameter.name(self.ast),
                        diag::Parameter_cannot_have_question_mark_and_initializer,
                        args![],
                    );
                }
            } else if seen_optional_parameter && parts.initializer.is_nil() {
                return self.grammar_error_on_node(
                    parameter.name(self.ast),
                    diag::A_required_parameter_cannot_follow_an_optional_parameter,
                    args![],
                );
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:722 checkGrammarForUseStrictSimpleParameterList
    pub fn check_grammar_for_use_strict_simple_parameter_list(&mut self, node: Node) -> bool {
        let body = node.body(self.ast);
        let mut use_strict_directive = Node::NIL;
        if body.is_some() && is_block(self.ast, body) {
            // PERF: portonly1 item 3. Go passes `body.Statements()`
            // (grammarchecks.go:727) with no copy; the port read the
            // statements into a new Vec for each function. This is Go
            // binder.go:1360 `FindUseStrictPrologue` on the statements in
            // place (`find_use_strict_prologue` in `binder/strict_mode.rs` takes a
            // slice).
            let source_file = get_source_file_of_node(self.ast, node);
            for statement in body.statements(self.ast) {
                if !is_prologue_directive(self.ast, statement) {
                    break;
                }
                if is_use_strict_prologue_directive(self.ast, source_file, statement) {
                    use_strict_directive = statement;
                    break;
                }
            }
        }
        if use_strict_directive.is_some() {
            let non_simple_parameters: Vec<Node> = node
                .parameters(self.ast)
                .iter()
                .filter(|&parameter| {
                    parameter.initializer(self.ast).is_some()
                        || is_binding_pattern(self.ast, parameter.name(self.ast))
                        || is_rest_parameter(self.ast, parameter)
                })
                .collect();
            if !non_simple_parameters.is_empty() {
                for &parameter in &non_simple_parameters {
                    // PORT: Go `c.error(...)` then mutates the stored
                    // diagnostic; the related info is attached before the add.
                    let mut err = new_diagnostic_for_node(
                        self.ast,
                        parameter,
                        diag::This_parameter_is_not_allowed_with_use_strict_directive,
                        args![],
                    );
                    err.add_related_info(Some(create_diagnostic_for_node(
                        self.ast,
                        use_strict_directive,
                        diag::X_use_strict_directive_used_here,
                        args![],
                    )));
                    self.add_diagnostic(err);
                }

                let mut err = new_diagnostic_for_node(
                    self.ast,
                    use_strict_directive,
                    diag::X_use_strict_directive_cannot_be_used_with_non_simple_parameter_list,
                    args![],
                );
                for (index, &parameter) in non_simple_parameters.iter().enumerate() {
                    let related_message = if index == 0 {
                        diag::Non_simple_parameter_declared_here
                    } else {
                        diag::X_and_here
                    };
                    err.add_related_info(Some(create_diagnostic_for_node(
                        self.ast,
                        parameter,
                        related_message,
                        args![],
                    )));
                }
                self.add_diagnostic(err);

                return true;
            }
        }
        false
    }

    // Go: checker/grammarchecks.go:758 checkGrammarFunctionLikeDeclaration
    pub fn check_grammar_function_like_declaration(&mut self, node: Node) -> bool {
        // Prevent cascading error by short-circuit
        let file = get_source_file_of_node(self.ast, node);
        // PORT: Go reads `node.FunctionLikeData().TypeParameters` and
        // `.Parameters`. For function-like nodes the Go methods
        // `TypeParameterList()` and `ParameterList()` return those same lists.
        let type_parameters = node.type_parameter_list(self.ast);
        let parameters = node.parameter_list(self.ast);
        self.check_grammar_modifiers(node)
            || self.check_grammar_type_parameter_list(type_parameters, file)
            || self.check_grammar_parameter_list(parameters)
            || self.check_grammar_arrow_function(node, file)
            || (is_function_like_declaration(self.ast, node)
                && self.check_grammar_for_use_strict_simple_parameter_list(node))
    }

    // Go: checker/grammarchecks.go:767 checkGrammarClassLikeDeclaration
    pub fn check_grammar_class_like_declaration(&mut self, node: Node) -> bool {
        let file = get_source_file_of_node(self.ast, node);
        self.check_grammar_class_declaration_heritage_clauses(node, file)
            || self.check_grammar_type_parameter_list(node.type_parameter_list(self.ast), file)
    }

    // Go: checker/grammarchecks.go:796 checkGrammarIndexSignatureParameters
    pub fn check_grammar_index_signature_parameters(&mut self, node: Node) -> bool {
        let parameters = node.parameter_list(self.ast);
        let param_nodes = parameters.nodes(self.ast);

        if param_nodes.len() == 0 {
            return self.grammar_error_on_node(
                node,
                diag::An_index_signature_must_have_exactly_one_parameter,
                args![],
            );
        }

        let parameter = param_nodes.get(0);
        if param_nodes.len() != 1 {
            return self.grammar_error_on_node(
                parameter.name(self.ast),
                diag::An_index_signature_must_have_exactly_one_parameter,
                args![],
            );
        }

        self.check_grammar_for_disallowed_trailing_comma(
            parameters,
            diag::An_index_signature_cannot_have_a_trailing_comma,
        );
        if parameter.dot_dot_dot_token(self.ast).is_some() {
            return self.grammar_error_on_node(
                parameter.dot_dot_dot_token(self.ast),
                diag::An_index_signature_cannot_have_a_rest_parameter,
                args![],
            );
        }
        if parameter.modifiers(self.ast).is_some() {
            return self.grammar_error_on_node(
                parameter.name(self.ast),
                diag::An_index_signature_parameter_cannot_have_an_accessibility_modifier,
                args![],
            );
        }
        if parameter.question_token(self.ast).is_some() {
            return self.grammar_error_on_node(
                parameter.question_token(self.ast),
                diag::An_index_signature_parameter_cannot_have_a_question_mark,
                args![],
            );
        }
        if parameter.initializer(self.ast).is_some() {
            return self.grammar_error_on_node(
                parameter.name(self.ast),
                diag::An_index_signature_parameter_cannot_have_an_initializer,
                args![],
            );
        }
        let type_node = parameter.type_(self.ast);
        if type_node.is_nil() {
            return self.grammar_error_on_node(
                parameter.name(self.ast),
                diag::An_index_signature_parameter_must_have_a_type_annotation,
                args![],
            );
        }
        let t = self.get_type_from_type_node(type_node);
        if self.some_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.ty(t)
                .flags
                .intersects(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE)
        }) || self.is_generic_type(t)
        {
            return self.grammar_error_on_node(
                parameter.name(self.ast),
                diag::An_index_signature_parameter_type_cannot_be_a_literal_type_or_generic_type_Consider_using_a_mapped_object_type_instead,
                args![],
            );
        }
        if !self.every_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.is_valid_index_key_type(t)
        }) {
            return self.grammar_error_on_node(
                parameter.name(self.ast),
                diag::An_index_signature_parameter_type_must_be_string_number_symbol_or_a_template_literal_type,
                args![],
            );
        }
        if node.type_(self.ast).is_nil() {
            return self.grammar_error_on_node(
                node,
                diag::An_index_signature_must_have_a_type_annotation,
                args![],
            );
        }
        false
    }

    // Go: checker/grammarchecks.go:840 checkGrammarIndexSignature
    pub fn check_grammar_index_signature(&mut self, node: Node) -> bool {
        // Prevent cascading error by short-circuit
        self.check_grammar_modifiers(node) || self.check_grammar_index_signature_parameters(node)
    }

    // Go: checker/grammarchecks.go:845 checkGrammarForAtLeastOneTypeArgument
    pub fn check_grammar_for_at_least_one_type_argument(
        &mut self,
        node: Node,
        type_arguments: NodeList,
    ) -> bool {
        if type_arguments.is_some() && type_arguments.nodes(self.ast).len() == 0 {
            let source_file = get_source_file_of_node(self.ast, node);
            let start = type_arguments.pos(self.ast) - "<".len() as i32;
            let end = skip_trivia(
                &source_file_text(self.ast, source_file),
                type_arguments.end(self.ast),
            ) + ">".len() as i32;
            return self.grammar_error_at_pos(
                source_file,
                start,
                end - start,
                diag::Type_argument_list_cannot_be_empty,
                args![],
            );
        }
        false
    }

    // Go: checker/grammarchecks.go:855 checkGrammarTypeArguments
    pub fn check_grammar_type_arguments(&mut self, node: Node, type_arguments: NodeList) -> bool {
        self.check_grammar_for_disallowed_trailing_comma(
            type_arguments,
            diag::Trailing_comma_not_allowed,
        ) || self.check_grammar_for_at_least_one_type_argument(node, type_arguments)
    }

    // Go: checker/grammarchecks.go:859 checkGrammarTaggedTemplateChain
    pub fn check_grammar_tagged_template_chain(&mut self, node: Node) -> bool {
        if node.question_dot_token(self.ast).is_some()
            || node.flags(self.ast).intersects(NodeFlags::OPTIONAL_CHAIN)
        {
            return self.grammar_error_on_node(
                node.template(self.ast),
                diag::Tagged_template_expressions_are_not_permitted_in_an_optional_chain,
                args![],
            );
        }
        false
    }

    // Go: checker/grammarchecks.go:866 checkGrammarHeritageClause
    pub fn check_grammar_heritage_clause(&mut self, node: Node) -> bool {
        let types = node.types(self.ast);
        if self.check_grammar_for_disallowed_trailing_comma(types, diag::Trailing_comma_not_allowed)
        {
            return true;
        }
        if types.is_some() && types.nodes(self.ast).len() == 0 {
            let list_type = token_to_string(node.token(self.ast));
            // TODO(danielr): why not error on the token?
            return self.grammar_error_at_pos(
                node,
                types.pos(self.ast),
                0,
                diag::X_0_list_cannot_be_empty,
                args![list_type],
            );
        }

        for node in types.nodes(self.ast) {
            if self.check_grammar_expression_with_type_arguments(node) {
                return true;
            }
        }
        false
    }

    // Go: checker/grammarchecks.go:885 checkGrammarExpressionWithTypeArguments
    pub fn check_grammar_expression_with_type_arguments(
        &mut self,
        node: Node, /*Union[ExpressionWithTypeArguments, TypeQuery]*/
    ) -> bool {
        if is_expression_with_type_arguments(self.ast, node)
            && node.expression(self.ast).kind(self.ast) == SyntaxKind::ImportKeyword
            && node.type_argument_list(self.ast).is_some()
        {
            return self.grammar_error_on_node(
                node,
                diag::This_use_of_import_is_invalid_import_calls_can_be_written_but_they_must_have_parentheses_and_cannot_have_type_arguments,
                args![],
            );
        }
        self.check_grammar_type_arguments(node, node.type_argument_list(self.ast))
    }

    // Go: checker/grammarchecks.go:892 checkGrammarClassDeclarationHeritageClauses
    pub fn check_grammar_class_declaration_heritage_clauses(
        &mut self,
        node: Node,
        _file: Node,
    ) -> bool {
        let mut seen_extends_clause = false;
        let mut seen_implements_clause = false;

        // PORT: Go reads `node.ClassLikeData().HeritageClauses`; the generated
        // `heritage_clauses()` field accessor reads the same field.
        let heritage_clauses = node.heritage_clauses(self.ast);

        if !self.check_grammar_modifiers(node) && heritage_clauses.is_some() {
            for heritage_clause_node in heritage_clauses.nodes(self.ast) {
                let heritage_clause = heritage_clause_node;
                if heritage_clause.token(self.ast) == SyntaxKind::ExtendsKeyword {
                    if seen_extends_clause {
                        return self.grammar_error_on_first_token(
                            heritage_clause_node,
                            diag::X_extends_clause_already_seen,
                            args![],
                        );
                    }

                    if seen_implements_clause {
                        return self.grammar_error_on_first_token(
                            heritage_clause_node,
                            diag::X_extends_clause_must_precede_implements_clause,
                            args![],
                        );
                    }

                    let type_nodes = heritage_clause.types(self.ast).nodes(self.ast);
                    if type_nodes.len() > 1 {
                        return self.grammar_error_on_first_token(
                            type_nodes.get(1),
                            diag::Classes_can_only_extend_a_single_class,
                            args![],
                        );
                    }

                    seen_extends_clause = true;
                } else {
                    if heritage_clause.token(self.ast) != SyntaxKind::ImplementsKeyword {
                        panic!("Unexpected token {:?}", heritage_clause.token(self.ast));
                    }
                    if seen_implements_clause {
                        return self.grammar_error_on_first_token(
                            heritage_clause_node,
                            diag::X_implements_clause_already_seen,
                            args![],
                        );
                    }

                    seen_implements_clause = true;
                }

                // Grammar checking heritageClause inside class declaration
                self.check_grammar_heritage_clause(heritage_clause);
            }
        }

        false
    }
    // Go: checker/grammarchecks.go:935 checkGrammarInterfaceDeclaration
    pub fn check_grammar_interface_declaration(&mut self, node: Node) -> bool {
        let heritage_clauses = node.heritage_clauses(self.ast);
        if !heritage_clauses.is_nil() {
            let mut seen_extends_clause = false;
            for heritage_clause_node in heritage_clauses.nodes(self.ast).iter() {
                let heritage_clause = heritage_clause_node;

                match heritage_clause.token(self.ast) {
                    SyntaxKind::ExtendsKeyword => {
                        if seen_extends_clause {
                            return self.grammar_error_on_first_token(
                                heritage_clause_node,
                                diag::X_extends_clause_already_seen,
                                args![],
                            );
                        }
                        seen_extends_clause = true;
                    }
                    SyntaxKind::ImplementsKeyword => {
                        return self.grammar_error_on_first_token(
                            heritage_clause_node,
                            diag::Interface_declaration_cannot_have_implements_clause,
                            args![],
                        );
                    }
                    token => panic!("Unexpected token {:?}", token),
                }

                // Grammar checking heritageClause inside class declaration
                self.check_grammar_heritage_clause(heritage_clause);
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:961 checkGrammarComputedPropertyName
    pub fn check_grammar_computed_property_name(&mut self, node: Node) -> bool {
        // If node is not a computedPropertyName, just skip the grammar checking
        if node.kind(self.ast) != SyntaxKind::ComputedPropertyName {
            return false;
        }

        let expression = node.expression(self.ast);
        if expression.kind(self.ast) == SyntaxKind::BinaryExpression
            && expression.operator_token(self.ast).kind(self.ast) == SyntaxKind::CommaToken
        {
            return self.grammar_error_on_node(
                expression,
                diag::A_comma_expression_is_not_allowed_in_a_computed_property_name,
                args![],
            );
        }
        false
    }

    // Go: checker/grammarchecks.go:974 checkGrammarForGenerator
    pub fn check_grammar_for_generator(&mut self, node: Node) -> bool {
        // PORT: Go `node.BodyData()` is non-nil exactly for the kinds that embed
        // `BodyBase` (directly or through `FunctionLikeWithBodyBase`). The body
        // data fields are read through the per-field accessors.
        let has_body_data = matches!(
            node.kind(self.ast),
            SyntaxKind::FunctionDeclaration
                | SyntaxKind::Constructor
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::ArrowFunction
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ModuleDeclaration
        );
        if has_body_data && node.asterisk_token(self.ast).is_some() {
            let asterisk_token = node.asterisk_token(self.ast);
            if node.kind(self.ast) != SyntaxKind::FunctionDeclaration
                && node.kind(self.ast) != SyntaxKind::FunctionExpression
                && node.kind(self.ast) != SyntaxKind::MethodDeclaration
            {
                panic!("Unexpected node kind {:?}", node.kind(self.ast));
            }
            if node.flags(self.ast).intersects(NodeFlags::AMBIENT) {
                return self.grammar_error_on_node(
                    asterisk_token,
                    diag::Generators_are_not_allowed_in_an_ambient_context,
                    args![],
                );
            }
            if node.body(self.ast).is_nil() {
                return self.grammar_error_on_node(
                    asterisk_token,
                    diag::An_overload_signature_cannot_be_declared_as_a_generator,
                    args![],
                );
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:990 checkGrammarForInvalidQuestionMark
    pub fn check_grammar_for_invalid_question_mark(
        &mut self,
        postfix_token: Node,
        message: &'static Message,
    ) -> bool {
        postfix_token.is_some()
            && postfix_token.kind(self.ast) == SyntaxKind::QuestionToken
            && self.grammar_error_on_node(postfix_token, message, args![])
    }

    // Go: checker/grammarchecks.go:994 checkGrammarForInvalidExclamationToken
    pub fn check_grammar_for_invalid_exclamation_token(
        &mut self,
        postfix_token: Node,
        message: &'static Message,
    ) -> bool {
        postfix_token.is_some()
            && postfix_token.kind(self.ast) == SyntaxKind::ExclamationToken
            && self.grammar_error_on_node(postfix_token, message, args![])
    }

    // Go: checker/grammarchecks.go:1289 checkGrammarAccessor
    pub fn check_grammar_accessor(&mut self, accessor: Node) -> bool {
        let body = accessor.body(self.ast);
        if !accessor.flags(self.ast).intersects(NodeFlags::AMBIENT)
            && (accessor.parent(self.ast).kind(self.ast) != SyntaxKind::TypeLiteral)
            && (accessor.parent(self.ast).kind(self.ast) != SyntaxKind::InterfaceDeclaration)
        {
            if body.is_nil() && !has_syntactic_modifier(self.ast, accessor, ModifierFlags::ABSTRACT)
            {
                return self.grammar_error_at_pos(
                    accessor,
                    accessor.end(self.ast) - 1,
                    ";".len() as i32,
                    diag::X_0_expected,
                    args!["{"],
                );
            }
        }
        if body.is_some() {
            if has_syntactic_modifier(self.ast, accessor, ModifierFlags::ABSTRACT) {
                return self.grammar_error_on_node(
                    accessor,
                    diag::An_abstract_accessor_cannot_have_an_implementation,
                    args![],
                );
            }
            if accessor.parent(self.ast).kind(self.ast) == SyntaxKind::TypeLiteral
                || accessor.parent(self.ast).kind(self.ast) == SyntaxKind::InterfaceDeclaration
            {
                return self.grammar_error_on_node(
                    body,
                    diag::An_implementation_cannot_be_declared_in_ambient_contexts,
                    args![],
                );
            }
        }

        // PORT: Go reads `accessor.FunctionLikeData().TypeParameters`; accessors
        // always have function-like data, and `type_parameter_list()` (Go
        // `Node.TypeParameterList()`) returns that same list.
        let type_parameters = accessor.type_parameter_list(self.ast);

        if !type_parameters.is_nil() {
            return self.grammar_error_on_node(
                accessor.name(self.ast),
                diag::An_accessor_cannot_have_type_parameters,
                args![],
            );
        }
        if !self.does_accessor_have_correct_parameter_count(accessor) {
            return self.grammar_error_on_node(
                accessor.name(self.ast),
                if accessor.kind(self.ast) == SyntaxKind::GetAccessor {
                    diag::A_get_accessor_cannot_have_parameters
                } else {
                    diag::A_set_accessor_must_have_exactly_one_parameter
                },
                args![],
            );
        }
        if accessor.kind(self.ast) == SyntaxKind::SetAccessor {
            // PORT: Go `funcData.Type` is the accessor's `Type` field (`type_()`).
            if accessor.type_(self.ast).is_some() {
                return self.grammar_error_on_node(
                    accessor.name(self.ast),
                    diag::A_set_accessor_cannot_have_a_return_type_annotation,
                    args![],
                );
            }

            let parameter_node = get_set_accessor_value_parameter(self.ast, accessor);
            if parameter_node.is_nil() {
                panic!("Return value does not match parameter count assertion.");
            }
            let parameter = parameter_node;
            if parameter.dot_dot_dot_token(self.ast).is_some() {
                return self.grammar_error_on_node(
                    parameter.dot_dot_dot_token(self.ast),
                    diag::A_set_accessor_cannot_have_rest_parameter,
                    args![],
                );
            }
            if parameter.question_token(self.ast).is_some() {
                return self.grammar_error_on_node(
                    parameter.question_token(self.ast),
                    diag::A_set_accessor_cannot_have_an_optional_parameter,
                    args![],
                );
            }
            if parameter.initializer(self.ast).is_some() {
                return self.grammar_error_on_node(
                    accessor.name(self.ast),
                    diag::A_set_accessor_parameter_cannot_have_an_initializer,
                    args![],
                );
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:1345 doesAccessorHaveCorrectParameterCount
    // Does the accessor have the right number of parameters?
    //
    //	A `get` accessor has no parameters or a single `this` parameter.
    //	A `set` accessor has one parameter or a `this` parameter and one more parameter.
    pub fn does_accessor_have_correct_parameter_count(&self, accessor: Node) -> bool {
        // `getAccessorThisParameter` returns `nil` if the accessor's arity is incorrect,
        // even if there is a `this` parameter declared.
        self.get_accessor_this_parameter(accessor).is_some()
            || accessor.parameters(self.ast).len()
                == if accessor.kind(self.ast) == SyntaxKind::GetAccessor {
                    0
                } else {
                    1
                }
    }

    // Go: checker/grammarchecks.go:1351 checkGrammarTypeOperatorNode
    pub fn check_grammar_type_operator_node(&mut self, node: Node) -> bool {
        if node.operator(self.ast) == SyntaxKind::UniqueKeyword {
            let inner_type = node.type_(self.ast);
            if inner_type.kind(self.ast) != SyntaxKind::SymbolKeyword {
                return self.grammar_error_on_node(
                    inner_type,
                    diag::X_0_expected,
                    args![token_to_string(SyntaxKind::SymbolKeyword)],
                );
            }
            let parent = walk_up_parenthesized_types(self.ast, node.parent(self.ast));
            match parent.kind(self.ast) {
                SyntaxKind::VariableDeclaration => {
                    let decl = parent;
                    if decl.name(self.ast).kind(self.ast) != SyntaxKind::Identifier {
                        return self.grammar_error_on_node(
                            node,
                            diag::X_unique_symbol_types_may_not_be_used_on_a_variable_declaration_with_a_binding_name,
                            args![],
                        );
                    }
                    if !is_variable_declaration_in_variable_statement(self.ast, decl) {
                        return self.grammar_error_on_node(
                            node,
                            diag::X_unique_symbol_types_are_only_allowed_on_variables_in_a_variable_statement,
                            args![],
                        );
                    }
                    if !decl
                        .parent(self.ast)
                        .flags(self.ast)
                        .intersects(NodeFlags::CONST)
                    {
                        return self.grammar_error_on_node(
                            parent.name(self.ast),
                            diag::A_variable_whose_type_is_a_unique_symbol_type_must_be_const,
                            args![],
                        );
                    }
                }
                SyntaxKind::PropertyDeclaration => {
                    if !is_static(self.ast, parent) || !has_readonly_modifier(self.ast, parent) {
                        return self.grammar_error_on_node(
                            parent.name(self.ast),
                            diag::A_property_of_a_class_whose_type_is_a_unique_symbol_type_must_be_both_static_and_readonly,
                            args![],
                        );
                    }
                }
                SyntaxKind::PropertySignature => {
                    if !has_syntactic_modifier(self.ast, parent, ModifierFlags::READONLY) {
                        return self.grammar_error_on_node(
                            parent.name(self.ast),
                            diag::A_property_of_an_interface_or_type_literal_whose_type_is_a_unique_symbol_type_must_be_readonly,
                            args![],
                        );
                    }
                }
                _ => {
                    return self.grammar_error_on_node(
                        node,
                        diag::X_unique_symbol_types_are_not_allowed_here,
                        args![],
                    );
                }
            }
        } else if node.operator(self.ast) == SyntaxKind::ReadonlyKeyword {
            let inner_type = node.type_(self.ast);
            if inner_type.kind(self.ast) != SyntaxKind::ArrayType
                && inner_type.kind(self.ast) != SyntaxKind::TupleType
            {
                return self.grammar_error_on_first_token(
                    node,
                    diag::X_readonly_type_modifier_is_only_permitted_on_array_and_tuple_literal_types,
                    args![token_to_string(SyntaxKind::SymbolKeyword)],
                );
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:1391 checkGrammarForInvalidDynamicName
    pub fn check_grammar_for_invalid_dynamic_name(
        &mut self,
        node: Node,
        message: &'static Message,
    ) -> bool {
        if !self.is_non_bindable_dynamic_name(node) {
            return false;
        }
        let expression = if is_element_access_expression(self.ast, node) {
            skip_parentheses(self.ast, node.argument_expression(self.ast))
        } else {
            node.expression(self.ast)
        };

        if !is_entity_name_expression(self.ast, expression) {
            return self.grammar_error_on_node(node, message, args![]);
        }

        false
    }

    // Go: checker/grammarchecks.go:1410 isNonBindableDynamicName
    // Indicates whether a declaration name is a dynamic name that cannot be late-bound.
    pub fn is_non_bindable_dynamic_name(&mut self, node: Node) -> bool {
        is_dynamic_name(self.ast, node) && !self.is_late_bindable_name(node)
    }

    // Go: checker/grammarchecks.go:1414 checkGrammarMethod
    pub fn check_grammar_method(
        &mut self,
        node: Node, /*Union[MethodDeclaration, MethodSignature]*/
    ) -> bool {
        if self.check_grammar_function_like_declaration(node) {
            return true;
        }

        if node.kind(self.ast) == SyntaxKind::MethodDeclaration {
            if node.parent(self.ast).kind(self.ast) == SyntaxKind::ObjectLiteralExpression {
                // We only disallow modifier on a method declaration if it is a property of object-literal-expression
                let modifiers = node.modifiers(self.ast);
                if !modifiers.is_nil()
                    && !(modifiers.nodes(self.ast).len() == 1
                        && modifiers.nodes(self.ast).get(0).kind(self.ast)
                            == SyntaxKind::AsyncKeyword)
                {
                    return self.grammar_error_on_first_token(
                        node,
                        diag::Modifiers_cannot_appear_here,
                        args![],
                    );
                }

                let postfix_token = node.postfix_token(self.ast);
                if self.check_grammar_for_invalid_question_mark(
                    postfix_token,
                    diag::An_object_member_cannot_be_declared_optional,
                ) {
                    return true;
                }
                if self.check_grammar_for_invalid_exclamation_token(
                    postfix_token,
                    diag::A_definite_assignment_assertion_is_not_permitted_in_this_context,
                ) {
                    return true;
                }
                if node.body(self.ast).is_nil() {
                    return self.grammar_error_at_pos(
                        node,
                        node.end(self.ast) - 1,
                        ";".len() as i32,
                        diag::X_0_expected,
                        args!["{"],
                    );
                }
            }
            if self.check_grammar_for_generator(node) {
                return true;
            }
        }

        if is_class_like(self.ast, node.parent(self.ast)) {
            // Technically, computed properties in ambient contexts is disallowed
            // for property declarations and accessors too, not just methods.
            // However, property declarations disallow computed names in general,
            // and accessors are not allowed in ambient contexts in general,
            // so this error only really matters for methods.
            if node.flags(self.ast).intersects(NodeFlags::AMBIENT) {
                return self.check_grammar_for_invalid_dynamic_name(
                    node.name(self.ast),
                    diag::A_computed_property_name_in_an_ambient_context_must_refer_to_an_expression_whose_type_is_a_literal_type_or_a_unique_symbol_type,
                );
            } else if node.kind(self.ast) == SyntaxKind::MethodDeclaration
                && node.body(self.ast).is_nil()
            {
                return self.check_grammar_for_invalid_dynamic_name(
                    node.name(self.ast),
                    diag::A_computed_property_name_in_a_method_overload_must_refer_to_an_expression_whose_type_is_a_literal_type_or_a_unique_symbol_type,
                );
            }
        } else if node.parent(self.ast).kind(self.ast) == SyntaxKind::InterfaceDeclaration {
            return self.check_grammar_for_invalid_dynamic_name(
                node.name(self.ast),
                diag::A_computed_property_name_in_an_interface_must_refer_to_an_expression_whose_type_is_a_literal_type_or_a_unique_symbol_type,
            );
        } else if node.parent(self.ast).kind(self.ast) == SyntaxKind::TypeLiteral {
            return self.check_grammar_for_invalid_dynamic_name(
                node.name(self.ast),
                diag::A_computed_property_name_in_a_type_literal_must_refer_to_an_expression_whose_type_is_a_literal_type_or_a_unique_symbol_type,
            );
        }

        false
    }
    // Go: checker/grammarchecks.go:1841 checkGrammarConstructorTypeParameters
    pub fn check_grammar_constructor_type_parameters(&mut self, node: Node) -> bool {
        // PORT: Go reads the `TypeParameters` *NodeList field; the Node method
        // `TypeParameterList()` returns that same list.
        let range_ = node.type_parameter_list(self.ast);
        if !range_.is_nil() {
            let pos: i32;
            if range_.pos(self.ast) == range_.end(self.ast) {
                pos = range_.pos(self.ast);
            } else {
                pos = skip_trivia(
                    &source_file_text(self.ast, get_source_file_of_node(self.ast, node)),
                    range_.pos(self.ast),
                );
            }
            return self.grammar_error_at_pos(
                node,
                pos,
                range_.end(self.ast) - pos,
                diag::Type_parameters_cannot_appear_on_a_constructor_declaration,
                args![],
            );
        }

        false
    }

    // Go: checker/grammarchecks.go:1856 checkGrammarConstructorTypeAnnotation
    pub fn check_grammar_constructor_type_annotation(&mut self, node: Node) -> bool {
        let t = node.type_(self.ast);
        if t.is_some() {
            return self.grammar_error_on_node(
                t,
                diag::Type_annotation_cannot_appear_on_a_constructor_declaration,
                args![],
            );
        }
        false
    }

    // Go: checker/grammarchecks.go:1864 checkGrammarProperty
    pub fn check_grammar_property(
        &mut self,
        node: Node, /*Union[PropertyDeclaration, PropertySignature]*/
    ) -> bool {
        let property_name = node.name(self.ast);
        if is_computed_property_name(self.ast, property_name)
            && is_binary_expression(self.ast, property_name.expression(self.ast))
            && property_name
                .expression(self.ast)
                .operator_token(self.ast)
                .kind(self.ast)
                == SyntaxKind::InKeyword
        {
            return self.grammar_error_on_node(
                node.parent(self.ast).members(self.ast).get(0),
                diag::A_mapped_type_may_not_declare_properties_or_methods,
                args![],
            );
        }
        if is_class_like(self.ast, node.parent(self.ast)) {
            if is_string_literal(self.ast, property_name)
                && property_name.text(self.ast) == "constructor"
            {
                return self.grammar_error_on_node(
                    property_name,
                    diag::Classes_may_not_have_a_field_named_constructor,
                    args![],
                );
            }
            if self.check_grammar_for_invalid_dynamic_name(
                property_name,
                diag::A_computed_property_name_in_a_class_property_declaration_must_have_a_simple_literal_type_or_a_unique_symbol_type,
            ) {
                return true;
            }
            if is_auto_accessor_property_declaration(self.ast, node)
                && self.check_grammar_for_invalid_question_mark(
                    node.postfix_token(self.ast),
                    diag::An_accessor_property_cannot_be_declared_optional,
                )
            {
                return true;
            }
        } else if is_interface_declaration(self.ast, node.parent(self.ast)) {
            if self.check_grammar_for_invalid_dynamic_name(
                property_name,
                diag::A_computed_property_name_in_an_interface_must_refer_to_an_expression_whose_type_is_a_literal_type_or_a_unique_symbol_type,
            ) {
                return true;
            }
            if !is_property_signature_declaration(self.ast, node) {
                // Interfaces cannot contain property declarations
                panic!("Unexpected node kind {:?}", node.kind(self.ast));
            }
            let initializer = node.initializer(self.ast);
            if initializer.is_some() {
                return self.grammar_error_on_node(
                    initializer,
                    diag::An_interface_property_cannot_have_an_initializer,
                    args![],
                );
            }
        } else if is_type_literal_node(self.ast, node.parent(self.ast)) {
            if self.check_grammar_for_invalid_dynamic_name(
                node.name(self.ast),
                diag::A_computed_property_name_in_a_type_literal_must_refer_to_an_expression_whose_type_is_a_literal_type_or_a_unique_symbol_type,
            ) {
                return true;
            }
            if !is_property_signature_declaration(self.ast, node) {
                // Type literals cannot contain property declarations
                panic!("Unexpected node kind {:?}", node.kind(self.ast));
            }
            let initializer = node.initializer(self.ast);
            if initializer.is_some() {
                return self.grammar_error_on_node(
                    initializer,
                    diag::A_type_literal_property_cannot_have_an_initializer,
                    args![],
                );
            }
        }

        if node.flags(self.ast).intersects(NodeFlags::AMBIENT) {
            self.check_ambient_initializer(node);
        }

        if is_property_declaration(self.ast, node) {
            let postfix_token = node.postfix_token(self.ast);
            if postfix_token.is_some()
                && postfix_token.kind(self.ast) == SyntaxKind::ExclamationToken
            {
                if node.initializer(self.ast).is_some() {
                    return self.grammar_error_on_node(
                        postfix_token,
                        diag::Declarations_with_initializers_cannot_also_have_definite_assignment_assertions,
                        args![],
                    );
                } else if node.type_(self.ast).is_nil() {
                    return self.grammar_error_on_node(
                        postfix_token,
                        diag::Declarations_with_definite_assignment_assertions_must_also_have_type_annotations,
                        args![],
                    );
                } else if !is_class_like(self.ast, node.parent(self.ast))
                    || node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                    || is_static(self.ast, node)
                    || has_abstract_modifier(self.ast, node)
                {
                    return self.grammar_error_on_node(
                        postfix_token,
                        diag::A_definite_assignment_assertion_is_not_permitted_in_this_context,
                        args![],
                    );
                }
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:1925 checkAmbientInitializer
    pub fn check_ambient_initializer(&mut self, node: Node) -> bool {
        let initializer: Node;
        let type_node: Node;
        match node.kind(self.ast) {
            SyntaxKind::VariableDeclaration => {
                initializer = node.initializer(self.ast);
                type_node = node.type_(self.ast);
            }
            SyntaxKind::PropertyDeclaration => {
                initializer = node.initializer(self.ast);
                type_node = node.type_(self.ast);
            }
            SyntaxKind::PropertySignature => {
                initializer = node.initializer(self.ast);
                type_node = node.type_(self.ast);
            }
            _ => panic!("Unexpected node kind {:?}", node.kind(self.ast)),
        }

        if initializer.is_some() {
            let is_invalid_initializer =
                !(is_initializer_string_or_number_literal_expression(self.ast, initializer)
                    || self.is_initializer_simple_literal_enum_reference(initializer)
                    || initializer.kind(self.ast) == SyntaxKind::TrueKeyword
                    || initializer.kind(self.ast) == SyntaxKind::FalseKeyword
                    || is_initializer_big_int_literal_expression(self.ast, initializer));
            let is_const_or_readonly = is_declaration_readonly(self.ast, node)
                || is_variable_declaration(self.ast, node) && self.is_var_const_like(node);
            if is_const_or_readonly && type_node.is_nil() {
                if is_invalid_initializer {
                    return self.grammar_error_on_node(
                        initializer,
                        diag::A_const_initializer_in_an_ambient_context_must_be_a_string_or_numeric_literal_or_literal_enum_reference,
                        args![],
                    );
                }
            } else {
                return self.grammar_error_on_node(
                    initializer,
                    diag::Initializers_are_not_allowed_in_ambient_contexts,
                    args![],
                );
            }
        }

        false
    }
}

// Go: checker/grammarchecks.go:1960 isInitializerStringOrNumberLiteralExpression
pub fn is_initializer_string_or_number_literal_expression(ast: &Ast, expr: Node) -> bool {
    is_string_or_numeric_literal_like(ast, expr)
        || expr.kind(ast) == SyntaxKind::PrefixUnaryExpression
            && expr.operator(ast) == SyntaxKind::MinusToken
            && expr.operand(ast).kind(ast) == SyntaxKind::NumericLiteral
}

// Go: checker/grammarchecks.go:1965 isInitializerBigIntLiteralExpression
pub fn is_initializer_big_int_literal_expression(ast: &Ast, expr: Node) -> bool {
    if expr.kind(ast) == SyntaxKind::BigIntLiteral {
        return true;
    }

    if expr.kind(ast) == SyntaxKind::PrefixUnaryExpression {
        return expr.operator(ast) == SyntaxKind::MinusToken
            && expr.operand(ast).kind(ast) == SyntaxKind::BigIntLiteral;
    }

    false
}

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:1978 isInitializerSimpleLiteralEnumReference
    pub fn is_initializer_simple_literal_enum_reference(&mut self, expr: Node) -> bool {
        if is_property_access_expression(self.ast, expr) {
            let t = self.check_expression_cached(expr);
            return self.ty(t).flags.intersects(TypeFlags::ENUM_LIKE);
        }

        if is_element_access_expression(self.ast, expr) {
            return is_initializer_string_or_number_literal_expression(
                self.ast,
                expr.argument_expression(self.ast),
            ) && is_entity_name_expression(self.ast, expr.expression(self.ast))
                && {
                    let t = self.check_expression_cached(expr);
                    self.ty(t).flags.intersects(TypeFlags::ENUM_LIKE)
                };
        }

        false
    }
}
