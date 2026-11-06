//! Strict mode restrictions that the binder reports on identifiers, reserved
//! words, `delete`, `with`, labels and octal literals, and the `use strict`
//! prologue.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use crate::binder::work;
use crate::prelude::*;

impl<'a> Binder<'a> {
    // Go: binder/binder.go:1309 checkContextualIdentifier
    // The binder visits every node in the syntax tree so it is a convenient place to perform a single localized
    // check for reserved words used as identifiers in strict mode code, as well as `yield` or `await` in
    // [Yield] or [Await] contexts, respectively.
    pub fn check_contextual_identifier(&mut self, node: Node) {
        // Report error only if there are no parse errors in file
        let flags = node_flags(self, node);
        // PERF: U1 (a). Every test below is pure, and the code below does
        // nothing for an ambient or JSDoc node or for a text that is no
        // keyword (`original_keyword_kind == Identifier`). So these cases
        // return here: the flag tests first, then the keyword bit made at
        // parse (`Node::text_is_keyword`), without the diagnostics lookup,
        // `is_identifier_name` and the text load.
        if flags.intersects(NodeFlags::AMBIENT)
            || flags.intersects(NodeFlags::JS_DOC)
            || !node.text_is_keyword(self.ast)
        {
            return;
        }
        if source_file_info(self.ast, self.file).diagnostics.is_empty()
            && !flags.intersects(NodeFlags::AMBIENT)
            && !flags.intersects(NodeFlags::JS_DOC)
            && !is_identifier_name(self.ast, node)
        {
            // strict mode identifiers
            let original_keyword_kind = get_identifier_token(node.text(self.ast));
            if original_keyword_kind == SyntaxKind::Identifier {
                return;
            }
            if (original_keyword_kind as u16) >= (SyntaxKind::FIRST_FUTURE_RESERVED_WORD as u16)
                && (original_keyword_kind as u16) <= (SyntaxKind::LAST_FUTURE_RESERVED_WORD as u16)
            {
                let message = self.get_strict_mode_identifier_message(node);
                self.error_on_node(
                    node,
                    message,
                    args![declaration_name_to_string(self.ast, node)],
                );
            } else if original_keyword_kind == SyntaxKind::AwaitKeyword {
                if is_external_module(self.ast, self.file)
                    && self.is_in_top_level_context_charged(node)
                {
                    self.error_on_node(
                        node,
                        diag::Identifier_expected_0_is_a_reserved_word_at_the_top_level_of_a_module,
                        args![declaration_name_to_string(self.ast, node)],
                    );
                } else if flags.intersects(NodeFlags::AWAIT_CONTEXT) {
                    self.error_on_node(
                        node,
                        diag::Identifier_expected_0_is_a_reserved_word_that_cannot_be_used_here,
                        args![declaration_name_to_string(self.ast, node)],
                    );
                }
            } else if original_keyword_kind == SyntaxKind::YieldKeyword
                && flags.intersects(NodeFlags::YIELD_CONTEXT)
            {
                self.error_on_node(
                    node,
                    diag::Identifier_expected_0_is_a_reserved_word_that_cannot_be_used_here,
                    args![declaration_name_to_string(self.ast, node)],
                );
            }
        }
    }

    // Go: binder/binder.go:1331 checkPrivateIdentifier
    pub fn check_private_identifier(&mut self, node: Node) {
        if node.text(self.ast) == "#constructor" {
            // Report error only if there are no parse errors in file
            if source_file_info(self.ast, self.file).diagnostics.is_empty() {
                self.error_on_node(
                    node,
                    diag::X_constructor_is_a_reserved_word,
                    args![declaration_name_to_string(self.ast, node)],
                );
            }
        }
    }

    // Go: binder/binder.go:1340 getStrictModeIdentifierMessage
    pub fn get_strict_mode_identifier_message(
        &self,
        node: Node,
    ) -> &'static crate::diagnostics::Message {
        // Provide specialized messages to help the user understand why we think they're in
        // strict mode.
        if self.containing_class_charged(node).is_some() {
            return diag::Identifier_expected_0_is_a_reserved_word_in_strict_mode_Class_definitions_are_automatically_in_strict_mode;
        }
        if with_source_file_info(self.ast, self.file, |info| info.external_module_indicator)
            .is_some()
        {
            return diag::Identifier_expected_0_is_a_reserved_word_in_strict_mode_Modules_are_automatically_in_strict_mode;
        }
        diag::Identifier_expected_0_is_a_reserved_word_in_strict_mode
    }
}

impl Binder<'_> {
    /// Go `ast.GetContainingClass(node)` with its walk charged (`work`).
    fn containing_class_charged(&self, node: Node) -> Node {
        let ast = self.ast;
        work::counted(ast, |steps| get_containing_class_counted(ast, node, steps))
    }

    /// Go `ast.IsInTopLevelContext(node)` with its walk charged (`work`).
    fn is_in_top_level_context_charged(&self, node: Node) -> bool {
        let ast = self.ast;
        work::counted(ast, |steps| {
            is_in_top_level_context_counted(ast, node, steps)
        })
    }
}

// Go: binder/binder.go:1353 isUseStrictPrologueDirective
// Should be called only on prologue directives (ast.IsPrologueDirective(node) should be true)
pub fn is_use_strict_prologue_directive(ast: &Ast, source_file: Node, node: Node) -> bool {
    let node_text = get_source_text_of_node_from_source_file(
        ast,
        source_file,
        node.expression(ast),
        false, /*includeTrivia*/
    );
    // Note: the node text must be exactly "use strict" or 'use strict'.  It is not ok for the
    // string to contain unicode escapes (as per ES5).
    node_text == "\"use strict\"" || node_text == "'use strict'"
}

// Go: binder/binder.go:1360 FindUseStrictPrologue
pub fn find_use_strict_prologue(ast: &Ast, source_file: Node, statements: &[Node]) -> Node {
    for &statement in statements {
        if is_prologue_directive(ast, statement) {
            if is_use_strict_prologue_directive(ast, source_file, statement) {
                return statement;
            }
        } else {
            return Node::NIL;
        }
    }
    Node::NIL
}

impl<'a> Binder<'a> {
    // Go: binder/binder.go:1374 checkStrictModeFunctionName
    pub fn check_strict_mode_function_name(&mut self, node: Node) {
        if !node_flags(self, node).intersects(NodeFlags::AMBIENT) {
            // It is a SyntaxError if the identifier eval or arguments appears within a FormalParameterList of a strict mode FunctionDeclaration or FunctionExpression (13.1))
            self.check_strict_mode_eval_or_arguments(node, node.name(self.ast));
        }
    }

    // Go: binder/binder.go:1381 getStrictModeBlockScopeFunctionDeclarationMessage
    pub fn get_strict_mode_block_scope_function_declaration_message(
        &self,
        node: Node,
    ) -> &'static crate::diagnostics::Message {
        // Provide specialized messages to help the user understand why we think they're in strict mode.
        if self.containing_class_charged(node).is_some() {
            return diag::Function_declarations_are_not_allowed_inside_blocks_in_strict_mode_when_targeting_ES5_Class_definitions_are_automatically_in_strict_mode;
        }
        if with_source_file_info(self.ast, self.file, |info| info.external_module_indicator)
            .is_some()
        {
            return diag::Function_declarations_are_not_allowed_inside_blocks_in_strict_mode_when_targeting_ES5_Modules_are_automatically_in_strict_mode;
        }
        diag::Function_declarations_are_not_allowed_inside_blocks_in_strict_mode_when_targeting_ES5
    }

    // Go: binder/binder.go:1392 checkStrictModeBinaryExpression
    // PERF: binderview1. `bin` holds the fields of `node`, which `bind` read
    // once. The operator test goes first: both tests are pure.
    pub fn check_strict_mode_binary_expression(&mut self, node: Node, bin: &BinaryView) {
        let left = bin.left;
        if is_assignment_operator(bin.operator) && is_left_hand_side_expression(self.ast, left) {
            // ECMA 262 (Annex C) The identifier eval or arguments may not appear as the LeftHandSideExpression of an
            // Assignment operator(11.13) or of a PostfixExpression(11.3)
            self.check_strict_mode_eval_or_arguments(node, left);
        }
    }

    // Go: binder/binder.go:1401 checkStrictModeCatchClause
    pub fn check_strict_mode_catch_clause(&mut self, node: Node) {
        // It is a SyntaxError if a TryStatement with a Catch occurs within strict code and the Identifier of the
        // Catch production is eval or arguments
        let variable_declaration = node.variable_declaration(self.ast);
        if variable_declaration.is_some() {
            self.check_strict_mode_eval_or_arguments(node, variable_declaration.name(self.ast));
        }
    }

    // Go: binder/binder.go:1410 checkStrictModeDeleteExpression
    pub fn check_strict_mode_delete_expression(&mut self, node: Node) {
        // Grammar checking
        let expression = node.expression(self.ast);
        if expression.kind(self.ast) == SyntaxKind::Identifier {
            // When a delete operator occurs within strict mode code, a SyntaxError is thrown if its
            // UnaryExpression is a direct reference to a variable, function argument, or function name
            self.error_on_node(
                expression,
                diag::X_delete_cannot_be_called_on_an_identifier_in_strict_mode,
                args![],
            );
        }
    }

    // Go: binder/binder.go:1420 checkStrictModePostfixUnaryExpression
    pub fn check_strict_mode_postfix_unary_expression(&mut self, node: Node) {
        // Grammar checking
        // The identifier eval or arguments may not appear as the LeftHandSideExpression of an
        // Assignment operator(11.13) or of a PostfixExpression(11.3) or as the UnaryExpression
        // operated upon by a Prefix Increment(11.4.4) or a Prefix Decrement(11.4.5) operator.
        self.check_strict_mode_eval_or_arguments(node, node.operand(self.ast));
    }

    // Go: binder/binder.go:1428 checkStrictModePrefixUnaryExpression
    pub fn check_strict_mode_prefix_unary_expression(&mut self, node: Node) {
        // Grammar checking
        let operator = node.operator(self.ast);
        if operator == SyntaxKind::PlusPlusToken || operator == SyntaxKind::MinusMinusToken {
            self.check_strict_mode_eval_or_arguments(node, node.operand(self.ast));
        }
    }

    // Go: binder/binder.go:1436 checkStrictModeWithStatement
    pub fn check_strict_mode_with_statement(&mut self, node: Node) {
        // Grammar checking for withStatement
        self.error_on_first_token(
            node,
            diag::X_with_statements_are_not_allowed_in_strict_mode,
            args![],
        );
    }

    // Go: binder/binder.go:1441 checkStrictModeLabeledStatement
    pub fn check_strict_mode_labeled_statement(&mut self, node: Node) {
        // Grammar checking for labeledStatement
        let statement = node.statement(self.ast);
        if is_declaration_statement(self.ast, statement)
            || is_variable_statement(self.ast, statement)
        {
            self.error_on_first_token(
                node.label(self.ast),
                diag::A_label_is_not_allowed_here,
                args![],
            );
        }
    }
}

// Go: binder/binder.go:1449 isEvalOrArgumentsIdentifier
// PERF: U1 (a). Compares name ids (`Node::text_is`), with no text load.
// PERF: binderview1. A published identifier reads its name once for both
// compares (`frozen_store_text_name`).
pub fn is_eval_or_arguments_identifier(ast: &Ast, node: Node) -> bool {
    if is_identifier(ast, node) {
        return match frozen_store_text_name(ast, node) {
            Some(name) => name == Name::EVAL || name == Name::ARGUMENTS,
            None => node.text_is(ast, &Name::EVAL) || node.text_is(ast, &Name::ARGUMENTS),
        };
    }
    false
}

impl<'a> Binder<'a> {
    // Go: binder/binder.go:1457 checkStrictModeEvalOrArguments
    pub fn check_strict_mode_eval_or_arguments(&mut self, context_node: Node, name: Node) {
        if name.is_some() && is_eval_or_arguments_identifier(self.ast, name) {
            // We check first if the name is inside class declaration or class expression; if so give explicit message
            // otherwise report generic error message.
            let message = self.get_strict_mode_eval_or_arguments_message(context_node);
            self.error_on_node(name, message, args![name.text(self.ast)]);
        }
    }

    // Go: binder/binder.go:1465 getStrictModeEvalOrArgumentsMessage
    pub fn get_strict_mode_eval_or_arguments_message(
        &self,
        node: Node,
    ) -> &'static crate::diagnostics::Message {
        // Provide specialized messages to help the user understand why we think they're in strict mode
        if self.containing_class_charged(node).is_some() {
            return diag::Code_contained_in_a_class_is_evaluated_in_JavaScript_s_strict_mode_which_does_not_allow_this_use_of_0_For_more_information_see_https_Colon_Slash_Slashdeveloper_mozilla_org_Slashen_US_Slashdocs_SlashWeb_SlashJavaScript_SlashReference_SlashStrict_mode;
        }
        if with_source_file_info(self.ast, self.file, |info| info.external_module_indicator)
            .is_some()
        {
            return diag::Invalid_use_of_0_Modules_are_automatically_in_strict_mode;
        }
        diag::Invalid_use_of_0_in_strict_mode
    }
}
