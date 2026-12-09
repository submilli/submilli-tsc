//! Port of the Go `NodeFactory.Update*` methods (`ast/ast_generated.go`),
//! `UpdateSourceFile` (`ast/ast.go`), `NodeFactoryHooks` and `updateNode`
//! (`ast/ast.go`).
//!
//! Each `update_*` method returns `node` itself when every argument equals the
//! current child (Go pointer equality on `Node`, `NodeList` and
//! `ModifierList` handles). Otherwise it creates a new node with the Go `New*`
//! constructor and copies `Flags` and `Loc` from `node` (`update_node`).

use crate::prelude::*;

// Go: ast/ast.go:62 NodeFactoryHooks
/// Go `ast.NodeFactoryHooks`. The printer's `EmitContext` sets them.
#[derive(Clone, Default)]
pub struct NodeFactoryHooks<'a> {
    /// Hooks the creation of a node.
    pub on_create: Option<Rc<dyn Fn(Node) + 'a>>,
    /// Hooks the updating of a node: `(updated, original)`.
    pub on_update: Option<Rc<dyn Fn(Node, Node) + 'a>>,
    /// Hooks the cloning of a node: `(updated, original)`.
    pub on_clone: Option<Rc<dyn Fn(Node, Node) + 'a>>,
}

impl std::fmt::Debug for NodeFactoryHooks<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeFactoryHooks")
            .field("on_create", &self.on_create.is_some())
            .field("on_update", &self.on_update.is_some())
            .field("on_clone", &self.on_clone.is_some())
            .finish()
    }
}

// Go: ast/ast.go:102 updateNode
/// Copies `Flags` and `Loc` from `original` to a new `updated` node and runs
/// the `OnUpdate` hook.
pub fn update_node(ast: &Ast, updated: Node, original: Node, hooks: &NodeFactoryHooks) -> Node {
    if updated != original {
        set_node_flags(ast, updated, original.flags(ast));
        set_node_loc(ast, updated, original.loc(ast));
        if let Some(on_update) = &hooks.on_update {
            on_update(updated, original);
        }
    }
    updated
}

impl<'a> NodeFactory<'a> {
    // Go: ast/ast_generated.go:731 UpdateQualifiedName
    pub fn update_qualified_name(&self, node: Node, left: Node, right: Node) -> Node {
        if left != node.left(self.ast) || right != node.right(self.ast) {
            return update_node(
                self.ast,
                self.new_qualified_name(left, right),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:775 UpdateComputedPropertyName
    pub fn update_computed_property_name(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_computed_property_name(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:818 UpdateDecorator
    pub fn update_decorator(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(self.ast, self.new_decorator(expression), node, self.hooks());
        }
        node
    }

    // Go: ast/ast_generated.go:882 UpdateIfStatement
    pub fn update_if_statement(
        &self,
        node: Node,
        expression: Node,
        then_statement: Node,
        else_statement: Node,
    ) -> Node {
        if expression != node.expression(self.ast)
            || then_statement != node.then_statement(self.ast)
            || else_statement != node.else_statement(self.ast)
        {
            return update_node(
                self.ast,
                self.new_if_statement(expression, then_statement, else_statement),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:928 UpdateDoStatement
    pub fn update_do_statement(&self, node: Node, statement: Node, expression: Node) -> Node {
        if statement != node.statement(self.ast) || expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_do_statement(statement, expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:973 UpdateWhileStatement
    pub fn update_while_statement(&self, node: Node, expression: Node, statement: Node) -> Node {
        if expression != node.expression(self.ast) || statement != node.statement(self.ast) {
            return update_node(
                self.ast,
                self.new_while_statement(expression, statement),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1023 UpdateForStatement
    pub fn update_for_statement(
        &self,
        node: Node,
        initializer: Node,
        condition: Node,
        incrementor: Node,
        statement: Node,
    ) -> Node {
        if initializer != node.initializer(self.ast)
            || condition != node.condition(self.ast)
            || incrementor != node.incrementor(self.ast)
            || statement != node.statement(self.ast)
        {
            return update_node(
                self.ast,
                self.new_for_statement(initializer, condition, incrementor, statement),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1084 UpdateForInOrOfStatement
    pub fn update_for_in_or_of_statement(
        &self,
        node: Node,
        await_modifier: Node,
        initializer: Node,
        expression: Node,
        statement: Node,
    ) -> Node {
        if await_modifier != node.await_modifier(self.ast)
            || initializer != node.initializer(self.ast)
            || expression != node.expression(self.ast)
            || statement != node.statement(self.ast)
        {
            return update_node(
                self.ast,
                self.new_for_in_or_of_statement(
                    node.kind(self.ast),
                    await_modifier,
                    initializer,
                    expression,
                    statement,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1129 UpdateBreakStatement
    pub fn update_break_statement(&self, node: Node, label: Node) -> Node {
        if label != node.label(self.ast) {
            return update_node(
                self.ast,
                self.new_break_statement(label),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1167 UpdateContinueStatement
    pub fn update_continue_statement(&self, node: Node, label: Node) -> Node {
        if label != node.label(self.ast) {
            return update_node(
                self.ast,
                self.new_continue_statement(label),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1206 UpdateReturnStatement
    pub fn update_return_statement(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_return_statement(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1247 UpdateWithStatement
    pub fn update_with_statement(&self, node: Node, expression: Node, statement: Node) -> Node {
        if expression != node.expression(self.ast) || statement != node.statement(self.ast) {
            return update_node(
                self.ast,
                self.new_with_statement(expression, statement),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1293 UpdateSwitchStatement
    pub fn update_switch_statement(&self, node: Node, expression: Node, case_block: Node) -> Node {
        if expression != node.expression(self.ast) || case_block != node.case_block(self.ast) {
            return update_node(
                self.ast,
                self.new_switch_statement(expression, case_block),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1338 UpdateCaseBlock
    pub fn update_case_block(&self, node: Node, clauses: NodeList) -> Node {
        if clauses != node.clauses(self.ast) {
            return update_node(self.ast, self.new_case_block(clauses), node, self.hooks());
        }
        node
    }

    // Go: ast/ast_generated.go:1389 UpdateCaseOrDefaultClause
    pub fn update_case_or_default_clause(
        &self,
        node: Node,
        expression: Node,
        statements: NodeList,
    ) -> Node {
        if expression != node.expression(self.ast) || statements != node.statement_list(self.ast) {
            return update_node(
                self.ast,
                self.new_case_or_default_clause(node.kind(self.ast), expression, statements),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1437 UpdateThrowStatement
    pub fn update_throw_statement(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_throw_statement(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1484 UpdateTryStatement
    // SUBMILLI INTERVENTION (O-96): takes and compares the later catch
    // clauses too (nil in `pin` mode); Go:
    // ast/ast_generated.go:UpdateTryStatement
    pub fn update_try_statement(
        &self,
        node: Node,
        try_block: Node,
        catch_clause: Node,
        later_catch_clauses: NodeList,
        finally_block: Node,
    ) -> Node {
        if try_block != node.try_block(self.ast)
            || catch_clause != node.catch_clause(self.ast)
            || later_catch_clauses != node.later_catch_clauses(self.ast)
            || finally_block != node.finally_block(self.ast)
        {
            return update_node(
                self.ast,
                self.new_try_statement(try_block, catch_clause, later_catch_clauses, finally_block),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1532 UpdateCatchClause
    pub fn update_catch_clause(&self, node: Node, variable_declaration: Node, block: Node) -> Node {
        if variable_declaration != node.variable_declaration(self.ast)
            || block != node.block(self.ast)
        {
            return update_node(
                self.ast,
                self.new_catch_clause(variable_declaration, block),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1593 UpdateLabeledStatement
    pub fn update_labeled_statement(&self, node: Node, label: Node, statement: Node) -> Node {
        if label != node.label(self.ast) || statement != node.statement(self.ast) {
            return update_node(
                self.ast,
                self.new_labeled_statement(label, statement),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1636 UpdateExpressionStatement
    pub fn update_expression_statement(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_expression_statement(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1682 UpdateBlock
    pub fn update_block(&self, node: Node, statements: NodeList, multi_line: bool) -> Node {
        if statements != node.statement_list(self.ast) || multi_line != node.multi_line(self.ast) {
            return update_node(
                self.ast,
                self.new_block(statements, multi_line),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1727 UpdateVariableStatement
    pub fn update_variable_statement(
        &self,
        node: Node,
        modifiers: ModifierList,
        declaration_list: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || declaration_list != node.declaration_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_variable_statement(modifiers, declaration_list),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1774 UpdateVariableDeclaration
    pub fn update_variable_declaration(
        &self,
        node: Node,
        name: Node,
        exclamation_token: Node,
        type_node: Node,
        initializer: Node,
    ) -> Node {
        if name != node.name(self.ast)
            || exclamation_token != node.exclamation_token(self.ast)
            || type_node != node.type_(self.ast)
            || initializer != node.initializer(self.ast)
        {
            return update_node(
                self.ast,
                self.new_variable_declaration(name, exclamation_token, type_node, initializer),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1822 UpdateVariableDeclarationList
    pub fn update_variable_declaration_list(
        &self,
        node: Node,
        declarations: NodeList,
        flags: NodeFlags,
    ) -> Node {
        if declarations != node.declarations(self.ast) || flags != node.flags(self.ast) {
            return update_node(
                self.ast,
                self.new_variable_declaration_list(declarations, flags),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1866 UpdateBindingPattern
    pub fn update_binding_pattern(&self, node: Node, elements: NodeList) -> Node {
        if elements != node.element_list(self.ast) {
            return update_node(
                self.ast,
                self.new_binding_pattern(node.kind(self.ast), elements),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1920 UpdateParameterDeclaration
    pub fn update_parameter_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        dot_dot_dot_token: Node,
        name: Node,
        question_token: Node,
        type_node: Node,
        initializer: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || dot_dot_dot_token != node.dot_dot_dot_token(self.ast)
            || name != node.name(self.ast)
            || question_token != node.question_token(self.ast)
            || type_node != node.type_(self.ast)
            || initializer != node.initializer(self.ast)
        {
            return update_node(
                self.ast,
                self.new_parameter_declaration(
                    modifiers,
                    dot_dot_dot_token,
                    name,
                    question_token,
                    type_node,
                    initializer,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:1977 UpdateBindingElement
    pub fn update_binding_element(
        &self,
        node: Node,
        dot_dot_dot_token: Node,
        property_name: Node,
        name: Node,
        initializer: Node,
    ) -> Node {
        if dot_dot_dot_token != node.dot_dot_dot_token(self.ast)
            || property_name != node.property_name(self.ast)
            || name != node.name(self.ast)
            || initializer != node.initializer(self.ast)
        {
            return update_node(
                self.ast,
                self.new_binding_element(dot_dot_dot_token, property_name, name, initializer),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2023 UpdateMissingDeclaration
    pub fn update_missing_declaration(&self, node: Node, modifiers: ModifierList) -> Node {
        if modifiers != node.modifiers(self.ast) {
            return update_node(
                self.ast,
                self.new_missing_declaration(modifiers),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2074 UpdateFunctionDeclaration
    pub fn update_function_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        asterisk_token: Node,
        name: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
        body: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || asterisk_token != node.asterisk_token(self.ast)
            || name != node.name(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
            || body != node.body(self.ast)
        {
            return update_node(
                self.ast,
                self.new_function_declaration(
                    modifiers,
                    asterisk_token,
                    name,
                    type_parameters,
                    parameters,
                    type_node,
                    body,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2128 UpdateClassDeclaration
    pub fn update_class_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        type_parameters: NodeList,
        heritage_clauses: NodeList,
        members: NodeList,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || heritage_clauses != node.heritage_clauses(self.ast)
            || members != node.member_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_class_declaration(
                    modifiers,
                    name,
                    type_parameters,
                    heritage_clauses,
                    members,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2179 UpdateClassExpression
    pub fn update_class_expression(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        type_parameters: NodeList,
        heritage_clauses: NodeList,
        members: NodeList,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || heritage_clauses != node.heritage_clauses(self.ast)
            || members != node.member_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_class_expression(
                    modifiers,
                    name,
                    type_parameters,
                    heritage_clauses,
                    members,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2228 UpdateHeritageClause
    pub fn update_heritage_clause(&self, node: Node, token: SyntaxKind, types: NodeList) -> Node {
        if token != node.token(self.ast) || types != node.types(self.ast) {
            return update_node(
                self.ast,
                self.new_heritage_clause(token, types),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2277 UpdateInterfaceDeclaration
    pub fn update_interface_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        type_parameters: NodeList,
        heritage_clauses: NodeList,
        members: NodeList,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || heritage_clauses != node.heritage_clauses(self.ast)
            || members != node.member_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_interface_declaration(
                    modifiers,
                    name,
                    type_parameters,
                    heritage_clauses,
                    members,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2342 UpdateTypeAliasDeclaration
    pub fn update_type_alias_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        type_parameters: NodeList,
        type_node: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || type_node != node.type_(self.ast)
        {
            match node.kind(self.ast) {
                SyntaxKind::TypeAliasDeclaration => {
                    return update_node(
                        self.ast,
                        self.new_type_alias_declaration(
                            modifiers,
                            name,
                            type_parameters,
                            type_node,
                        ),
                        node,
                        self.hooks(),
                    );
                }
                // Go panics; the node stays as it is.
                _ => self
                    .ast
                    .fail("unexpected kind in UpdateTypeAliasDeclaration"),
            }
        }
        node
    }

    // Go: ast/ast_generated.go:2409 UpdateEnumMember
    pub fn update_enum_member(&self, node: Node, name: Node, initializer: Node) -> Node {
        if name != node.name(self.ast) || initializer != node.initializer(self.ast) {
            return update_node(
                self.ast,
                self.new_enum_member(name, initializer),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2458 UpdateEnumDeclaration
    pub fn update_enum_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        members: NodeList,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || members != node.member_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_enum_declaration(modifiers, name, members),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2501 UpdateModuleBlock
    pub fn update_module_block(&self, node: Node, statements: NodeList) -> Node {
        if statements != node.statement_list(self.ast) {
            return update_node(
                self.ast,
                self.new_module_block(statements),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2604 UpdateImportDeclaration
    pub fn update_import_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        import_clause: Node,
        module_specifier: Node,
        attributes: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || import_clause != node.import_clause(self.ast)
            || module_specifier != node.module_specifier(self.ast)
            || attributes != node.attributes(self.ast)
        {
            match node.kind(self.ast) {
                SyntaxKind::ImportDeclaration => {
                    return update_node(
                        self.ast,
                        self.new_import_declaration(
                            modifiers,
                            import_clause,
                            module_specifier,
                            attributes,
                        ),
                        node,
                        self.hooks(),
                    );
                }
                // Go panics; the node stays as it is.
                _ => self.ast.fail("unexpected kind in UpdateImportDeclaration"),
            }
        }
        node
    }

    // Go: ast/ast_generated.go:2670 UpdateExternalModuleReference
    pub fn update_external_module_reference(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_external_module_reference(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2714 UpdateNamespaceImport
    pub fn update_namespace_import(&self, node: Node, name: Node) -> Node {
        if name != node.name(self.ast) {
            return update_node(
                self.ast,
                self.new_namespace_import(name),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2761 UpdateNamedImports
    pub fn update_named_imports(&self, node: Node, elements: NodeList) -> Node {
        if elements != node.element_list(self.ast) {
            return update_node(
                self.ast,
                self.new_named_imports(elements),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2811 UpdateExportAssignment
    pub fn update_export_assignment(
        &self,
        node: Node,
        modifiers: ModifierList,
        is_export_equals: bool,
        expression: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || is_export_equals != node.is_export_equals(self.ast)
            || expression != node.expression(self.ast)
        {
            return update_node(
                self.ast,
                self.new_export_assignment(modifiers, is_export_equals, expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2853 UpdateNamespaceExportDeclaration
    pub fn update_namespace_export_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast) || name != node.name(self.ast) {
            return update_node(
                self.ast,
                self.new_namespace_export_declaration(modifiers, name),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2896 UpdateNamespaceExport
    pub fn update_namespace_export(&self, node: Node, name: Node) -> Node {
        if name != node.name(self.ast) {
            return update_node(
                self.ast,
                self.new_namespace_export(name),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2943 UpdateNamedExports
    pub fn update_named_exports(&self, node: Node, elements: NodeList) -> Node {
        if elements != node.element_list(self.ast) {
            return update_node(
                self.ast,
                self.new_named_exports(elements),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:2992 UpdateExportSpecifier
    pub fn update_export_specifier(
        &self,
        node: Node,
        is_type_only: bool,
        property_name: Node,
        name: Node,
    ) -> Node {
        if is_type_only != node.is_type_only(self.ast)
            || property_name != node.property_name(self.ast)
            || name != node.name(self.ast)
        {
            return update_node(
                self.ast,
                self.new_export_specifier(is_type_only, property_name, name),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3039 UpdateCallSignatureDeclaration
    pub fn update_call_signature_declaration(
        &self,
        node: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
    ) -> Node {
        if type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
        {
            return update_node(
                self.ast,
                self.new_call_signature_declaration(type_parameters, parameters, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3082 UpdateConstructSignatureDeclaration
    pub fn update_construct_signature_declaration(
        &self,
        node: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
    ) -> Node {
        if type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
        {
            return update_node(
                self.ast,
                self.new_construct_signature_declaration(type_parameters, parameters, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3130 UpdateConstructorDeclaration
    pub fn update_constructor_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
        body: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
            || body != node.body(self.ast)
        {
            return update_node(
                self.ast,
                self.new_constructor_declaration(
                    modifiers,
                    type_parameters,
                    parameters,
                    type_node,
                    body,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3178 UpdateGetAccessorDeclaration
    pub fn update_get_accessor_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
        body: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
            || body != node.body(self.ast)
        {
            return update_node(
                self.ast,
                self.new_get_accessor_declaration(
                    modifiers,
                    name,
                    type_parameters,
                    parameters,
                    type_node,
                    body,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3231 UpdateSetAccessorDeclaration
    pub fn update_set_accessor_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
        body: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
            || body != node.body(self.ast)
        {
            return update_node(
                self.ast,
                self.new_set_accessor_declaration(
                    modifiers,
                    name,
                    type_parameters,
                    parameters,
                    type_node,
                    body,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3286 UpdateIndexSignatureDeclaration
    pub fn update_index_signature_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        parameters: NodeList,
        type_node: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
        {
            return update_node(
                self.ast,
                self.new_index_signature_declaration(modifiers, parameters, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3333 UpdateMethodSignatureDeclaration
    pub fn update_method_signature_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        postfix_token: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || postfix_token != node.postfix_token(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
        {
            return update_node(
                self.ast,
                self.new_method_signature_declaration(
                    modifiers,
                    name,
                    postfix_token,
                    type_parameters,
                    parameters,
                    type_node,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3394 UpdateMethodDeclaration
    pub fn update_method_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        asterisk_token: Node,
        name: Node,
        postfix_token: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
        body: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || asterisk_token != node.asterisk_token(self.ast)
            || name != node.name(self.ast)
            || postfix_token != node.postfix_token(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
            || body != node.body(self.ast)
        {
            return update_node(
                self.ast,
                self.new_method_declaration(
                    modifiers,
                    asterisk_token,
                    name,
                    postfix_token,
                    type_parameters,
                    parameters,
                    type_node,
                    body,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3453 UpdatePropertySignatureDeclaration
    pub fn update_property_signature_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        postfix_token: Node,
        type_node: Node,
        initializer: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || postfix_token != node.postfix_token(self.ast)
            || type_node != node.type_(self.ast)
            || initializer != node.initializer(self.ast)
        {
            return update_node(
                self.ast,
                self.new_property_signature_declaration(
                    modifiers,
                    name,
                    postfix_token,
                    type_node,
                    initializer,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3508 UpdatePropertyDeclaration
    pub fn update_property_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        postfix_token: Node,
        type_node: Node,
        initializer: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || postfix_token != node.postfix_token(self.ast)
            || type_node != node.type_(self.ast)
            || initializer != node.initializer(self.ast)
        {
            return update_node(
                self.ast,
                self.new_property_declaration(
                    modifiers,
                    name,
                    postfix_token,
                    type_node,
                    initializer,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3584 UpdateClassStaticBlockDeclaration
    pub fn update_class_static_block_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        body: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast) || body != node.body(self.ast) {
            return update_node(
                self.ast,
                self.new_class_static_block_declaration(modifiers, body),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3806 UpdateBinaryExpression
    pub fn update_binary_expression(
        &self,
        node: Node,
        left: Node,
        operator_token: Node,
        right: Node,
    ) -> Node {
        if left != node.left(self.ast)
            || operator_token != node.operator_token(self.ast)
            || right != node.right(self.ast)
        {
            return update_node(
                self.ast,
                self.new_binary_expression(left, operator_token, right),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3850 UpdatePrefixUnaryExpression
    pub fn update_prefix_unary_expression(
        &self,
        node: Node,
        operator: SyntaxKind,
        operand: Node,
    ) -> Node {
        if operator != node.operator(self.ast) || operand != node.operand(self.ast) {
            return update_node(
                self.ast,
                self.new_prefix_unary_expression(operator, operand),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3894 UpdatePostfixUnaryExpression
    pub fn update_postfix_unary_expression(
        &self,
        node: Node,
        operand: Node,
        operator: SyntaxKind,
    ) -> Node {
        if operand != node.operand(self.ast) || operator != node.operator(self.ast) {
            return update_node(
                self.ast,
                self.new_postfix_unary_expression(operand, operator),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3938 UpdateYieldExpression
    pub fn update_yield_expression(
        &self,
        node: Node,
        asterisk_token: Node,
        expression: Node,
    ) -> Node {
        if asterisk_token != node.asterisk_token(self.ast)
            || expression != node.expression(self.ast)
        {
            return update_node(
                self.ast,
                self.new_yield_expression(asterisk_token, expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:3987 UpdateArrowFunction
    pub fn update_arrow_function(
        &self,
        node: Node,
        modifiers: ModifierList,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
        equals_greater_than_token: Node,
        body: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
            || equals_greater_than_token != node.equals_greater_than_token(self.ast)
            || body != node.body(self.ast)
        {
            return update_node(
                self.ast,
                self.new_arrow_function(
                    modifiers,
                    type_parameters,
                    parameters,
                    type_node,
                    equals_greater_than_token,
                    body,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4044 UpdateFunctionExpression
    pub fn update_function_expression(
        &self,
        node: Node,
        modifiers: ModifierList,
        asterisk_token: Node,
        name: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
        body: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || asterisk_token != node.asterisk_token(self.ast)
            || name != node.name(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
            || body != node.body(self.ast)
        {
            return update_node(
                self.ast,
                self.new_function_expression(
                    modifiers,
                    asterisk_token,
                    name,
                    type_parameters,
                    parameters,
                    type_node,
                    body,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4095 UpdateAsExpression
    pub fn update_as_expression(&self, node: Node, expression: Node, type_node: Node) -> Node {
        if expression != node.expression(self.ast) || type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_as_expression(expression, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4135 UpdateSatisfiesExpression
    pub fn update_satisfies_expression(
        &self,
        node: Node,
        expression: Node,
        type_node: Node,
    ) -> Node {
        if expression != node.expression(self.ast) || type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_satisfies_expression(expression, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4182 UpdateConditionalExpression
    pub fn update_conditional_expression(
        &self,
        node: Node,
        condition: Node,
        question_token: Node,
        when_true: Node,
        colon_token: Node,
        when_false: Node,
    ) -> Node {
        if condition != node.condition(self.ast)
            || question_token != node.question_token(self.ast)
            || when_true != node.when_true(self.ast)
            || colon_token != node.colon_token(self.ast)
            || when_false != node.when_false(self.ast)
        {
            return update_node(
                self.ast,
                self.new_conditional_expression(
                    condition,
                    question_token,
                    when_true,
                    colon_token,
                    when_false,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4240 UpdatePropertyAccessExpression
    pub fn update_property_access_expression(
        &self,
        node: Node,
        expression: Node,
        question_dot_token: Node,
        name: Node,
        flags: NodeFlags,
    ) -> Node {
        if expression != node.expression(self.ast)
            || question_dot_token != node.question_dot_token(self.ast)
            || name != node.name(self.ast)
            || flags != node.flags(self.ast)
        {
            return update_node(
                self.ast,
                self.new_property_access_expression(expression, question_dot_token, name, flags),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4290 UpdateElementAccessExpression
    pub fn update_element_access_expression(
        &self,
        node: Node,
        expression: Node,
        question_dot_token: Node,
        argument_expression: Node,
        flags: NodeFlags,
    ) -> Node {
        if expression != node.expression(self.ast)
            || question_dot_token != node.question_dot_token(self.ast)
            || argument_expression != node.argument_expression(self.ast)
            || flags != node.flags(self.ast)
        {
            return update_node(
                self.ast,
                self.new_element_access_expression(
                    expression,
                    question_dot_token,
                    argument_expression,
                    flags,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4344 UpdateCallExpression
    pub fn update_call_expression(
        &self,
        node: Node,
        expression: Node,
        question_dot_token: Node,
        type_arguments: NodeList,
        arguments: NodeList,
        flags: NodeFlags,
    ) -> Node {
        if expression != node.expression(self.ast)
            || question_dot_token != node.question_dot_token(self.ast)
            || type_arguments != node.type_argument_list(self.ast)
            || arguments != node.argument_list(self.ast)
            || flags != node.flags(self.ast)
        {
            return update_node(
                self.ast,
                self.new_call_expression(
                    expression,
                    question_dot_token,
                    type_arguments,
                    arguments,
                    flags,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4390 UpdateNewExpression
    pub fn update_new_expression(
        &self,
        node: Node,
        expression: Node,
        type_arguments: NodeList,
        arguments: NodeList,
    ) -> Node {
        if expression != node.expression(self.ast)
            || type_arguments != node.type_argument_list(self.ast)
            || arguments != node.argument_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_new_expression(expression, type_arguments, arguments),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4432 UpdateMetaProperty
    pub fn update_meta_property(&self, node: Node, keyword_token: SyntaxKind, name: Node) -> Node {
        if keyword_token != node.keyword_token(self.ast) || name != node.name(self.ast) {
            return update_node(
                self.ast,
                self.new_meta_property(keyword_token, name),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4476 UpdateNonNullExpression
    pub fn update_non_null_expression(
        &self,
        node: Node,
        expression: Node,
        flags: NodeFlags,
    ) -> Node {
        if expression != node.expression(self.ast) || flags != node.flags(self.ast) {
            return update_node(
                self.ast,
                self.new_non_null_expression(expression, flags),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4514 UpdateSpreadElement
    pub fn update_spread_element(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_spread_element(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4555 UpdateTemplateExpression
    pub fn update_template_expression(
        &self,
        node: Node,
        head: Node,
        template_spans: NodeList,
    ) -> Node {
        if head != node.head(self.ast) || template_spans != node.template_spans(self.ast) {
            return update_node(
                self.ast,
                self.new_template_expression(head, template_spans),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4600 UpdateTemplateSpan
    pub fn update_template_span(&self, node: Node, expression: Node, literal: Node) -> Node {
        if expression != node.expression(self.ast) || literal != node.literal(self.ast) {
            return update_node(
                self.ast,
                self.new_template_span(expression, literal),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4652 UpdateTaggedTemplateExpression
    pub fn update_tagged_template_expression(
        &self,
        node: Node,
        tag: Node,
        question_dot_token: Node,
        type_arguments: NodeList,
        template: Node,
        flags: NodeFlags,
    ) -> Node {
        if tag != node.tag(self.ast)
            || question_dot_token != node.question_dot_token(self.ast)
            || type_arguments != node.type_argument_list(self.ast)
            || template != node.template(self.ast)
            || flags != node.flags(self.ast)
        {
            return update_node(
                self.ast,
                self.new_tagged_template_expression(
                    tag,
                    question_dot_token,
                    type_arguments,
                    template,
                    flags,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4693 UpdateParenthesizedExpression
    pub fn update_parenthesized_expression(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_parenthesized_expression(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4738 UpdateArrayLiteralExpression
    pub fn update_array_literal_expression(
        &self,
        node: Node,
        elements: NodeList,
        multi_line: bool,
    ) -> Node {
        if elements != node.element_list(self.ast) || multi_line != node.multi_line(self.ast) {
            return update_node(
                self.ast,
                self.new_array_literal_expression(elements, multi_line),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4784 UpdateObjectLiteralExpression
    pub fn update_object_literal_expression(
        &self,
        node: Node,
        properties: NodeList,
        multi_line: bool,
    ) -> Node {
        if properties != node.property_list(self.ast) || multi_line != node.multi_line(self.ast) {
            return update_node(
                self.ast,
                self.new_object_literal_expression(properties, multi_line),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4828 UpdateSpreadAssignment
    pub fn update_spread_assignment(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_spread_assignment(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4875 UpdatePropertyAssignment
    pub fn update_property_assignment(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        postfix_token: Node,
        initializer: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || postfix_token != node.postfix_token(self.ast)
            || initializer != node.initializer(self.ast)
        {
            return update_node(
                self.ast,
                self.new_property_assignment(modifiers, name, postfix_token, initializer),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4932 UpdateShorthandPropertyAssignment
    pub fn update_shorthand_property_assignment(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        postfix_token: Node,
        equals_token: Node,
        object_assignment_initializer: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || postfix_token != node.postfix_token(self.ast)
            || equals_token != node.equals_token(self.ast)
            || object_assignment_initializer != node.object_assignment_initializer(self.ast)
        {
            return update_node(
                self.ast,
                self.new_shorthand_property_assignment(
                    modifiers,
                    name,
                    postfix_token,
                    equals_token,
                    object_assignment_initializer,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:4979 UpdateDeleteExpression
    pub fn update_delete_expression(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_delete_expression(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5021 UpdateTypeOfExpression
    pub fn update_type_of_expression(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_type_of_expression(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5063 UpdateVoidExpression
    pub fn update_void_expression(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_void_expression(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5105 UpdateAwaitExpression
    pub fn update_await_expression(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_await_expression(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5145 UpdateTypeAssertion
    pub fn update_type_assertion(&self, node: Node, type_node: Node, expression: Node) -> Node {
        if type_node != node.type_(self.ast) || expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_type_assertion(type_node, expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5212 UpdateUnionTypeNode
    pub fn update_union_type_node(&self, node: Node, types: NodeList) -> Node {
        if types != node.types(self.ast) {
            return update_node(
                self.ast,
                self.new_union_type_node(types),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5249 UpdateIntersectionTypeNode
    pub fn update_intersection_type_node(&self, node: Node, types: NodeList) -> Node {
        if types != node.types(self.ast) {
            return update_node(
                self.ast,
                self.new_intersection_type_node(types),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5294 UpdateConditionalTypeNode
    pub fn update_conditional_type_node(
        &self,
        node: Node,
        check_type: Node,
        extends_type: Node,
        true_type: Node,
        false_type: Node,
    ) -> Node {
        if check_type != node.check_type(self.ast)
            || extends_type != node.extends_type(self.ast)
            || true_type != node.true_type(self.ast)
            || false_type != node.false_type(self.ast)
        {
            return update_node(
                self.ast,
                self.new_conditional_type_node(check_type, extends_type, true_type, false_type),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5337 UpdateTypeOperatorNode
    pub fn update_type_operator_node(
        &self,
        node: Node,
        operator: SyntaxKind,
        type_node: Node,
    ) -> Node {
        if operator != node.operator(self.ast) || type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_type_operator_node(operator, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5375 UpdateInferTypeNode
    pub fn update_infer_type_node(&self, node: Node, type_parameter: Node) -> Node {
        if type_parameter != node.type_parameter(self.ast) {
            return update_node(
                self.ast,
                self.new_infer_type_node(type_parameter),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5413 UpdateArrayTypeNode
    pub fn update_array_type_node(&self, node: Node, element_type: Node) -> Node {
        if element_type != node.element_type(self.ast) {
            return update_node(
                self.ast,
                self.new_array_type_node(element_type),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5453 UpdateIndexedAccessTypeNode
    pub fn update_indexed_access_type_node(
        &self,
        node: Node,
        object_type: Node,
        index_type: Node,
    ) -> Node {
        if object_type != node.object_type(self.ast) || index_type != node.index_type(self.ast) {
            return update_node(
                self.ast,
                self.new_indexed_access_type_node(object_type, index_type),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5492 UpdateTypeReferenceNode
    pub fn update_type_reference_node(
        &self,
        node: Node,
        type_name: Node,
        type_arguments: NodeList,
    ) -> Node {
        if type_name != node.type_name(self.ast)
            || type_arguments != node.type_argument_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_type_reference_node(type_name, type_arguments),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5533 UpdateExpressionWithTypeArguments
    pub fn update_expression_with_type_arguments(
        &self,
        node: Node,
        expression: Node,
        type_arguments: NodeList,
    ) -> Node {
        if expression != node.expression(self.ast)
            || type_arguments != node.type_argument_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_expression_with_type_arguments(expression, type_arguments),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5571 UpdateLiteralTypeNode
    pub fn update_literal_type_node(&self, node: Node, literal: Node) -> Node {
        if literal != node.literal(self.ast) {
            return update_node(
                self.ast,
                self.new_literal_type_node(literal),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5634 UpdateTypePredicateNode
    pub fn update_type_predicate_node(
        &self,
        node: Node,
        asserts_modifier: Node,
        parameter_name: Node,
        type_node: Node,
    ) -> Node {
        if asserts_modifier != node.asserts_modifier(self.ast)
            || parameter_name != node.parameter_name(self.ast)
            || type_node != node.type_(self.ast)
        {
            return update_node(
                self.ast,
                self.new_type_predicate_node(asserts_modifier, parameter_name, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5675 UpdateImportAttribute
    pub fn update_import_attribute(&self, node: Node, name: Node, value: Node) -> Node {
        if name != node.name(self.ast) || value != node.value(self.ast) {
            return update_node(
                self.ast,
                self.new_import_attribute(name, value),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5727 UpdateImportAttributes
    pub fn update_import_attributes(
        &self,
        node: Node,
        token: SyntaxKind,
        attributes: NodeList,
        multi_line: bool,
    ) -> Node {
        if token != node.token(self.ast)
            || attributes != import_attributes_list(self.ast, node)
            || multi_line != node.multi_line(self.ast)
        {
            return update_node(
                self.ast,
                self.new_import_attributes(token, attributes, multi_line),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5770 UpdateTypeQueryNode
    pub fn update_type_query_node(
        &self,
        node: Node,
        expr_name: Node,
        type_arguments: NodeList,
    ) -> Node {
        if expr_name != node.expr_name(self.ast)
            || type_arguments != node.type_argument_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_type_query_node(expr_name, type_arguments),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5820 UpdateMappedTypeNode
    pub fn update_mapped_type_node(
        &self,
        node: Node,
        readonly_token: Node,
        type_parameter: Node,
        name_type: Node,
        question_token: Node,
        type_node: Node,
        members: NodeList,
    ) -> Node {
        if readonly_token != node.readonly_token(self.ast)
            || type_parameter != node.type_parameter(self.ast)
            || name_type != node.name_type(self.ast)
            || question_token != node.question_token(self.ast)
            || type_node != node.type_(self.ast)
            || members != node.member_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_mapped_type_node(
                    readonly_token,
                    type_parameter,
                    name_type,
                    question_token,
                    type_node,
                    members,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5864 UpdateTypeLiteralNode
    pub fn update_type_literal_node(&self, node: Node, members: NodeList) -> Node {
        if members != node.member_list(self.ast) {
            return update_node(
                self.ast,
                self.new_type_literal_node(members),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5902 UpdateTupleTypeNode
    pub fn update_tuple_type_node(&self, node: Node, elements: NodeList) -> Node {
        if elements != node.element_list(self.ast) {
            return update_node(
                self.ast,
                self.new_tuple_type_node(elements),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5947 UpdateNamedTupleMember
    pub fn update_named_tuple_member(
        &self,
        node: Node,
        dot_dot_dot_token: Node,
        name: Node,
        question_token: Node,
        type_node: Node,
    ) -> Node {
        if dot_dot_dot_token != node.dot_dot_dot_token(self.ast)
            || name != node.name(self.ast)
            || question_token != node.question_token(self.ast)
            || type_node != node.type_(self.ast)
        {
            return update_node(
                self.ast,
                self.new_named_tuple_member(dot_dot_dot_token, name, question_token, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:5992 UpdateOptionalTypeNode
    pub fn update_optional_type_node(&self, node: Node, type_node: Node) -> Node {
        if type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_optional_type_node(type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:6030 UpdateRestTypeNode
    pub fn update_rest_type_node(&self, node: Node, type_node: Node) -> Node {
        if type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_rest_type_node(type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:6068 UpdateParenthesizedTypeNode
    pub fn update_parenthesized_type_node(&self, node: Node, type_node: Node) -> Node {
        if type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_parenthesized_type_node(type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:6107 UpdateFunctionTypeNode
    pub fn update_function_type_node(
        &self,
        node: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
    ) -> Node {
        if type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
        {
            return update_node(
                self.ast,
                self.new_function_type_node(type_parameters, parameters, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:6147 UpdateConstructorTypeNode
    pub fn update_constructor_type_node(
        &self,
        node: Node,
        modifiers: ModifierList,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
        {
            return update_node(
                self.ast,
                self.new_constructor_type_node(modifiers, type_parameters, parameters, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:6268 UpdateTemplateLiteralTypeNode
    pub fn update_template_literal_type_node(
        &self,
        node: Node,
        head: Node,
        template_spans: NodeList,
    ) -> Node {
        if head != node.head(self.ast) || template_spans != node.template_spans(self.ast) {
            return update_node(
                self.ast,
                self.new_template_literal_type_node(head, template_spans),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:6308 UpdateTemplateLiteralTypeSpan
    pub fn update_template_literal_type_span(
        &self,
        node: Node,
        type_node: Node,
        literal: Node,
    ) -> Node {
        if type_node != node.type_(self.ast) || literal != node.literal(self.ast) {
            return update_node(
                self.ast,
                self.new_template_literal_type_span(type_node, literal),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:6350 UpdateSyntheticExpression
    pub fn update_synthetic_expression(
        &self,
        node: Node,
        type_node: TypeId,
        is_spread: bool,
        tuple_name_source: Node,
    ) -> Node {
        if type_node != synthetic_expression_type(self.ast, node)
            || is_spread != node.is_spread(self.ast)
            || tuple_name_source != node.tuple_name_source(self.ast)
        {
            return update_node(
                self.ast,
                self.new_synthetic_expression(type_node, is_spread, tuple_name_source),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:6388 UpdatePartiallyEmittedExpression
    pub fn update_partially_emitted_expression(&self, node: Node, expression: Node) -> Node {
        if expression != node.expression(self.ast) {
            return update_node(
                self.ast,
                self.new_partially_emitted_expression(expression),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:6919 UpdateSyntaxList
    // PORT: Go `core.Same` (slice identity) becomes element equality. The visitor passes the
    // unchanged children when `core.SameMap` would return the original slice.
    pub fn update_syntax_list(&self, node: Node, children: &[Node]) -> Node {
        if children != syntax_list_children(self.ast, node).as_slice() {
            return update_node(self.ast, self.new_syntax_list(children), node, self.hooks());
        }
        node
    }

    // Go: ast/ast_generated.go:6960 UpdateJSDoc
    pub fn update_js_doc(&self, node: Node, comment: NodeList, tags: NodeList) -> Node {
        if comment != node.comment(self.ast) || tags != node.tags(self.ast) {
            return update_node(self.ast, self.new_js_doc(comment, tags), node, self.hooks());
        }
        node
    }

    // Go: ast/ast_generated.go:6998 UpdateJSDocTypeExpression
    pub fn update_js_doc_type_expression(&self, node: Node, type_node: Node) -> Node {
        if type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_type_expression(type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7036 UpdateJSDocNonNullableType
    pub fn update_js_doc_non_nullable_type(&self, node: Node, type_node: Node) -> Node {
        if type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_non_nullable_type(type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7074 UpdateJSDocNullableType
    pub fn update_js_doc_nullable_type(&self, node: Node, type_node: Node) -> Node {
        if type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_nullable_type(type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7133 UpdateJSDocVariadicType
    pub fn update_js_doc_variadic_type(&self, node: Node, type_node: Node) -> Node {
        if type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_variadic_type(type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7171 UpdateJSDocOptionalType
    pub fn update_js_doc_optional_type(&self, node: Node, type_node: Node) -> Node {
        if type_node != node.type_(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_optional_type(type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7211 UpdateJSDocTypeTag
    pub fn update_js_doc_type_tag(
        &self,
        node: Node,
        tag_name: Node,
        type_expression: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || type_expression != node.type_expression(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_type_tag(tag_name, type_expression, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7249 UpdateJSDocUnknownTag
    pub fn update_js_doc_unknown_tag(&self, node: Node, tag_name: Node, comment: NodeList) -> Node {
        if tag_name != node.tag_name(self.ast) || comment != node.comment(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_unknown_tag(tag_name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7291 UpdateJSDocTemplateTag
    pub fn update_js_doc_template_tag(
        &self,
        node: Node,
        tag_name: Node,
        constraint: Node,
        type_parameters: NodeList,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || constraint != node.constraint(self.ast)
            || type_parameters != node.type_parameter_list(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_template_tag(tag_name, constraint, type_parameters, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7334 UpdateJSDocReturnTag
    pub fn update_js_doc_return_tag(
        &self,
        node: Node,
        tag_name: Node,
        type_expression: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || type_expression != node.type_expression(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_return_tag(tag_name, type_expression, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7372 UpdateJSDocPublicTag
    pub fn update_js_doc_public_tag(&self, node: Node, tag_name: Node, comment: NodeList) -> Node {
        if tag_name != node.tag_name(self.ast) || comment != node.comment(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_public_tag(tag_name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7410 UpdateJSDocPrivateTag
    pub fn update_js_doc_private_tag(&self, node: Node, tag_name: Node, comment: NodeList) -> Node {
        if tag_name != node.tag_name(self.ast) || comment != node.comment(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_private_tag(tag_name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7448 UpdateJSDocProtectedTag
    pub fn update_js_doc_protected_tag(
        &self,
        node: Node,
        tag_name: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast) || comment != node.comment(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_protected_tag(tag_name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7486 UpdateJSDocReadonlyTag
    pub fn update_js_doc_readonly_tag(
        &self,
        node: Node,
        tag_name: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast) || comment != node.comment(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_readonly_tag(tag_name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7524 UpdateJSDocOverrideTag
    pub fn update_js_doc_override_tag(
        &self,
        node: Node,
        tag_name: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast) || comment != node.comment(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_override_tag(tag_name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7562 UpdateJSDocDeprecatedTag
    pub fn update_js_doc_deprecated_tag(
        &self,
        node: Node,
        tag_name: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast) || comment != node.comment(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_deprecated_tag(tag_name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7602 UpdateJSDocSeeTag
    pub fn update_js_doc_see_tag(
        &self,
        node: Node,
        tag_name: Node,
        name_expression: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || name_expression != node.name_expression(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_see_tag(tag_name, name_expression, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7642 UpdateJSDocImplementsTag
    pub fn update_js_doc_implements_tag(
        &self,
        node: Node,
        tag_name: Node,
        class_name: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || class_name != node.class_name(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_implements_tag(tag_name, class_name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7682 UpdateJSDocAugmentsTag
    pub fn update_js_doc_augments_tag(
        &self,
        node: Node,
        tag_name: Node,
        class_name: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || class_name != node.class_name(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_augments_tag(tag_name, class_name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7722 UpdateJSDocSatisfiesTag
    pub fn update_js_doc_satisfies_tag(
        &self,
        node: Node,
        tag_name: Node,
        type_expression: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || type_expression != node.type_expression(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_satisfies_tag(tag_name, type_expression, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7762 UpdateJSDocThrowsTag
    pub fn update_js_doc_throws_tag(
        &self,
        node: Node,
        tag_name: Node,
        type_expression: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || type_expression != node.type_expression(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_throws_tag(tag_name, type_expression, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7802 UpdateJSDocThisTag
    pub fn update_js_doc_this_tag(
        &self,
        node: Node,
        tag_name: Node,
        type_expression: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || type_expression != node.type_expression(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_this_tag(tag_name, type_expression, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7846 UpdateJSDocImportTag
    pub fn update_js_doc_import_tag(
        &self,
        node: Node,
        tag_name: Node,
        import_clause: Node,
        module_specifier: Node,
        attributes: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || import_clause != node.import_clause(self.ast)
            || module_specifier != node.module_specifier(self.ast)
            || attributes != node.attributes(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_import_tag(
                    tag_name,
                    import_clause,
                    module_specifier,
                    attributes,
                    comment,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7892 UpdateJSDocCallbackTag
    pub fn update_js_doc_callback_tag(
        &self,
        node: Node,
        tag_name: Node,
        type_expression: Node,
        name: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || type_expression != node.type_expression(self.ast)
            || name != node.name(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_callback_tag(tag_name, type_expression, name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7939 UpdateJSDocOverloadTag
    pub fn update_js_doc_overload_tag(
        &self,
        node: Node,
        tag_name: Node,
        type_expression: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || type_expression != node.type_expression(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_overload_tag(tag_name, type_expression, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:7981 UpdateJSDocTypedefTag
    pub fn update_js_doc_typedef_tag(
        &self,
        node: Node,
        tag_name: Node,
        type_expression: Node,
        name: Node,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || type_expression != node.type_expression(self.ast)
            || name != node.name(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_typedef_tag(tag_name, type_expression, name, comment),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8029 UpdateJSDocSignature
    pub fn update_js_doc_signature(
        &self,
        node: Node,
        type_parameters: NodeList,
        parameters: NodeList,
        type_node: Node,
    ) -> Node {
        if type_parameters != node.type_parameter_list(self.ast)
            || parameters != node.parameter_list(self.ast)
            || type_node != node.type_(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_signature(type_parameters, parameters, type_node),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8067 UpdateJSDocNameReference
    pub fn update_js_doc_name_reference(&self, node: Node, name: Node) -> Node {
        if name != node.name(self.ast) {
            return update_node(
                self.ast,
                self.new_js_doc_name_reference(name),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8130 UpdateModuleDeclaration
    pub fn update_module_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        keyword: SyntaxKind,
        name: Node,
        attributes: Node,
        body: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || keyword != node.keyword(self.ast)
            || name != node.name(self.ast)
            || attributes != node.attributes(self.ast)
            || body != node.body(self.ast)
        {
            return update_node(
                self.ast,
                self.new_module_declaration(modifiers, keyword, name, attributes, body),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8184 UpdateImportEqualsDeclaration
    pub fn update_import_equals_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        is_type_only: bool,
        name: Node,
        module_reference: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || is_type_only != node.is_type_only(self.ast)
            || name != node.name(self.ast)
            || module_reference != node.module_reference(self.ast)
        {
            return update_node(
                self.ast,
                self.new_import_equals_declaration(modifiers, is_type_only, name, module_reference),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8236 UpdateExportDeclaration
    pub fn update_export_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        is_type_only: bool,
        export_clause: Node,
        module_specifier: Node,
        attributes: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || is_type_only != node.is_type_only(self.ast)
            || export_clause != node.export_clause(self.ast)
            || module_specifier != node.module_specifier(self.ast)
            || attributes != node.attributes(self.ast)
        {
            return update_node(
                self.ast,
                self.new_export_declaration(
                    modifiers,
                    is_type_only,
                    export_clause,
                    module_specifier,
                    attributes,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8284 UpdateImportTypeNode
    pub fn update_import_type_node(
        &self,
        node: Node,
        is_type_of: bool,
        argument: Node,
        attributes: Node,
        qualifier: Node,
        type_arguments: NodeList,
    ) -> Node {
        if is_type_of != node.is_type_of(self.ast)
            || argument != node.argument(self.ast)
            || attributes != node.attributes(self.ast)
            || qualifier != node.qualifier(self.ast)
            || type_arguments != node.type_argument_list(self.ast)
        {
            return update_node(
                self.ast,
                self.new_import_type_node(
                    is_type_of,
                    argument,
                    attributes,
                    qualifier,
                    type_arguments,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8332 UpdateImportClause
    pub fn update_import_clause(
        &self,
        node: Node,
        phase_modifier: SyntaxKind,
        name: Node,
        named_bindings: Node,
    ) -> Node {
        if phase_modifier != node.phase_modifier(self.ast)
            || name != node.name(self.ast)
            || named_bindings != node.named_bindings(self.ast)
        {
            return update_node(
                self.ast,
                self.new_import_clause(phase_modifier, name, named_bindings),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8381 UpdateImportSpecifier
    pub fn update_import_specifier(
        &self,
        node: Node,
        is_type_only: bool,
        property_name: Node,
        name: Node,
    ) -> Node {
        if is_type_only != node.is_type_only(self.ast)
            || property_name != node.property_name(self.ast)
            || name != node.name(self.ast)
        {
            return update_node(
                self.ast,
                self.new_import_specifier(is_type_only, property_name, name),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8448 UpdateJSDocLink
    // PORT: Go `text []string` and `core.Same`; astdata stores the link text as one string, compared by value.
    pub fn update_js_doc_link(&self, node: Node, name: Node, text: &str) -> Node {
        if name != node.name(self.ast) || text != node.text(self.ast) {
            // PORT: Go passes the `[]string` text; here the one joined string.
            return update_node(
                self.ast,
                self.new_js_doc_link(name, vec![text.to_string()]),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8492 UpdateJSDocLinkPlain
    // PORT: Go `text []string` and `core.Same`; astdata stores the link text as one string, compared by value.
    pub fn update_js_doc_link_plain(&self, node: Node, name: Node, text: &str) -> Node {
        if name != node.name(self.ast) || text != node.text(self.ast) {
            // PORT: Go passes the `[]string` text; here the one joined string.
            return update_node(
                self.ast,
                self.new_js_doc_link_plain(name, vec![text.to_string()]),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8536 UpdateJSDocLinkCode
    // PORT: Go `text []string` and `core.Same`; astdata stores the link text as one string, compared by value.
    pub fn update_js_doc_link_code(&self, node: Node, name: Node, text: &str) -> Node {
        if name != node.name(self.ast) || text != node.text(self.ast) {
            // PORT: Go passes the `[]string` text; here the one joined string.
            return update_node(
                self.ast,
                self.new_js_doc_link_code(name, vec![text.to_string()]),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8588 UpdateTypeParameterDeclaration
    pub fn update_type_parameter_declaration(
        &self,
        node: Node,
        modifiers: ModifierList,
        name: Node,
        constraint: Node,
        expression: Node,
        default_type: Node,
    ) -> Node {
        if modifiers != node.modifiers(self.ast)
            || name != node.name(self.ast)
            || constraint != node.constraint(self.ast)
            || expression != node.expression(self.ast)
            || default_type != node.default_type(self.ast)
        {
            return update_node(
                self.ast,
                self.new_type_parameter_declaration(
                    modifiers,
                    name,
                    constraint,
                    expression,
                    default_type,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8636 UpdateSyntheticReferenceExpression
    pub fn update_synthetic_reference_expression(
        &self,
        node: Node,
        expression: Node,
        this_arg: Node,
    ) -> Node {
        if expression != node.expression(self.ast) || this_arg != node.this_arg(self.ast) {
            return update_node(
                self.ast,
                self.new_synthetic_reference_expression(expression, this_arg),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8682 UpdateJSDocTypeLiteral
    // PORT: Go `core.Same` (slice identity) becomes element equality. The visitor passes the
    // unchanged children when `core.SameMap` would return the original slice.
    pub fn update_js_doc_type_literal(
        &self,
        node: Node,
        jsdoc_property_tags: &[Node],
        is_array_type: bool,
    ) -> Node {
        if jsdoc_property_tags != node.js_doc_property_tags(self.ast).as_slice()
            || is_array_type != node.is_array_type(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_type_literal(jsdoc_property_tags, is_array_type),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast_generated.go:8734 UpdateJSDocParameterOrPropertyTag
    pub fn update_js_doc_parameter_or_property_tag(
        &self,
        node: Node,
        tag_name: Node,
        name: Node,
        is_bracketed: bool,
        type_expression: Node,
        is_name_first: bool,
        comment: NodeList,
    ) -> Node {
        if tag_name != node.tag_name(self.ast)
            || name != node.name(self.ast)
            || is_bracketed != node.is_bracketed(self.ast)
            || type_expression != node.type_expression(self.ast)
            || is_name_first != node.is_name_first(self.ast)
            || comment != node.comment(self.ast)
        {
            return update_node(
                self.ast,
                self.new_js_doc_parameter_or_property_tag(
                    node.kind(self.ast),
                    tag_name,
                    name,
                    is_bracketed,
                    type_expression,
                    is_name_first,
                    comment,
                ),
                node,
                self.hooks(),
            );
        }
        node
    }

    // Go: ast/ast.go:2752 UpdateSourceFile
    pub fn update_source_file(
        &self,
        node: Node,
        statements: NodeList,
        end_of_file_token: Node,
    ) -> Node {
        if statements != node.statement_list(self.ast)
            || end_of_file_token != node.end_of_file_token(self.ast)
        {
            let updated = self.new_source_file_from(node, statements, end_of_file_token);
            return update_node(self.ast, updated, node, self.hooks());
        }
        node
    }
}

/// Go `node.AsImportAttributes().Attributes`.
// PORT: `Node::attribute_list` returns the same handle but gives NIL for other
// kinds; Go panics in `AsImportAttributes`, and here that latches an internal
// error (nil).
pub(crate) fn import_attributes_list(ast: &Ast, node: Node) -> NodeList {
    crate::ast::synthetic::list_of!(ast, node, |d| match d {
        crate::astdata::NodeData::ImportAttributes(d) => Some(Some(AnyList::Nodes(&d.attributes))),
        _ => None,
    })
    .unwrap_or_else(|| {
        ast.fail("AsImportAttributes called on another kind");
        NodeList::NIL
    })
}
