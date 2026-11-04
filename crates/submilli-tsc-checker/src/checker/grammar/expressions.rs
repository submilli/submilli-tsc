//! Grammar of expressions, literals, arrow functions, computed names and object
//! literals, with the error helpers of the grammar checks.

use crate::diagnostics::Message;
use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:19 grammarErrorOnFirstToken
    pub fn grammar_error_on_first_token(
        &mut self,
        node: Node,
        message: &'static Message,
        args: Vec<String>,
    ) -> bool {
        let source_file = get_source_file_of_node(self.ast, node);
        if !self.has_parse_diagnostics(source_file) {
            let span = get_range_of_token_at_position(self.ast, source_file, node.pos(self.ast));
            self.add_diagnostic(new_diagnostic(source_file, span, message, args));
            return true;
        }
        false
    }

    // Go: checker/grammarchecks.go:29 grammarErrorAtPos
    pub fn grammar_error_at_pos(
        &mut self,
        node_for_source_file: Node,
        start: i32,
        length: i32,
        message: &'static Message,
        args: Vec<String>,
    ) -> bool {
        let source_file = get_source_file_of_node(self.ast, node_for_source_file);
        if !self.has_parse_diagnostics(source_file) {
            self.add_diagnostic(new_diagnostic(
                source_file,
                TextRange::new(start, start + length),
                message,
                args,
            ));
            return true;
        }
        false
    }

    // Go: checker/grammarchecks.go:38 grammarErrorOnNode
    pub fn grammar_error_on_node(
        &mut self,
        node: Node,
        message: &'static Message,
        args: Vec<String>,
    ) -> bool {
        let source_file = get_source_file_of_node(self.ast, node);
        if !self.has_parse_diagnostics(source_file) {
            self.error(node, message, args);
            return true;
        }
        false
    }
    // Go: checker/grammarchecks.go:69 checkGrammarRegularExpressionLiteral
    // PORT: Go caches the scanner in `c.regExpScanner`; that field is not part
    // of the Rust `Checker` (see `checker/state.rs`), so a fresh scanner is used here.
    // The scanner is reset to the same state either way. The Go error callback
    // adds diagnostics while scanning. Rust callbacks are `'static` and cannot
    // reach the checker, so the callback records each report in order and the
    // same `lastError` logic runs on the recorded reports after the scan. No
    // other diagnostic is added during the scan, so the order is the same.
    // Since #4825 Go `lastError` is the stored diagnostic that `addDiagnostic`
    // returns, and a spelling suggestion goes on that stored diagnostic.
    pub fn check_grammar_regular_expression_literal(&mut self, node: Node) -> bool {
        let source_file = get_source_file_of_node(self.ast, node);
        if !self.has_parse_diagnostics(source_file) {
            let reports: Rc<RefCell<Vec<(&'static Message, i32, i32, Vec<String>)>>> =
                Rc::new(RefCell::new(Vec::new()));
            let text = source_file_text(self.ast, source_file);
            let mut reg_exp_scanner = crate::frontend::scanner::new_scanner(&self.ast.names);
            let sink = reports.clone();
            reg_exp_scanner.set_on_error(Some(Box::new(
                move |message: &'static Message, start: i32, length: i32, args: Vec<String>| {
                    sink.borrow_mut().push((message, start, length, args));
                },
            )));
            reg_exp_scanner.set_text(&text);
            reg_exp_scanner.reset_token_state(node.pos(self.ast));
            reg_exp_scanner.scan();
            let token_is_regular_expression_literal =
                reg_exp_scanner.re_scan_slash_token(true) == SyntaxKind::RegularExpressionLiteral;
            reg_exp_scanner.set_text("");
            reg_exp_scanner.set_on_error(None);
            debug_assert!(token_is_regular_expression_literal);

            // Replay of the Go `SetOnError` callback. `last_error` is Go
            // `lastError`: its position, its length, and the stored diagnostic
            // (`None` when `addDiagnostic` discarded it).
            let mut last_error: Option<(i32, i32, Option<&mut Diagnostic>)> = None;
            for (message, start, length, args) in reports.take() {
                let matches_last = last_error
                    .as_ref()
                    .is_some_and(|&(pos, len, _)| start == pos && length == len);
                if message.category() == crate::diagnostics::Category::Message && matches_last {
                    // For providing spelling suggestions.
                    let err = new_diagnostic(
                        Node::NIL,
                        TextRange::new(start, start + length),
                        message,
                        args,
                    );
                    if let Some((_, _, Some(stored))) = &mut last_error {
                        stored.add_related_info(Some(err));
                    }
                } else if last_error.as_ref().is_none_or(|&(pos, _, _)| start != pos) {
                    let diagnostic = new_diagnostic(
                        source_file,
                        TextRange::new(start, start + length),
                        message,
                        args,
                    );
                    // Go (#4825): `lastError = c.addDiagnostic(lastError)`.
                    last_error = Some((start, length, self.add_diagnostic(diagnostic)));
                }
            }
            return last_error.is_some();
        }
        false
    }

    // Go: checker/grammarchecks.go:100 checkGrammarPrivateIdentifierExpression
    pub fn check_grammar_private_identifier_expression(&mut self, priv_id: Node) -> bool {
        let priv_id_as_node = priv_id;
        if get_containing_class(self.ast, priv_id).is_nil() {
            return self.grammar_error_on_node(
                priv_id,
                diag::Private_identifiers_are_not_allowed_outside_class_bodies,
                args![],
            );
        }

        if !is_for_in_statement(self.ast, priv_id.parent(self.ast)) {
            if !is_expression_node(self.ast, priv_id_as_node) {
                return self.grammar_error_on_node(
                    priv_id_as_node,
                    diag::Private_identifiers_are_only_allowed_in_class_bodies_and_may_only_be_used_as_part_of_a_class_member_declaration_property_access_or_on_the_left_hand_side_of_an_in_expression,
                    args![],
                );
            }

            let is_in_operation = is_binary_expression(self.ast, priv_id.parent(self.ast))
                && priv_id
                    .parent(self.ast)
                    .operator_token(self.ast)
                    .kind(self.ast)
                    == SyntaxKind::InKeyword;
            if self
                .get_symbol_for_private_identifier_expression(priv_id_as_node)
                .is_nil()
                && !is_in_operation
            {
                return self.grammar_error_on_node(
                    priv_id_as_node,
                    diag::Cannot_find_name_0,
                    args![priv_id.text(self.ast)],
                );
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:772 checkGrammarArrowFunction
    pub fn check_grammar_arrow_function(&mut self, node: Node, file: Node) -> bool {
        if !is_arrow_function(self.ast, node) {
            return false;
        }

        let type_parameters = node.type_parameter_list(self.ast);
        if type_parameters.is_some() {
            let type_param_nodes = type_parameters.nodes(self.ast);
            let has_constraint = type_param_nodes.len() > 0
                && type_param_nodes.get(0).constraint(self.ast).is_some();
            if !(type_param_nodes.len() > 1
                || type_parameters.has_trailing_comma(self.ast)
                || has_constraint)
            {
                if has_extension_in(source_file_file_name(self.ast, file), &[".mts", ".cts"]) {
                    // TODO(danielr): should we return early here?
                    self.grammar_error_on_node(
                        type_param_nodes.get(0),
                        diag::This_syntax_is_reserved_in_files_with_the_mts_or_cts_extension_Add_a_trailing_comma_or_explicit_constraint,
                        args![],
                    );
                }
            }
        }

        let equals_greater_than_token = node.equals_greater_than_token(self.ast);
        let arrow_full_text = &source_file_text(self.ast, file)[equals_greater_than_token
            .pos(self.ast) as usize
            ..equals_greater_than_token.end(self.ast) as usize];
        arrow_full_text.chars().any(is_line_break)
            && self.grammar_error_on_node(
                equals_greater_than_token,
                diag::Line_terminator_not_permitted_before_arrow,
                args![],
            )
    }
}

/// Go's `seen := make(map[string]DeclarationMeaning)` of
/// `checkGrammarObjectLiteralExpression`, keyed by the interned name
/// (`get_effective_property_name_key`). The first 8 names stay inline and
/// are found by id, as Go's small map holds up to 8 keys without a table.
/// The ninth name moves them all to the hash map.
// PERF: parentname1. The map had `Cow<str>` keys, hashed byte by byte, and
// a new table that grew from empty for each object literal (checkline1).
#[derive(Default)]
struct SeenPropertyNames {
    small: SmallVec<[(Name, DeclarationMeaning); 8]>,
    /// Empty until the ninth name; then it holds every name.
    map: FxHashMap<Name, DeclarationMeaning>,
}

impl SeenPropertyNames {
    /// Go `seen[name]`: the empty meaning for a name not seen.
    fn get(&self, name: &Name) -> DeclarationMeaning {
        if self.map.is_empty() {
            self.small
                .iter()
                .find(|(n, _)| n == name)
                .map_or_else(DeclarationMeaning::default, |&(_, m)| m)
        } else {
            self.map.get(name).copied().unwrap_or_default()
        }
    }

    /// Go `seen[name] = meaning`.
    fn set(&mut self, name: Name, meaning: DeclarationMeaning) {
        if !self.map.is_empty() {
            self.map.insert(name, meaning);
        } else if let Some(slot) = self.small.iter_mut().find(|(n, _)| *n == name) {
            slot.1 = meaning;
        } else if self.small.len() < self.small.inline_size() {
            self.small.push((name, meaning));
        } else {
            self.map.extend(self.small.drain(..));
            self.map.insert(name, meaning);
        }
    }
}

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:998 checkGrammarObjectLiteralExpression
    pub fn check_grammar_object_literal_expression(
        &mut self,
        node: Node,
        in_destructuring: bool,
    ) -> bool {
        let mut seen = SeenPropertyNames::default();

        // PORT: Go reads `node.Properties.Nodes` with a nil check; `properties()`
        // is empty for a nil list.
        let properties = node.properties(self.ast);
        for prop in properties {
            // PERF: deferbody1. Go reads `prop.Kind` as a field in each test;
            // here it is read once.
            let prop_kind = prop.kind(self.ast);
            if prop_kind == SyntaxKind::SpreadAssignment {
                let spread_expression = prop.expression(self.ast);
                if in_destructuring {
                    // a rest property cannot be destructured any further
                    let expression = skip_parentheses(self.ast, spread_expression);
                    if is_array_literal_expression(self.ast, expression)
                        || is_object_literal_expression(self.ast, expression)
                    {
                        return self.grammar_error_on_node(
                            spread_expression,
                            diag::A_rest_element_cannot_contain_a_binding_pattern,
                            args![],
                        );
                    }
                }
                continue;
            }
            let name = prop.name(self.ast);
            if name.kind(self.ast) == SyntaxKind::ComputedPropertyName {
                // If the name is not a ComputedPropertyName, the grammar checking will skip it
                self.check_grammar_computed_property_name(name);
            }

            if prop_kind == SyntaxKind::ShorthandPropertyAssignment && !in_destructuring {
                let object_assignment_initializer = prop.object_assignment_initializer(self.ast);
                if object_assignment_initializer.is_some() {
                    // having objectAssignmentInitializer is only valid in an ObjectAssignmentPattern.
                    // Outside of destructuring, it is a syntax error.

                    // Try to grab the last node prior to the initializer,
                    // then error on the first token following (which should be the `=` token).
                    let mut last_node_before_initializer = Node::NIL;
                    prop.for_each_child(self.ast, &mut |child: Node| -> bool {
                        if child != object_assignment_initializer {
                            last_node_before_initializer = child;
                            return false;
                        }
                        true
                    });

                    self.grammar_error_on_first_token(
                        last_node_before_initializer,
                        diag::Did_you_mean_to_use_a_Colon_An_can_only_follow_a_property_name_when_the_containing_object_literal_is_part_of_a_destructuring_pattern,
                        args![],
                    );
                }
            }

            if name.kind(self.ast) == SyntaxKind::PrivateIdentifier {
                self.grammar_error_on_node(
                    name,
                    diag::Private_identifiers_are_not_allowed_outside_class_bodies,
                    args![],
                );
            }

            // Modifiers are never allowed on properties except for 'async' on a method declaration
            // PERF: deferbody1. A published store node with no modifier bits
            // has no modifier list, so its node data is not read for the
            // list. `check_grammar_modifiers` (`modifiers.rs`) gives the
            // reason: each of Go's parser sites makes a list with one or more
            // nodes, and each modifier and decorator kind has a flag. The
            // fast path relies on that in every build; the debug_assert only
            // checks it in debug builds (as there).
            let modifiers =
                if frozen_store_modifier_flags(self.ast, prop) == Some(ModifierFlags::NONE) {
                    debug_assert!(
                        prop.modifiers(self.ast).is_nil(),
                        "modifier bits without a list"
                    );
                    NodeSlice::default()
                } else {
                    prop.modifier_nodes(self.ast)
                };
            if modifiers.len() != 0 {
                if can_have_modifiers(self.ast, prop) {
                    for m in modifiers.iter() {
                        if is_modifier(self.ast, m)
                            && (m.kind(self.ast) != SyntaxKind::AsyncKeyword
                                || prop_kind != SyntaxKind::MethodDeclaration)
                        {
                            self.grammar_error_on_node(
                                m,
                                diag::X_0_modifier_cannot_be_used_here,
                                args![get_text_of_node(self.ast, m)],
                            );
                        }
                    }
                } else if can_have_illegal_modifiers(self.ast, prop) {
                    for m in modifiers.iter() {
                        if is_modifier(self.ast, m) {
                            self.grammar_error_on_node(
                                m,
                                diag::X_0_modifier_cannot_be_used_here,
                                args![get_text_of_node(self.ast, m)],
                            );
                        }
                    }
                }
            }

            // ECMA-262 11.1.5 Object Initializer
            // If previous is not undefined then throw a SyntaxError exception if any of the following conditions are true
            // a.This production is contained in strict code and IsDataDescriptor(previous) is true and
            // IsDataDescriptor(propId.descriptor) is true.
            //    b.IsDataDescriptor(previous) is true and IsAccessorDescriptor(propId.descriptor) is true.
            //    c.IsAccessorDescriptor(previous) is true and IsDataDescriptor(propId.descriptor) is true.
            //    d.IsAccessorDescriptor(previous) is true and IsAccessorDescriptor(propId.descriptor) is true
            // and either both previous and propId.descriptor have[[Get]] fields or both previous and propId.descriptor have[[Set]] fields
            let current_kind: DeclarationMeaning;
            match prop_kind {
                SyntaxKind::ShorthandPropertyAssignment | SyntaxKind::PropertyAssignment => {
                    // PORT: Go reads `NamedMemberBase.PostfixToken` from the concrete
                    // node; `postfix_token()` (Go `Node.PostfixToken()`) reads the same
                    // field for both kinds. Go also calls `prop.ClassLikeData()` and
                    // drops the result; that call has no effect and is omitted.
                    let postfix_token = prop.postfix_token(self.ast);

                    // Grammar checking for computedPropertyName and shorthandPropertyAssignment
                    self.check_grammar_for_invalid_exclamation_token(
                        postfix_token,
                        diag::A_definite_assignment_assertion_is_not_permitted_in_this_context,
                    );
                    self.check_grammar_for_invalid_question_mark(
                        postfix_token,
                        diag::An_object_member_cannot_be_declared_optional,
                    );

                    if name.kind(self.ast) == SyntaxKind::NumericLiteral {
                        self.check_grammar_numeric_literal(name);
                    }

                    if name.kind(self.ast) == SyntaxKind::BigIntLiteral {
                        self.add_error_or_suggestion(
                            true,
                            create_diagnostic_for_node(
                                self.ast,
                                name,
                                diag::A_bigint_literal_cannot_be_used_as_a_property_name,
                                args![],
                            ),
                        );
                    }

                    current_kind = DeclarationMeaning::PROPERTY_ASSIGNMENT;
                }
                SyntaxKind::MethodDeclaration => {
                    current_kind = DeclarationMeaning::METHOD;
                }
                SyntaxKind::GetAccessor => {
                    current_kind = DeclarationMeaning::GET_ACCESSOR;
                }
                SyntaxKind::SetAccessor => {
                    current_kind = DeclarationMeaning::SET_ACCESSOR;
                }
                kind => panic!("Unexpected node kind {:?}", kind),
            }

            if !in_destructuring {
                let Some(effective_name) = self.get_effective_property_name_key(name) else {
                    continue;
                };

                let existing_kind = seen.get(&effective_name);
                if existing_kind.is_empty() {
                    seen.set(effective_name, current_kind);
                } else if current_kind.intersects(DeclarationMeaning::METHOD)
                    && existing_kind.intersects(DeclarationMeaning::METHOD)
                {
                    self.grammar_error_on_node(
                        name,
                        diag::Duplicate_identifier_0,
                        args![get_text_of_node(self.ast, name)],
                    );
                } else if current_kind.intersects(DeclarationMeaning::PROPERTY_ASSIGNMENT)
                    && existing_kind.intersects(DeclarationMeaning::PROPERTY_ASSIGNMENT)
                {
                    self.grammar_error_on_node(
                        name,
                        diag::An_object_literal_cannot_have_multiple_properties_with_the_same_name,
                        args![get_text_of_node(self.ast, name)],
                    );
                } else if current_kind.intersects(DeclarationMeaning::GET_OR_SET_ACCESSOR)
                    && existing_kind.intersects(DeclarationMeaning::GET_OR_SET_ACCESSOR)
                {
                    if existing_kind != DeclarationMeaning::GET_OR_SET_ACCESSOR
                        && current_kind != existing_kind
                    {
                        seen.set(effective_name, current_kind | existing_kind);
                    } else {
                        return self.grammar_error_on_node(
                            name,
                            diag::An_object_literal_cannot_have_multiple_get_Slashset_accessors_with_the_same_name,
                            args![],
                        );
                    }
                } else {
                    return self.grammar_error_on_node(
                        name,
                        diag::An_object_literal_cannot_have_property_and_accessor_with_the_same_name,
                        args![],
                    );
                }
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:1658 checkGrammarAwaitOrAwaitUsing
    pub fn check_grammar_await_or_await_using(&mut self, node: Node) -> bool {
        // Grammar checking
        let mut has_error = false;
        let container = get_containing_function_or_class_static_block(self.ast, node);
        if container.is_some() && is_class_static_block_declaration(self.ast, container) {
            // NOTE: We report this regardless as to whether there are parse diagnostics.
            let message = if is_await_expression(self.ast, node) {
                diag::X_await_expression_cannot_be_used_inside_a_class_static_block
            } else {
                diag::X_await_using_statements_cannot_be_used_inside_a_class_static_block
            };
            self.error(node, message, args![]);
            has_error = true;
        } else if !node.flags(self.ast).intersects(NodeFlags::AWAIT_CONTEXT) {
            if is_in_top_level_context(self.ast, node) {
                let source_file = get_source_file_of_node(self.ast, node);
                if !self.has_parse_diagnostics(source_file) {
                    if !is_external_module(self.ast, source_file) {
                        let span = get_range_of_token_at_position(
                            self.ast,
                            source_file,
                            node.pos(self.ast),
                        );
                        let message = if is_await_expression(self.ast, node) {
                            diag::X_await_expressions_are_only_allowed_at_the_top_level_of_a_file_when_that_file_is_a_module_but_this_file_has_no_imports_or_exports_Consider_adding_an_empty_export_to_make_this_file_a_module
                        } else {
                            diag::X_await_using_statements_are_only_allowed_at_the_top_level_of_a_file_when_that_file_is_a_module_but_this_file_has_no_imports_or_exports_Consider_adding_an_empty_export_to_make_this_file_a_module
                        };
                        let diagnostic = new_diagnostic(source_file, span, message, args![]);
                        self.add_diagnostic(diagnostic);
                        has_error = true;
                    }
                }
            } else {
                // use of 'await' in non-async function
                let source_file = get_source_file_of_node(self.ast, node);
                if !self.has_parse_diagnostics(source_file) {
                    let span =
                        get_range_of_token_at_position(self.ast, source_file, node.pos(self.ast));
                    let message = if is_await_expression(self.ast, node) {
                        diag::X_await_expressions_are_only_allowed_within_async_functions_and_at_the_top_levels_of_modules
                    } else {
                        diag::X_await_using_statements_are_only_allowed_within_async_functions_and_at_the_top_levels_of_modules
                    };
                    let mut diagnostic = new_diagnostic(source_file, span, message, args![]);
                    if container.is_some()
                        && container.kind(self.ast) != SyntaxKind::Constructor
                        && !has_async_modifier(self.ast, container)
                    {
                        let related_info = new_diagnostic_for_node(
                            self.ast,
                            container,
                            diag::Did_you_mean_to_mark_this_function_as_async,
                            args![],
                        );
                        diagnostic.add_related_info(Some(related_info));
                    }
                    self.add_diagnostic(diagnostic);
                    has_error = true;
                }
            }
        }

        if is_await_expression(self.ast, node)
            && self.is_in_parameter_initializer_before_containing_function(node)
        {
            // NOTE: We report this regardless as to whether there are parse diagnostics.
            self.error(
                node,
                diag::X_await_expressions_cannot_be_used_in_a_parameter_initializer,
                args![],
            );
            has_error = true;
        }

        has_error
    }

    // Go: checker/grammarchecks.go:1759 checkGrammarYieldExpression
    pub fn check_grammar_yield_expression(&mut self, node: Node) -> bool {
        let mut has_error = false;
        if !node.flags(self.ast).intersects(NodeFlags::YIELD_CONTEXT) {
            self.grammar_error_on_first_token(
                node,
                diag::A_yield_expression_is_only_allowed_in_a_generator_body,
                args![],
            );
            has_error = true;
        }
        if self.is_in_parameter_initializer_before_containing_function(node) {
            self.error(
                node,
                diag::X_yield_expressions_cannot_be_used_in_a_parameter_initializer,
                args![],
            );
            has_error = true;
        }
        has_error
    }

    // Go: checker/grammarchecks.go:1813 checkGrammarMetaProperty
    pub fn check_grammar_meta_property(&mut self, node: Node) -> bool {
        let node_name = node.name(self.ast);
        let name_text = node_name.text(self.ast).to_string();

        match node.keyword_token(self.ast) {
            SyntaxKind::NewKeyword => {
                if name_text != "target" {
                    return self.grammar_error_on_node(
                        node_name,
                        diag::X_0_is_not_a_valid_meta_property_for_keyword_1_Did_you_mean_2,
                        args![
                            name_text,
                            token_to_string(node.keyword_token(self.ast)),
                            "target"
                        ],
                    );
                }
            }
            SyntaxKind::ImportKeyword => {
                if name_text != "meta" {
                    let is_callee = is_call_expression(self.ast, node.parent(self.ast))
                        && node.parent(self.ast).expression(self.ast) == node;
                    // ts#63915, Go N' grammarchecks.go:1825: `defer` and `source`
                    if is_import_phase_meta_property(self.ast, node) {
                        if !is_callee {
                            return self.grammar_error_at_pos(
                                node,
                                node.end(self.ast),
                                0,
                                diag::X_0_expected,
                                args!["("],
                            );
                        }
                    } else {
                        if is_callee {
                            return self.grammar_error_on_node(
                                node_name,
                                diag::X_0_is_not_a_valid_meta_property_for_keyword_import_Did_you_mean_meta_defer_or_source,
                                args![name_text],
                            );
                        }
                        return self.grammar_error_on_node(
                            node_name,
                            diag::X_0_is_not_a_valid_meta_property_for_keyword_1_Did_you_mean_2,
                            args![
                                name_text,
                                token_to_string(node.keyword_token(self.ast)),
                                "meta"
                            ],
                        );
                    }
                }
            }
            _ => {}
        }

        false
    }

    // Go: checker/grammarchecks.go:2059 checkGrammarNumericLiteral
    pub fn check_grammar_numeric_literal(&mut self, node: Node) {
        let node_text = get_text_of_node(self.ast, node);

        // Realism (size) checking
        // We should test against `getTextOfNode(node)` rather than `node.text`, because `node.text` for large numeric literals can contain "."
        // e.g. `node.text` for numeric literal `1100000000000000000000` is `1.1e21`.
        let is_fractional = node_text.contains('.');
        let is_scientific = node
            .token_flags(self.ast)
            .intersects(TokenFlags::SCIENTIFIC);

        // Scientific notation (e.g. 2e54 and 1e00000000010) can't be converted to bigint
        // Fractional numbers (e.g. 9000000000000000.001) are inherently imprecise anyway
        if is_fractional || is_scientific {
            return;
        }

        // Here `node` is guaranteed to be a numeric literal representing an integer.
        // We need to judge whether the integer `node` represents is <= 2 ** 53 - 1, which can be accomplished by comparing to `value` defined below because:
        // 1) when `node` represents an integer <= 2 ** 53 - 1, `node.text` is its exact string representation and thus `value` precisely represents the integer.
        // 2) otherwise, although `node.text` may be imprecise string representation, its mathematical value and consequently `value` cannot be less than 2 ** 53,
        //    thus the result of the predicate won't be affected.
        let value = crate::jsnum::from_string(&node.text(self.ast));
        if value <= crate::jsnum::MAX_SAFE_INTEGER {
            return;
        }

        self.add_error_or_suggestion(
            false,
            create_diagnostic_for_node(self.ast,
                node,
                diag::Numeric_literals_with_absolute_values_equal_to_2_53_or_greater_are_too_large_to_be_represented_accurately_as_integers,
                args![],
            ),
        );
    }
}
