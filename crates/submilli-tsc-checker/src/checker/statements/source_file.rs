//! `check_source_file`, the dispatch of statements, deferred nodes and JSDoc
//! comments.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:2263 checkSourceFile
    // PORT: Go's context and its cancellation checks went with the threads
    // (DEL-006): a check is never canceled.
    pub fn check_source_file(&mut self, source_file: Node, check_unused: bool) {
        if !self.source_file_links.get(source_file).type_checked {
            // Grammar checking
            self.check_grammar_source_file(source_file);
            self.renamed_binding_elements_in_types = Vec::new();
            self.check_source_elements(source_file.statements(self.ast));
            self.check_deferred_nodes(source_file);
            if is_external_module(self.ast, source_file) {
                self.check_external_module_exports(source_file);
                self.register_for_unused_identifiers_check(source_file);
            }
            if !with_source_file_info(self.ast, source_file, |info| info.is_declaration_file) {
                self.check_unused_renamed_binding_elements();
            }
            self.produce_deferred_diagnostics();
            // SUBMILLI INTERVENTION (D-924): the strict check's sites of the
            // members the unions of subtype reduction made while the file
            // was checked dropped, each at its union (reported at the
            // operand that gave it), and of an evolving array's writes its
            // final type dropped, at the reads whose type it is
            // (`profile::absorbed`); Go: checker/checker.go:checkSourceFile.
            self.strict_check_absorbed(source_file);
            // SUBMILLI INTERVENTION (D-907): the strict check's sites that a
            // hook could not decide while a resolution was in progress are
            // checked again (`profile::relations`); Go: checker/checker.go:checkSourceFile.
            self.check_deferred_sites();
            // SUBMILLI INTERVENTION (D-2012): the uses of what the program
            // read of an empty array, where no site relates it to a written
            // type, are checked past every site (`profile::empty_uses`);
            // Go: checker/checker.go:checkSourceFile.
            self.strict_check_uses_of_empties(source_file);
            self.reported_unreachable_nodes.clear();
            self.source_file_links.get(source_file).type_checked = true;
        }
        if check_unused && !self.source_file_links.get(source_file).unused_checked {
            // The unused identifiers check relies on a full type check having first been performed
            if !with_source_file_info(self.ast, source_file, |info| info.is_declaration_file) {
                let identifier_check_nodes = self
                    .source_file_links
                    .get(source_file)
                    .identifier_check_nodes
                    .clone();
                self.check_unused_identifiers(&identifier_check_nodes);
            }
            self.source_file_links.get(source_file).unused_checked = true;
        }
    }

    // Go: checker/checker.go:2299 checkSourceElements
    // PERF: takes the nodes by value (a `NodeSlice` of program data, or
    // copied ids), so callers do not copy a node list into a `Vec` first.
    pub fn check_source_elements(&mut self, nodes: impl IntoIterator<Item = Node>) {
        for node in nodes {
            self.check_source_element(node);
        }
    }

    // Go: checker/checker.go:2308 checkSourceElement
    pub fn check_source_element(&mut self, node: Node) -> bool {
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return false;
        }
        if node.is_some() {
            let save_current_node = self.current_node;
            let save_within_unreachable_code = self.within_unreachable_code;
            self.current_node = node;
            self.instantiation_count = 0;
            self.check_source_element_worker(node);
            self.current_node = save_current_node;
            self.within_unreachable_code = save_within_unreachable_code;
        }
        false
    }

    /// The JSDoc part of Go `checkSourceElementWorker`.
    // Out of line: its iterators would sit in the frame of the worker, which
    // recurses over the source (I-010).
    #[inline(never)]
    fn check_source_element_js_doc(&mut self, node: Node) {
        for jsdoc in node.eager_js_doc(self.ast, Node::NIL) {
            self.check_js_doc_comments(jsdoc);
            let tags = jsdoc.tags(self.ast);
            if !tags.is_nil() {
                for tag in tags.nodes(self.ast) {
                    self.check_js_doc_comments(tag);
                }
            }
        }
    }

    // Go: checker/checker.go:2321 checkSourceElementWorker
    pub fn check_source_element_worker(&mut self, node: Node) {
        self.check_source_element_js_doc(node);

        // PERF: chkport1 item 9. Go reads `node.Kind` as a plain field; here
        // it is an AST store read, so it is read once for the unreachable
        // test and the switch.
        let kind = node.kind(self.ast);
        if !self.within_unreachable_code
            && self.compiler_options.allow_unreachable_code != Tristate::True
        {
            if self.check_source_element_unreachable(node, kind) {
                self.within_unreachable_code = true;
            }
        }

        match kind {
            SyntaxKind::TypeParameter => self.check_type_parameter(node),
            SyntaxKind::Parameter => self.check_parameter(node),
            SyntaxKind::PropertyDeclaration => self.check_property_declaration(node),
            SyntaxKind::PropertySignature => self.check_property_signature(node),
            SyntaxKind::ConstructorType
            | SyntaxKind::FunctionType
            | SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature
            | SyntaxKind::IndexSignature => self.check_signature_declaration(node),
            SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature => {
                self.check_method_declaration(node)
            }
            SyntaxKind::ClassStaticBlockDeclaration => {
                self.check_class_static_block_declaration(node)
            }
            SyntaxKind::Constructor => self.check_constructor_declaration(node),
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                self.check_accessor_declaration(node)
            }
            SyntaxKind::TypeReference => {
                self.check_type_reference_node(node);
            }
            SyntaxKind::TypePredicate => {
                self.check_type_predicate(node);
            }
            SyntaxKind::TypeQuery => {
                self.check_type_query(node);
            }
            SyntaxKind::TypeLiteral => {
                self.check_type_literal(node);
            }
            SyntaxKind::ArrayType => {
                self.check_array_type(node);
            }
            SyntaxKind::TupleType => {
                self.check_tuple_type(node);
            }
            SyntaxKind::UnionType | SyntaxKind::IntersectionType => {
                self.check_union_or_intersection_type(node);
            }
            SyntaxKind::ParenthesizedType | SyntaxKind::OptionalType | SyntaxKind::RestType => {
                node.for_each_child(self.ast, &mut |child: Node| {
                    self.check_source_element(child)
                });
            }
            SyntaxKind::ThisType => {
                self.check_this_type(node);
            }
            SyntaxKind::TypeOperator => {
                self.check_type_operator(node);
            }
            SyntaxKind::ConditionalType => {
                self.check_conditional_type(node);
            }
            SyntaxKind::InferType => {
                self.check_infer_type(node);
            }
            SyntaxKind::TemplateLiteralType => {
                self.check_template_literal_type(node);
            }
            SyntaxKind::ImportType => {
                self.check_import_type(node);
            }
            SyntaxKind::NamedTupleMember => {
                self.check_named_tuple_member(node);
            }
            SyntaxKind::IndexedAccessType => {
                self.check_indexed_access_type(node);
            }
            SyntaxKind::MappedType => {
                self.check_mapped_type(node);
            }
            SyntaxKind::FunctionDeclaration => {
                self.check_function_declaration(node);
            }
            SyntaxKind::Block | SyntaxKind::ModuleBlock => {
                self.check_block(node);
            }
            SyntaxKind::VariableStatement => {
                self.check_variable_statement(node);
            }
            SyntaxKind::ExpressionStatement => {
                self.check_expression_statement(node);
            }
            SyntaxKind::IfStatement => {
                self.check_if_statement(node);
            }
            SyntaxKind::DoStatement => {
                self.check_do_statement(node);
            }
            SyntaxKind::WhileStatement => {
                self.check_while_statement(node);
            }
            SyntaxKind::ForStatement => {
                self.check_for_statement(node);
            }
            SyntaxKind::ForInStatement => {
                self.check_for_in_statement(node);
            }
            SyntaxKind::ForOfStatement => {
                self.check_for_of_statement(node);
            }
            SyntaxKind::ContinueStatement | SyntaxKind::BreakStatement => {
                self.check_break_or_continue_statement(node);
            }
            SyntaxKind::ReturnStatement => {
                self.check_return_statement(node);
            }
            SyntaxKind::WithStatement => {
                self.check_with_statement(node);
            }
            SyntaxKind::SwitchStatement => {
                self.check_switch_statement(node);
            }
            SyntaxKind::LabeledStatement => {
                self.check_labeled_statement(node);
            }
            SyntaxKind::ThrowStatement => {
                self.check_throw_statement(node);
            }
            SyntaxKind::TryStatement => {
                self.check_try_statement(node);
            }
            SyntaxKind::VariableDeclaration => {
                self.check_variable_declaration(node);
            }
            SyntaxKind::BindingElement => {
                self.check_binding_element(node);
            }
            SyntaxKind::ClassDeclaration => {
                self.check_class_declaration(node);
            }
            SyntaxKind::InterfaceDeclaration => {
                self.check_interface_declaration(node);
            }
            SyntaxKind::TypeAliasDeclaration => {
                self.check_type_alias_declaration(node);
            }
            SyntaxKind::EnumDeclaration => {
                self.check_enum_declaration(node);
            }
            SyntaxKind::EnumMember => {
                self.check_enum_member(node);
            }
            SyntaxKind::ModuleDeclaration => {
                self.check_module_declaration(node);
            }
            SyntaxKind::ImportDeclaration => {
                self.check_import_declaration(node);
            }
            SyntaxKind::ImportEqualsDeclaration => {
                self.check_import_equals_declaration(node);
            }
            SyntaxKind::ExportDeclaration => {
                self.check_export_declaration(node);
            }
            SyntaxKind::ExportAssignment => {
                self.check_export_assignment(node);
            }
            SyntaxKind::EmptyStatement => {
                self.check_grammar_statement_in_ambient_context(node);
            }
            SyntaxKind::DebuggerStatement => {
                self.check_grammar_statement_in_ambient_context(node);
            }
            SyntaxKind::JsDocNonNullableType
            | SyntaxKind::JsDocNullableType
            | SyntaxKind::JsDocAllType
            | SyntaxKind::JsDocTypeLiteral => {
                self.check_js_doc_type(node);
            }
            _ => {}
        }
    }

    // Go: checker/checker.go:2459 checkSourceElementUnreachable
    // PERF: chkport1 item 9. `kind` is `node.Kind`, read once by the caller
    // (`is_potentially_executable_kind`). The reported set is empty in most
    // programs, so its hash lookup is skipped while it is empty.
    pub fn check_source_element_unreachable(&mut self, node: Node, kind: SyntaxKind) -> bool {
        if !is_potentially_executable_kind(self.ast, node, kind) {
            return false;
        }

        if !self.reported_unreachable_nodes.is_empty()
            && self.reported_unreachable_nodes.contains(&node)
        {
            return true;
        }

        if !self.is_source_element_unreachable(node) {
            return false;
        }

        self.reported_unreachable_nodes.insert(node);

        let source_file = get_source_file_of_node(self.ast, node);

        let mut start_node = node;
        let mut end_node = node;

        let parent = node.parent(self.ast);
        if parent.can_have_statements(self.ast) {
            let statements = parent.statements(self.ast).to_vec();
            if let Some(offset) = statements.iter().position(|&s| s == node) {
                // Scan backwards to find the first unreachable unreported node;
                // this may happen when producing region diagnostics where not all nodes
                // will have been visited.
                // TODO: enable this code once we support region diagnostics again.
                let first = offset;

                let mut last = offset;
                for i in (offset + 1)..statements.len() {
                    let next_node = statements[i];
                    if !is_potentially_executable_kind(
                        self.ast,
                        next_node,
                        next_node.kind(self.ast),
                    ) || !self.is_source_element_unreachable(next_node)
                    {
                        break;
                    }
                    last = i;
                    self.reported_unreachable_nodes.insert(next_node);
                }

                start_node = statements[first];
                end_node = statements[last];
            }
        }

        let start = get_token_pos_of_node(
            self.ast,
            start_node,
            source_file,
            false, /*includeJSDoc*/
        );

        let diagnostic = new_diagnostic(
            source_file,
            TextRange::new(start, end_node.end(self.ast)),
            diag::Unreachable_code_detected,
            args![],
        );
        let is_error = self.compiler_options.allow_unreachable_code == Tristate::False;
        self.add_error_or_suggestion(is_error, diagnostic);

        true
    }

    // Go: checker/checker.go:2520 isSourceElementUnreachable
    pub fn is_source_element_unreachable(&mut self, node: Node) -> bool {
        // Precondition: ast.IsPotentiallyExecutableNode is true
        if node.flags(self.ast).intersects(NodeFlags::UNREACHABLE) {
            // The binder has determined that this code is unreachable.
            // Ignore const enums unless preserveConstEnums is set.
            return match node.kind(self.ast) {
                SyntaxKind::EnumDeclaration => {
                    !is_enum_const(self.ast, node)
                        || self.compiler_options.should_preserve_const_enums()
                }
                SyntaxKind::ModuleDeclaration => is_instantiated_module(
                    self.ast,
                    node,
                    self.compiler_options.should_preserve_const_enums(),
                ),
                _ => true,
            };
        } else {
            let flow_node = node.flow_node(self.ast);
            if flow_node.is_some() {
                // For code the binder doesn't know is unreachable, use control flow / types.
                return !self.is_reachable_flow_node(flow_node);
            }
        }
        false
    }

    // Go: checker/checker.go:2551 checkNodeDeferred
    // Function and class expression bodies are checked after all statements in the enclosing body. This is
    // to ensure constructs like the following are permitted:
    //
    //	const foo = function () {
    //	   const s = foo();
    //	   return "hello";
    //	}
    //
    // Here, performing a full type check of the body of the function expression whilst in the process of
    // determining the type of foo would cause foo to be given type any because of the recursive reference.
    // Delaying the type check of the body ensures foo has been assigned a type.
    pub fn check_node_deferred(&mut self, node: Node) {
        let enclosing_file = get_source_file_of_node(self.ast, node);
        let links = self.source_file_links.get(enclosing_file);
        if !links.type_checked {
            links.deferred_nodes.insert(node);
        }
    }

    // Go: checker/checker.go:2559 checkDeferredNodes
    // PORT: Go iterates the OrderedSet by index so nodes added during iteration are
    // visited too; the index loop below re-reads the set each step to match.
    pub fn check_deferred_nodes(&mut self, context: Node) {
        let mut i = 0;
        loop {
            let node = match self
                .source_file_links
                .get(context)
                .deferred_nodes
                .get_index(i)
            {
                Some(&node) => node,
                None => break,
            };
            self.check_deferred_node(node);
            i += 1;
        }
        // Go (#4825) replaces the set so its storage is freed.
        self.source_file_links.get(context).deferred_nodes = IndexSet::default();
    }

    // Go: checker/checker.go:2570 checkDeferredNode
    pub fn check_deferred_node(&mut self, node: Node) {
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return;
        }
        let save_current_node = self.current_node;
        self.current_node = node;
        self.instantiation_count = 0;
        match node.kind(self.ast) {
            SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression => {
                // These node kinds are deferred checked when overload resolution fails. To save on work,
                // we ensure the arguments are checked just once in a deferred way.
                self.resolve_untyped_call(node);
            }
            SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature => {
                self.check_function_expression_or_object_literal_method_deferred(node);
            }
            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                self.check_accessor_declaration(node);
            }
            SyntaxKind::ClassExpression => {
                self.check_class_expression_deferred(node);
            }
            SyntaxKind::TypeParameter => {
                self.check_type_parameter_deferred(node);
            }
            SyntaxKind::TypeAssertionExpression | SyntaxKind::AsExpression => {
                self.check_assertion_deferred(node);
            }
            SyntaxKind::VoidExpression => {
                self.check_expression(node.expression(self.ast));
            }
            SyntaxKind::BinaryExpression => {
                if is_instance_of_expression(self.ast, node) {
                    self.resolve_untyped_call(node);
                }
            }
            SyntaxKind::ObjectLiteralExpression => {
                self.check_contextual_deprecations(node);
            }
            _ => {}
        }
        self.current_node = save_current_node;
    }

    // Go: checker/checker.go:2608 checkJSDocComments
    pub fn check_js_doc_comments(&mut self, node: Node) {
        for comment in node.comments(self.ast) {
            self.check_js_doc_comment(comment);
        }
    }

    // Go: checker/checker.go:2614 checkJSDocComment
    pub fn check_js_doc_comment(&mut self, node: Node) {
        // This performs minimal checking of JSDoc nodes to ensure that @link references to entities are recorded
        // for purposes of checking unused identifiers.
        match node.kind(self.ast) {
            SyntaxKind::JsDocLink | SyntaxKind::JsDocLinkCode | SyntaxKind::JsDocLinkPlain => {
                self.resolve_js_doc_member_name(node.name(self.ast));
            }
            _ => {}
        }
    }

    // Go: checker/checker.go:2623 resolveJSDocMemberName
    pub fn resolve_js_doc_member_name(&mut self, name: Node) -> SymbolId {
        if name.is_some() && is_entity_name(self.ast, name) {
            let meaning = SymbolFlags::TYPE | SymbolFlags::NAMESPACE | SymbolFlags::VALUE;
            let symbol = self.resolve_entity_name(
                name,
                meaning,
                true, /*ignoreErrors*/
                true, /*dontResolveAlias*/
                get_host_signature_from_js_doc(self.ast, name),
            );
            if symbol.is_some() {
                return symbol;
            }
            if is_qualified_name(self.ast, name) {
                let symbol = self.resolve_js_doc_member_name(name.left(self.ast));
                if symbol.is_some() {
                    let mut t = TypeId::NIL;
                    if self.sym(symbol).flags.intersects(SymbolFlags::VALUE) {
                        let symbol_type = self.get_type_of_symbol(symbol);
                        let proto = self.get_property_of_type(symbol_type, &Name::PROTOTYPE);
                        if proto.is_some() {
                            t = self.get_type_of_symbol(proto);
                        }
                    }
                    if t.is_nil() {
                        t = self.get_declared_type_of_symbol(symbol);
                    }
                    return self.get_property_of_type(
                        t,
                        &self.ast.names.intern(name.right(self.ast).text(self.ast)),
                    );
                }
            }
        }
        SymbolId::NIL
    }

    // Go: checker/checker.go:2648 checkJSDocType
    pub fn check_js_doc_type(&mut self, node: Node) {
        self.check_js_doc_type_is_in_ts_file(node);
        node.for_each_child(self.ast, &mut |child: Node| {
            self.check_source_element(child)
        });
    }

    // Go: checker/checker.go:2653 checkJSDocTypeIsInJsFile
    pub fn check_js_doc_type_is_in_ts_file(&mut self, node: Node) {
        if is_js_doc_non_nullable_type(self.ast, node) || is_js_doc_nullable_type(self.ast, node) {
            let token = if is_js_doc_non_nullable_type(self.ast, node) {
                "!"
            } else {
                "?"
            };
            let postfix = node.pos(self.ast) == node.type_(self.ast).pos(self.ast);
            let message = if postfix {
                diag::X_0_at_the_end_of_a_type_is_not_valid_TypeScript_syntax_Did_you_mean_to_write_1
            } else {
                diag::X_0_at_the_start_of_a_type_is_not_valid_TypeScript_syntax_Did_you_mean_to_write_1
            };
            let mut t = self.get_type_from_type_node(node.type_(self.ast));
            if is_js_doc_nullable_type(self.ast, node)
                && t != self.never_type
                && t != self.void_type
            {
                t = self.get_nullable_type(
                    t,
                    if postfix {
                        TypeFlags::UNDEFINED
                    } else {
                        TypeFlags::NULLABLE
                    },
                );
            }
            let type_string = self.type_to_string_exported(t);
            self.grammar_error_on_node(node, message, args![token, type_string]);
        } else {
            self.grammar_error_on_node(
                node,
                diag::JSDoc_types_can_only_be_used_inside_documentation_comments,
                args![],
            );
        }
    }
}
