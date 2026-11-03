//! Reports unused locals, parameters, imports and type parameters.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:7238 registerForUnusedIdentifiersCheck
    pub fn register_for_unused_identifiers_check(&mut self, node: Node) {
        let source_file = get_source_file_of_node(self.ast, node);
        let links = self.source_file_links.get(source_file);
        links.identifier_check_nodes.push(node);
    }

    // Go: checker/checker.go:7244 checkUnusedIdentifiers
    pub fn check_unused_identifiers(&mut self, potentially_unused_identifiers: &[Node]) {
        for &node in potentially_unused_identifiers {
            match node.kind(self.ast) {
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression => {
                    self.check_unused_class_members(node);
                    self.check_unused_type_parameters(node);
                }
                SyntaxKind::SourceFile
                | SyntaxKind::ModuleDeclaration
                | SyntaxKind::Block
                | SyntaxKind::CaseBlock
                | SyntaxKind::ForStatement
                | SyntaxKind::ForInStatement
                | SyntaxKind::ForOfStatement
                | SyntaxKind::ClassStaticBlockDeclaration => {
                    self.check_unused_locals_and_parameters(node);
                }
                SyntaxKind::Constructor
                | SyntaxKind::FunctionExpression
                | SyntaxKind::FunctionDeclaration
                | SyntaxKind::ArrowFunction
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor => {
                    // Only report unused parameters on the implementation, not overloads.
                    if node.body(self.ast).is_some() {
                        self.check_unused_locals_and_parameters(node);
                    }
                    self.check_unused_type_parameters(node);
                }
                SyntaxKind::MethodSignature
                | SyntaxKind::CallSignature
                | SyntaxKind::ConstructSignature
                | SyntaxKind::FunctionType
                | SyntaxKind::ConstructorType
                | SyntaxKind::TypeAliasDeclaration
                | SyntaxKind::InterfaceDeclaration => {
                    self.check_unused_type_parameters(node);
                }
                SyntaxKind::InferType => {
                    self.check_unused_infer_type_parameter(node);
                }
                _ => panic!("Unhandled case in checkUnusedIdentifiers"),
            }
        }
    }

    // Go: checker/checker.go:7271 isReferenced
    pub fn is_referenced(&mut self, symbol: SymbolId) -> bool {
        !self
            .symbol_reference_links
            .get(symbol)
            .reference_kinds
            .is_empty()
    }

    // PORT: Go `type UnusedKind` and its consts are generated in `crate::flags`.

    // Go: checker/checker.go:7282 reportUnusedVariable
    pub fn report_unused_variable(&mut self, mut location: Node, diagnostic: Diagnostic) {
        while is_binding_element(self.ast, location) || is_binding_pattern(self.ast, location) {
            location = location.parent(self.ast);
        }
        let kind = if is_parameter_declaration(self.ast, location) {
            UnusedKind::PARAMETER
        } else {
            UnusedKind::LOCAL
        };
        self.report_unused(location, kind, diagnostic);
    }

    // Go: checker/checker.go:7289 reportUnused
    pub fn report_unused(&mut self, location: Node, kind: UnusedKind, diagnostic: Diagnostic) {
        if !location
            .flags(self.ast)
            .intersects(NodeFlags::AMBIENT | NodeFlags::THIS_NODE_OR_ANY_SUB_NODES_HAS_ERROR)
        {
            let is_error = self.unused_is_error(kind);
            if is_error {
                self.add_diagnostic(diagnostic);
            } else {
                let mut suggestion = diagnostic;
                suggestion.set_category(crate::diagnostics::Category::Suggestion);
                self.add_suggestion_diagnostic(suggestion);
            }
        }
    }

    // Go: checker/checker.go:7302 unusedIsError
    pub fn unused_is_error(&self, kind: UnusedKind) -> bool {
        if kind == UnusedKind::LOCAL {
            self.compiler_options.no_unused_locals.is_true()
        } else if kind == UnusedKind::PARAMETER {
            self.compiler_options.no_unused_parameters.is_true()
        } else {
            panic!("Unhandled case in unusedIsError")
        }
    }

    // Go: checker/checker.go:7313 checkUnusedClassMembers
    pub fn check_unused_class_members(&mut self, node: Node) {
        for member in node.members(self.ast) {
            match member.kind(self.ast) {
                SyntaxKind::MethodDeclaration
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor => {
                    if is_set_accessor_declaration(self.ast, member)
                        && self
                            .sym(member.symbol(self.ast))
                            .flags
                            .intersects(SymbolFlags::GET_ACCESSOR)
                    {
                        continue; // Already would have reported an error on the getter.
                    }
                    let symbol = self.get_symbol_of_declaration(member);
                    if !self.is_referenced(symbol)
                        && (has_modifier(self.ast, member, ModifierFlags::PRIVATE)
                            || member.name(self.ast).is_some()
                                && is_private_identifier(self.ast, member.name(self.ast)))
                        && !member.flags(self.ast).intersects(NodeFlags::AMBIENT)
                    {
                        let symbol_string = self.symbol_to_string(symbol);
                        self.report_unused(
                            member,
                            UnusedKind::LOCAL,
                            new_diagnostic_for_node(
                                self.ast,
                                member.name(self.ast),
                                diag::X_0_is_declared_but_its_value_is_never_read,
                                args![symbol_string],
                            ),
                        );
                    }
                }
                SyntaxKind::Constructor => {
                    for parameter in member.parameters(self.ast) {
                        if !self.is_referenced(parameter.symbol(self.ast))
                            && has_syntactic_modifier(self.ast, parameter, ModifierFlags::PRIVATE)
                        {
                            let name =
                                symbol_name(self.ast, &self.symbols, parameter.symbol(self.ast));
                            self.report_unused(
                                parameter,
                                UnusedKind::LOCAL,
                                new_diagnostic_for_node(
                                    self.ast,
                                    parameter.name(self.ast),
                                    diag::Property_0_is_declared_but_its_value_is_never_read,
                                    args![name],
                                ),
                            );
                        }
                    }
                }
                SyntaxKind::IndexSignature
                | SyntaxKind::SemicolonClassElement
                | SyntaxKind::ClassStaticBlockDeclaration => {
                    // Can't be private
                }
                _ => panic!("Unhandled case in checkUnusedClassMembers"),
            }
        }
    }

    // Go: checker/checker.go:7338 checkUnusedLocalsAndParameters
    pub fn check_unused_locals_and_parameters(&mut self, node: Node) {
        // PORT: Go iterates a set and maps in random order; insertion-ordered
        // collections keep this deterministic. Diagnostics are sorted later.
        let mut variable_parents: IndexSet<Node> = IndexSet::new();
        let mut import_clauses: IndexMap<Node, Vec<Node>> = IndexMap::new();
        for local in self.symbols.values(node.locals(self.ast)) {
            let reference_kinds = self.symbol_reference_links.get(local).reference_kinds;
            let local_flags = self.sym(local).flags;
            let local_export_symbol = self.sym(local).export_symbol;
            if local_flags.intersects(SymbolFlags::TYPE_PARAMETER)
                && (!local_flags.intersects(SymbolFlags::VARIABLE)
                    || reference_kinds.intersects(SymbolFlags::VARIABLE))
                || !local_flags.intersects(SymbolFlags::TYPE_PARAMETER)
                    && (!reference_kinds.is_empty() || local_export_symbol.is_some())
            {
                continue;
            }
            let declarations = self.sym(local).declarations.clone();
            for declaration in declarations {
                if is_variable_declaration(self.ast, declaration)
                    || is_parameter_declaration(self.ast, declaration)
                    || is_binding_element(self.ast, declaration)
                {
                    variable_parents
                        .insert(get_root_declaration(self.ast, declaration).parent(self.ast));
                } else if is_import_clause(self.ast, declaration)
                    || is_import_specifier(self.ast, declaration)
                    || is_namespace_import(self.ast, declaration)
                {
                    if !is_identifier_that_starts_with_underscore(
                        self.ast,
                        declaration.name(self.ast),
                    ) {
                        let import_clause = import_clause_from_imported(self.ast, declaration);
                        import_clauses
                            .entry(import_clause)
                            .or_default()
                            .push(declaration);
                    }
                } else if !is_type_parameter_declaration(self.ast, declaration)
                    && !is_ambient_module(self.ast, declaration)
                {
                    let name = symbol_name(self.ast, &self.symbols, local);
                    self.report_unused_local(declaration, &name);
                }
            }
        }
        for declaration in variable_parents {
            if is_variable_declaration_list(self.ast, declaration) {
                self.report_unused_variables(declaration);
            } else {
                self.report_unused_parameters(declaration);
            }
        }
        for (declaration, unuseds) in import_clauses {
            self.report_unused_imports(declaration, &unuseds);
        }
    }

    // Go: checker/checker.go:7379 reportUnusedLocal
    pub fn report_unused_local(&mut self, node: Node, name: &str) {
        let message = if is_type_declaration(self.ast, node) {
            diag::X_0_is_declared_but_never_used
        } else {
            diag::X_0_is_declared_but_its_value_is_never_read
        };
        let node_name = node.name(self.ast);
        let location = if node_name.is_some() { node_name } else { node };
        self.report_unused(
            node,
            UnusedKind::LOCAL,
            new_diagnostic_for_node(self.ast, location, message, args![name]),
        );
    }

    // Go: checker/checker.go:7384 reportUnusedVariables
    pub fn report_unused_variables(&mut self, node: Node) {
        let declarations = node.declarations(self.ast).nodes(self.ast).to_vec();
        if declarations.len() > 1 && self.every_unreferenced_variable_declaration(&declarations) {
            self.report_unused_variable(
                node,
                new_diagnostic_for_node(self.ast, node, diag::All_variables_are_unused, args![]),
            );
        } else {
            self.report_unused_variable_declarations(&declarations);
        }
    }

    // PORT: Go `core.Every(declarations, c.isUnreferencedVariableDeclaration)`.
    fn every_unreferenced_variable_declaration(&mut self, declarations: &[Node]) -> bool {
        for &declaration in declarations {
            if !self.is_unreferenced_variable_declaration(declaration) {
                return false;
            }
        }
        true
    }

    // Go: checker/checker.go:7393 reportUnusedParameters
    pub fn report_unused_parameters(&mut self, node: Node) {
        let parameters = node.parameters(self.ast).to_vec();
        self.report_unused_variable_declarations(&parameters);
    }

    // Go: checker/checker.go:7397 reportUnusedBindingElements
    pub fn report_unused_binding_elements(&mut self, node: Node) {
        let declarations = node.elements(self.ast).to_vec();
        if declarations.len() > 1 && self.every_unreferenced_variable_declaration(&declarations) {
            self.report_unused_variable(
                node,
                new_diagnostic_for_node(
                    self.ast,
                    node,
                    diag::All_destructured_elements_are_unused,
                    args![],
                ),
            );
        } else {
            self.report_unused_variable_declarations(&declarations);
        }
    }

    // Go: checker/checker.go:7406 reportUnusedVariableDeclarations
    pub fn report_unused_variable_declarations(&mut self, declarations: &[Node]) {
        for &declaration in declarations {
            let name = declaration.name(self.ast);
            if name.is_some()
                && !is_parameter_property_declaration(
                    self.ast,
                    declaration,
                    declaration.parent(self.ast),
                )
                && !is_this_parameter(self.ast, declaration)
            {
                if is_binding_pattern(self.ast, name) {
                    self.report_unused_binding_elements(name);
                } else if self.is_unreferenced_variable_declaration(declaration) {
                    self.report_unused_variable(
                        declaration,
                        new_diagnostic_for_node(
                            self.ast,
                            name,
                            diag::X_0_is_declared_but_its_value_is_never_read,
                            args![name.text(self.ast)],
                        ),
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:7419 isUnreferencedVariableDeclaration
    pub fn is_unreferenced_variable_declaration(&mut self, node: Node) -> bool {
        let name = node.name(self.ast);
        if name.is_nil() {
            return true;
        }
        if is_binding_pattern(self.ast, name) {
            let elements = node.name(self.ast).elements(self.ast).to_vec();
            return self.every_unreferenced_variable_declaration(&elements);
        }
        let symbol = self.get_symbol_of_declaration(node);
        if self
            .symbol_reference_links
            .get(symbol)
            .reference_kinds
            .intersects(SymbolFlags::VARIABLE)
        {
            return false;
        }
        if is_binding_element(self.ast, node)
            && is_object_binding_pattern(self.ast, node.parent(self.ast))
        {
            // In `{ a, ...b }, `a` is considered used since it removes a property from `b`. `b` may still be unused though.
            let elements = node.parent(self.ast).elements(self.ast);
            let last_element = if elements.is_empty() {
                Node::NIL
            } else {
                elements.get(elements.len() - 1)
            };
            if node != last_element && has_dot_dot_dot_token(self.ast, last_element) {
                return false;
            }
        }
        if (is_parameter_declaration(self.ast, node)
            || is_variable_declaration(self.ast, node)
                && (is_for_in_or_of_statement(self.ast, node.parent(self.ast).parent(self.ast))
                    || self
                        .get_combined_node_flags_cached(node)
                        .intersects(NodeFlags::USING))
            || is_binding_element(self.ast, node)
                && !(is_object_binding_pattern(self.ast, node.parent(self.ast))
                    && node.property_name(self.ast).is_nil()))
            && is_identifier_that_starts_with_underscore(self.ast, name)
        {
            return false;
        }
        true
    }

    // Go: checker/checker.go:7446 reportUnusedImports
    pub fn report_unused_imports(&mut self, node: Node, unuseds: &[Node]) {
        let mut declaration_count: usize = if node.name(self.ast).is_some() { 1 } else { 0 };
        let named_bindings = node.named_bindings(self.ast);
        if named_bindings.is_some() {
            if is_namespace_import(self.ast, named_bindings) {
                declaration_count += 1;
            } else {
                declaration_count += named_bindings.elements(self.ast).len();
            }
        }
        if declaration_count > 1 && declaration_count == unuseds.len() {
            self.report_unused(
                node,
                UnusedKind::LOCAL,
                new_diagnostic_for_node(
                    self.ast,
                    node.parent(self.ast),
                    diag::All_imports_in_import_declaration_are_unused,
                    args![],
                ),
            );
        } else {
            for &unused in unuseds {
                let text = unused.name(self.ast).text(self.ast);
                self.report_unused_local(unused, text);
            }
        }
    }
}

// Go: checker/checker.go:7465 isIdentifierThatStartsWithUnderscore
pub fn is_identifier_that_starts_with_underscore(ast: &Ast, node: Node) -> bool {
    is_identifier(ast, node) && !node.text(ast).is_empty() && node.text(ast).as_bytes()[0] == b'_'
}

// Go: checker/checker.go:7469 importClauseFromImported
pub fn import_clause_from_imported(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::ImportClause => node,
        SyntaxKind::NamespaceImport => node.parent(ast),
        _ => node.parent(ast).parent(ast),
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:7480 checkUnusedInferTypeParameter
    pub fn check_unused_infer_type_parameter(&mut self, node: Node) {
        let type_parameter = node.type_parameter(self.ast);
        if self.is_unreferenced_type_parameter(type_parameter) {
            let name = type_parameter.name(self.ast).text(self.ast).to_string();
            self.report_unused(
                node,
                UnusedKind::PARAMETER,
                new_diagnostic_for_node(
                    self.ast,
                    type_parameter.name(self.ast),
                    diag::X_0_is_declared_but_never_used,
                    args![name],
                ),
            );
        }
    }

    // Go: checker/checker.go:7487 checkUnusedTypeParameters
    pub fn check_unused_type_parameters(&mut self, node: Node) {
        let symbol = self.get_symbol_of_declaration(node);
        // PORT: Go package fn `allDeclarationsInSameSourceFile(symbol)` reads
        // symbol data, so it is a Checker method.
        if !self.all_declarations_in_same_source_file(symbol) {
            return;
        }
        let type_parameter_list = node.type_parameter_list(self.ast);
        if type_parameter_list.is_nil() {
            return;
        }
        let type_parameters = type_parameter_list.nodes(self.ast);
        if type_parameters.len() > 1 && {
            let mut all = true;
            for tp in type_parameters {
                if !self.is_unreferenced_type_parameter(tp) {
                    all = false;
                    break;
                }
            }
            all
        } {
            let file = get_source_file_of_node(self.ast, node);
            let loc = range_of_type_parameters(self.ast, file, type_parameter_list);
            self.report_unused(
                node,
                UnusedKind::PARAMETER,
                new_diagnostic(file, loc, diag::All_type_parameters_are_unused, args![]),
            );
        } else {
            for type_parameter in type_parameters {
                if self.is_unreferenced_type_parameter(type_parameter) {
                    let name = type_parameter.name(self.ast).text(self.ast).to_string();
                    self.report_unused(
                        node,
                        UnusedKind::PARAMETER,
                        new_diagnostic_for_node(
                            self.ast,
                            type_parameter,
                            diag::X_0_is_declared_but_never_used,
                            args![name],
                        ),
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:7508 isUnreferencedTypeParameter
    pub fn is_unreferenced_type_parameter(&mut self, type_parameter: Node) -> bool {
        let symbol = self.get_merged_symbol(type_parameter.symbol(self.ast));
        !self
            .symbol_reference_links
            .get(symbol)
            .reference_kinds
            .intersects(SymbolFlags::TYPE_PARAMETER)
            && !is_identifier_that_starts_with_underscore(self.ast, type_parameter.name(self.ast))
    }

    // Go: checker/checker.go:7512 checkUnusedRenamedBindingElements
    pub fn check_unused_renamed_binding_elements(&mut self) {
        let nodes = self.renamed_binding_elements_in_types.clone();
        for node in nodes {
            let symbol = self.get_symbol_of_declaration(node);
            if self
                .symbol_reference_links
                .get(symbol)
                .reference_kinds
                .is_empty()
            {
                let wrapping_declaration = walk_up_binding_elements_and_patterns(self.ast, node);
                debug_assert!(
                    is_part_of_parameter_declaration(self.ast, wrapping_declaration),
                    "Only parameter declaration should be checked here"
                );
                let mut diagnostic = new_diagnostic_for_node(self.ast,
                    node.name(self.ast),
                    diag::X_0_is_an_unused_renaming_of_1_Did_you_intend_to_use_it_as_a_type_annotation,
                    args![declaration_name_to_string(self.ast, node.name(self.ast)), declaration_name_to_string(self.ast, node.property_name(self.ast))],
                );
                if wrapping_declaration.type_(self.ast).is_nil() {
                    // entire parameter does not have type annotation, suggest adding an annotation
                    diagnostic.add_related_info(Some(new_diagnostic(
                        get_source_file_of_node(self.ast, wrapping_declaration),
                        TextRange::new(wrapping_declaration.end(self.ast), wrapping_declaration.end(self.ast)),
                        diag::We_can_only_write_a_type_for_0_by_adding_a_type_for_the_entire_parameter_here,
                        args![declaration_name_to_string(self.ast, node.property_name(self.ast))],
                    )));
                }
                self.add_diagnostic(diagnostic);
            }
        }
    }
}
