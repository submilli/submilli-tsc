//! Grammar of statements: loops, jumps, variable declarations and what ambient
//! context allows.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:1182 checkGrammarForInOrForOfStatement
    pub fn check_grammar_for_in_or_for_of_statement(
        &mut self,
        for_in_or_of_statement: Node,
    ) -> bool {
        let as_node = for_in_or_of_statement;
        if self.check_grammar_statement_in_ambient_context(as_node) {
            return true;
        }

        if for_in_or_of_statement.kind(self.ast) == SyntaxKind::ForOfStatement
            && for_in_or_of_statement.await_modifier(self.ast).is_some()
        {
            let await_modifier = for_in_or_of_statement.await_modifier(self.ast);
            if !for_in_or_of_statement
                .flags(self.ast)
                .intersects(NodeFlags::AWAIT_CONTEXT)
            {
                let source_file = get_source_file_of_node(self.ast, as_node);
                if is_in_top_level_context(self.ast, as_node) {
                    if !self.has_parse_diagnostics(source_file) {
                        if !is_external_module(self.ast, source_file) {
                            self.add_diagnostic(create_diagnostic_for_node(self.ast,
                                await_modifier,
                                diag::X_for_await_loops_are_only_allowed_at_the_top_level_of_a_file_when_that_file_is_a_module_but_this_file_has_no_imports_or_exports_Consider_adding_an_empty_export_to_make_this_file_a_module,
                                args![],
                            ));
                        }
                    }
                } else {
                    // use of 'for-await-of' in non-async function
                    if !self.has_parse_diagnostics(source_file) {
                        let mut diagnostic = create_diagnostic_for_node(self.ast,
                            await_modifier,
                            diag::X_for_await_loops_are_only_allowed_within_async_functions_and_at_the_top_levels_of_modules,
                            args![],
                        );
                        let containing_func =
                            get_containing_function(self.ast, for_in_or_of_statement);
                        if containing_func.is_some()
                            && containing_func.kind(self.ast) != SyntaxKind::Constructor
                        {
                            go_assert!(
                                !get_function_flags(self.ast, containing_func)
                                    .intersects(FunctionFlags::ASYNC),
                                "Enclosing function should never be an async function."
                            );
                            let related_info = create_diagnostic_for_node(
                                self.ast,
                                containing_func,
                                diag::Did_you_mean_to_mark_this_function_as_async,
                                args![],
                            );
                            diagnostic.add_related_info(Some(related_info));
                        }
                        self.add_diagnostic(diagnostic);
                        return true;
                    }
                }
            }
        }

        let initializer = for_in_or_of_statement.initializer(self.ast);
        if is_for_of_statement(self.ast, as_node)
            && !for_in_or_of_statement
                .flags(self.ast)
                .intersects(NodeFlags::AWAIT_CONTEXT)
            && is_identifier(self.ast, initializer)
            && initializer.text(self.ast) == "async"
        {
            self.grammar_error_on_node(
                initializer,
                diag::The_left_hand_side_of_a_for_of_statement_may_not_be_async,
                args![],
            );
            return false;
        }

        if initializer.kind(self.ast) == SyntaxKind::VariableDeclarationList {
            let variable_list = initializer;
            if !self.check_grammar_variable_declaration_list(variable_list) {
                let declarations = variable_list.declarations(self.ast).nodes(self.ast);

                // declarations.length can be zero if there is an error in variable declaration in for-of or for-in
                // See http://www.ecma-international.org/ecma-262/6.0/#sec-for-in-and-for-of-statements for details
                // For example:
                //      var let = 10;
                //      for (let of [1,2,3]) {} // this is invalid ES6 syntax
                //      for (let in [1,2,3]) {} // this is invalid ES6 syntax
                // We will then want to skip on grammar checking on variableList declaration
                if declarations.len() == 0 {
                    return false;
                }

                if declarations.len() > 1 {
                    let diagnostic = if for_in_or_of_statement.kind(self.ast)
                        == SyntaxKind::ForInStatement
                    {
                        diag::Only_a_single_variable_declaration_is_allowed_in_a_for_in_statement
                    } else {
                        diag::Only_a_single_variable_declaration_is_allowed_in_a_for_of_statement
                    };
                    return self.grammar_error_on_first_token(
                        declarations.get(1),
                        diagnostic,
                        args![],
                    );
                }

                let first_variable_declaration = declarations.get(0);
                if first_variable_declaration.initializer(self.ast).is_some() {
                    let diagnostic = if for_in_or_of_statement.kind(self.ast)
                        == SyntaxKind::ForInStatement
                    {
                        diag::The_variable_declaration_of_a_for_in_statement_cannot_have_an_initializer
                    } else {
                        diag::The_variable_declaration_of_a_for_of_statement_cannot_have_an_initializer
                    };
                    return self.grammar_error_on_node(
                        first_variable_declaration.name(self.ast),
                        diagnostic,
                        args![],
                    );
                }
                if first_variable_declaration.type_(self.ast).is_some() {
                    let diagnostic = if for_in_or_of_statement.kind(self.ast)
                        == SyntaxKind::ForInStatement
                    {
                        diag::The_left_hand_side_of_a_for_in_statement_cannot_use_a_type_annotation
                    } else {
                        diag::The_left_hand_side_of_a_for_of_statement_cannot_use_a_type_annotation
                    };
                    return self.grammar_error_on_node(
                        first_variable_declaration,
                        diagnostic,
                        args![],
                    );
                }
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:1462 checkGrammarBreakOrContinueStatement
    pub fn check_grammar_break_or_continue_statement(&mut self, node: Node) -> bool {
        let target_label = node.label(self.ast);
        let mut current = node;
        while current.is_some() {
            if is_function_like_or_class_static_block_declaration(self.ast, current) {
                return self.grammar_error_on_node(
                    node,
                    diag::Jump_target_cannot_cross_function_boundary,
                    args![],
                );
            }

            match current.kind(self.ast) {
                SyntaxKind::LabeledStatement => {
                    if target_label.is_some()
                        && current.label(self.ast).text(self.ast) == target_label.text(self.ast)
                    {
                        // found matching label - verify that label usage is correct
                        // continue can only target labels that are on iteration statements
                        let is_misplaced_continue_label = node.kind(self.ast)
                            == SyntaxKind::ContinueStatement
                            && !is_iteration_statement(
                                self.ast,
                                current.statement(self.ast),
                                true, /*lookInLabeledStatements*/
                            );

                        if is_misplaced_continue_label {
                            return self.grammar_error_on_node(
                                node,
                                diag::A_continue_statement_can_only_jump_to_a_label_of_an_enclosing_iteration_statement,
                                args![],
                            );
                        }

                        return false;
                    }
                }
                SyntaxKind::SwitchStatement => {
                    if node.kind(self.ast) == SyntaxKind::BreakStatement && target_label.is_nil() {
                        // unlabeled break within switch statement - ok
                        return false;
                    }
                }
                _ => {
                    if is_iteration_statement(
                        self.ast, current, false, /*lookInLabeledStatements*/
                    ) && target_label.is_nil()
                    {
                        // unlabeled break or continue within iteration statement - ok
                        return false;
                    }
                }
            }

            current = current.parent(self.ast);
        }

        if target_label.is_some() {
            let message = if node.kind(self.ast) == SyntaxKind::BreakStatement {
                diag::A_break_statement_can_only_jump_to_a_label_of_an_enclosing_statement
            } else {
                diag::A_continue_statement_can_only_jump_to_a_label_of_an_enclosing_iteration_statement
            };

            self.grammar_error_on_node(node, message, args![])
        } else {
            let message = if node.kind(self.ast) == SyntaxKind::BreakStatement {
                diag::A_break_statement_can_only_be_used_within_an_enclosing_iteration_or_switch_statement
            } else {
                diag::A_continue_statement_can_only_be_used_within_an_enclosing_iteration_statement
            };
            self.grammar_error_on_node(node, message, args![])
        }
    }

    // Go: checker/grammarchecks.go:1518 checkGrammarBindingElement
    pub fn check_grammar_binding_element(&mut self, node: Node) -> bool {
        if node.dot_dot_dot_token(self.ast).is_some() {
            let elements = node.parent(self.ast).element_list(self.ast);
            // PORT: Go `core.LastOrNil(elements.Nodes)`.
            let element_nodes = elements.nodes(self.ast);
            let last = if element_nodes.is_empty() {
                Node::NIL
            } else {
                element_nodes.get(element_nodes.len() - 1)
            };
            if node != last {
                return self.grammar_error_on_node(
                    node,
                    diag::A_rest_element_must_be_last_in_a_destructuring_pattern,
                    args![],
                );
            }
            self.check_grammar_for_disallowed_trailing_comma(
                elements,
                diag::A_rest_parameter_or_binding_pattern_may_not_have_a_trailing_comma,
            );

            if node.property_name(self.ast).is_some() {
                return self.grammar_error_on_node(
                    node.name(self.ast),
                    diag::A_rest_element_cannot_have_a_property_name,
                    args![],
                );
            }
        }

        if node.dot_dot_dot_token(self.ast).is_some() && node.initializer(self.ast).is_some() {
            // Error on equals token which immediately precedes the initializer
            return self.grammar_error_at_pos(
                node,
                node.initializer(self.ast).pos(self.ast) - 1,
                1,
                diag::A_rest_element_cannot_have_an_initializer,
                args![],
            );
        }

        false
    }

    // Go: checker/grammarchecks.go:1539 checkGrammarVariableDeclaration
    pub fn check_grammar_variable_declaration(&mut self, node: Node) -> bool {
        let node_flags = self.get_combined_node_flags_cached(node);
        let block_scope_kind = node_flags & NodeFlags::BLOCK_SCOPED;
        if is_binding_pattern(self.ast, node.name(self.ast)) {
            if block_scope_kind == NodeFlags::AWAIT_USING {
                return self.grammar_error_on_node(
                    node,
                    diag::X_0_declarations_may_not_have_binding_patterns,
                    args!["await using"],
                );
            } else if block_scope_kind == NodeFlags::USING {
                return self.grammar_error_on_node(
                    node,
                    diag::X_0_declarations_may_not_have_binding_patterns,
                    args!["using"],
                );
            }
        }

        if node.parent(self.ast).parent(self.ast).kind(self.ast) != SyntaxKind::ForInStatement
            && node.parent(self.ast).parent(self.ast).kind(self.ast) != SyntaxKind::ForOfStatement
        {
            if node_flags.intersects(NodeFlags::AMBIENT) {
                self.check_ambient_initializer(node);
            } else if node.initializer(self.ast).is_nil() {
                if is_binding_pattern(self.ast, node.name(self.ast))
                    && !is_binding_pattern(self.ast, node.parent(self.ast))
                {
                    return self.grammar_error_on_node(
                        node,
                        diag::A_destructuring_declaration_must_have_an_initializer,
                        args![],
                    );
                }
                if block_scope_kind == NodeFlags::AWAIT_USING {
                    return self.grammar_error_on_node(
                        node,
                        diag::X_0_declarations_must_be_initialized,
                        args!["await using"],
                    );
                } else if block_scope_kind == NodeFlags::USING {
                    return self.grammar_error_on_node(
                        node,
                        diag::X_0_declarations_must_be_initialized,
                        args!["using"],
                    );
                } else if block_scope_kind == NodeFlags::CONST {
                    return self.grammar_error_on_node(
                        node,
                        diag::X_0_declarations_must_be_initialized,
                        args!["const"],
                    );
                }
            }
        }

        let exclamation_token = node.exclamation_token(self.ast);
        if exclamation_token.is_some()
            && (node.parent(self.ast).parent(self.ast).kind(self.ast)
                != SyntaxKind::VariableStatement
                || node.type_(self.ast).is_nil()
                || node.initializer(self.ast).is_some()
                || node_flags.intersects(NodeFlags::AMBIENT))
        {
            let message = if node.initializer(self.ast).is_some() {
                diag::Declarations_with_initializers_cannot_also_have_definite_assignment_assertions
            } else if node.type_(self.ast).is_nil() {
                diag::Declarations_with_definite_assignment_assertions_must_also_have_type_annotations
            } else {
                diag::A_definite_assignment_assertion_is_not_permitted_in_this_context
            };
            return self.grammar_error_on_node(exclamation_token, message, args![]);
        }

        // 1. LexicalDeclaration : LetOrConst BindingList ;
        // It is a Syntax Error if the BoundNames of BindingList contains "let".
        // 2. ForDeclaration: ForDeclaration : LetOrConst ForBinding
        // It is a Syntax Error if the BoundNames of ForDeclaration contains "let".

        // It is a SyntaxError if a VariableDeclaration or VariableDeclarationNoIn occurs within strict code
        // and its Identifier is eval or arguments
        !block_scope_kind.is_empty()
            && self.check_grammar_name_in_let_or_const_declarations(node.name(self.ast))
    }

    // Go: checker/grammarchecks.go:1611 checkGrammarNameInLetOrConstDeclarations
    pub fn check_grammar_name_in_let_or_const_declarations(
        &mut self,
        name: Node, /*Union[Identifier, BindingPattern]*/
    ) -> bool {
        if name.kind(self.ast) == SyntaxKind::Identifier {
            if name.text(self.ast) == "let" {
                return self.grammar_error_on_node(
                    name,
                    diag::X_let_is_not_allowed_to_be_used_as_a_name_in_let_or_const_declarations,
                    args![],
                );
            }
        } else {
            let elements = name.elements(self.ast);
            for element in elements.iter() {
                let binding_element = element;
                if binding_element.name(self.ast).is_some() {
                    self.check_grammar_name_in_let_or_const_declarations(
                        binding_element.name(self.ast),
                    );
                }
            }
        }
        false
    }

    // Go: checker/grammarchecks.go:1628 checkGrammarVariableDeclarationList
    pub fn check_grammar_variable_declaration_list(&mut self, declaration_list: Node) -> bool {
        let declarations = declaration_list.declarations(self.ast);
        if self.check_grammar_for_disallowed_trailing_comma(
            declarations,
            diag::Trailing_comma_not_allowed,
        ) {
            return true;
        }

        if declarations.nodes(self.ast).len() == 0 {
            return self.grammar_error_at_pos(
                declaration_list,
                declarations.pos(self.ast),
                declarations.end(self.ast) - declarations.pos(self.ast),
                diag::Variable_declaration_list_cannot_be_empty,
                args![],
            );
        }

        let block_scope_flags = declaration_list.flags(self.ast) & NodeFlags::BLOCK_SCOPED;
        if block_scope_flags == NodeFlags::USING || block_scope_flags == NodeFlags::AWAIT_USING {
            if is_for_in_statement(self.ast, declaration_list.parent(self.ast)) {
                return self.grammar_error_on_node(
                    declaration_list,
                    if block_scope_flags == NodeFlags::USING {
                        diag::The_left_hand_side_of_a_for_in_statement_cannot_be_a_using_declaration
                    } else {
                        diag::The_left_hand_side_of_a_for_in_statement_cannot_be_an_await_using_declaration
                    },
                    args![],
                );
            }
            if declaration_list
                .flags(self.ast)
                .intersects(NodeFlags::AMBIENT)
            {
                return self.grammar_error_on_node(
                    declaration_list,
                    if block_scope_flags == NodeFlags::USING {
                        diag::X_using_declarations_are_not_allowed_in_ambient_contexts
                    } else {
                        diag::X_await_using_declarations_are_not_allowed_in_ambient_contexts
                    },
                    args![],
                );
            }
            if is_variable_statement(self.ast, declaration_list.parent(self.ast))
                && (is_case_clause(self.ast, declaration_list.parent(self.ast).parent(self.ast))
                    || is_default_clause(
                        self.ast,
                        declaration_list.parent(self.ast).parent(self.ast),
                    ))
            {
                return self.grammar_error_on_node(
                    declaration_list,
                    if block_scope_flags == NodeFlags::USING {
                        diag::X_using_declarations_are_not_allowed_in_case_or_default_clauses_unless_contained_within_a_block
                    } else {
                        diag::X_await_using_declarations_are_not_allowed_in_case_or_default_clauses_unless_contained_within_a_block
                    },
                    args![],
                );
            }
        }

        if block_scope_flags == NodeFlags::AWAIT_USING {
            return self.check_grammar_await_or_await_using(declaration_list);
        }

        false
    }

    // Go: checker/grammarchecks.go:1772 checkGrammarForDisallowedBlockScopedVariableStatement
    pub fn check_grammar_for_disallowed_block_scoped_variable_statement(
        &mut self,
        node: Node,
    ) -> bool {
        if !self.container_allows_block_scoped_variable(node.parent(self.ast)) {
            let block_scope_kind = self
                .get_combined_node_flags_cached(node.declaration_list(self.ast))
                & NodeFlags::BLOCK_SCOPED;
            if !block_scope_kind.is_empty() {
                let keyword = if block_scope_kind == NodeFlags::LET {
                    "let"
                } else if block_scope_kind == NodeFlags::CONST {
                    "const"
                } else if block_scope_kind == NodeFlags::USING {
                    "using"
                } else if block_scope_kind == NodeFlags::AWAIT_USING {
                    "await using"
                } else {
                    panic!("Unknown BlockScope flag")
                };
                self.error(
                    node,
                    diag::X_0_declarations_can_only_be_declared_inside_a_block,
                    args![keyword],
                );
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:1796 containerAllowsBlockScopedVariable
    pub fn container_allows_block_scoped_variable(&self, parent: Node) -> bool {
        match parent.kind(self.ast) {
            SyntaxKind::IfStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::WithStatement
            | SyntaxKind::ForStatement
            | SyntaxKind::ForInStatement
            | SyntaxKind::ForOfStatement => return false,
            SyntaxKind::LabeledStatement => {
                return self.container_allows_block_scoped_variable(parent.parent(self.ast));
            }
            _ => {}
        }

        true
    }

    // Go: checker/grammarchecks.go:1994 checkGrammarTopLevelElementForRequiredDeclareModifier
    pub fn check_grammar_top_level_element_for_required_declare_modifier(
        &mut self,
        node: Node,
    ) -> bool {
        // A declare modifier is required for any top level .d.ts declaration except export=, export default, export as namespace
        // interfaces and imports categories:
        //
        //  DeclarationElement:
        //     ExportAssignment
        //     export_opt   InterfaceDeclaration
        //     export_opt   TypeAliasDeclaration
        //     export_opt   ImportDeclaration
        //     export_opt   ExternalImportDeclaration
        //     export_opt   AmbientDeclaration
        //
        // TODO: The spec needs to be amended to reflect this grammar.
        let kind = node.kind(self.ast);
        if kind == SyntaxKind::InterfaceDeclaration
            || kind == SyntaxKind::TypeAliasDeclaration
            || kind == SyntaxKind::ImportDeclaration
            || kind == SyntaxKind::ImportEqualsDeclaration
            || kind == SyntaxKind::ExportDeclaration
            || kind == SyntaxKind::ExportAssignment
            || kind == SyntaxKind::NamespaceExportDeclaration
            || has_syntactic_modifier(
                self.ast,
                node,
                ModifierFlags::AMBIENT | ModifierFlags::EXPORT | ModifierFlags::DEFAULT,
            )
        {
            return false;
        }

        self.grammar_error_on_first_token(
            node,
            diag::Top_level_declarations_in_d_ts_files_must_start_with_either_a_declare_or_export_modifier,
            args![],
        )
    }

    // Go: checker/grammarchecks.go:2014 checkGrammarTopLevelElementsForRequiredDeclareModifier
    pub fn check_grammar_top_level_elements_for_required_declare_modifier(
        &mut self,
        file: Node,
    ) -> bool {
        for decl in file.statements(self.ast).iter() {
            if is_declaration_node(self.ast, decl)
                || decl.kind(self.ast) == SyntaxKind::VariableStatement
            {
                if self.check_grammar_top_level_element_for_required_declare_modifier(decl) {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/grammarchecks.go:2025 checkGrammarSourceFile
    pub fn check_grammar_source_file(&mut self, node: Node) -> bool {
        node.flags(self.ast).intersects(NodeFlags::AMBIENT)
            && self.check_grammar_top_level_elements_for_required_declare_modifier(node)
    }

    // Go: checker/grammarchecks.go:2029 checkGrammarStatementInAmbientContext
    pub fn check_grammar_statement_in_ambient_context(&mut self, node: Node) -> bool {
        if node.flags(self.ast).intersects(NodeFlags::AMBIENT) {
            // Find containing block which is either Block, ModuleBlock, SourceFile
            let has_reported = self
                .node_links
                .get(node)
                .has_reported_statement_in_ambient_context;
            if !has_reported
                && (is_function_like(self.ast, node.parent(self.ast))
                    || is_accessor(self.ast, node.parent(self.ast)))
            {
                let reported = self.grammar_error_on_first_token(
                    node,
                    diag::An_implementation_cannot_be_declared_in_ambient_contexts,
                    args![],
                );
                self.node_links
                    .get(node)
                    .has_reported_statement_in_ambient_context = reported;
                return reported;
            }

            // We are either parented by another statement, or some sort of block.
            // If we're in a block, we only want to really report an error once
            // to prevent noisiness.  So use a bit on the block to indicate if
            // this has already been reported, and don't report if it has.
            //
            let parent = node.parent(self.ast);
            if parent.kind(self.ast) == SyntaxKind::Block
                || parent.kind(self.ast) == SyntaxKind::ModuleBlock
                || parent.kind(self.ast) == SyntaxKind::SourceFile
            {
                // Check if the containing block ever report this error
                if !self
                    .node_links
                    .get(parent)
                    .has_reported_statement_in_ambient_context
                {
                    let reported = self.grammar_error_on_first_token(
                        node,
                        diag::Statements_are_not_allowed_in_ambient_contexts,
                        args![],
                    );
                    self.node_links
                        .get(parent)
                        .has_reported_statement_in_ambient_context = reported;
                    return reported;
                }
            } else {
                // We must be parented by a statement.  If so, there's no need
                // to report the error as our parent will have already done it.
                // debug.Assert(ast.IsStatement(node.Parent)) // !!! commented out in strada - fails if uncommented
            }
        }
        false
    }
}
