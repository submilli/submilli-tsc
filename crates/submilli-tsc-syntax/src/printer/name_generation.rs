//! Generated names and their scopes.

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

use crate::prelude::*;

impl<'a> Printer<'a> {
    //
    // Name Generation
    //

    // Go: printer/printer.go:6020 shouldReuseTempVariableScope
    pub(crate) fn should_reuse_temp_variable_scope(&self, node: Node) -> bool {
        node.is_some()
            && self
                .emit_context
                .emit_flags(node)
                .intersects(EmitFlags::REUSE_TEMP_VARIABLE_SCOPE)
    }

    // Go: printer/printer.go:6024 pushNameGenerationScope
    pub(crate) fn push_name_generation_scope(&mut self, node: Node) {
        let reuse = self.should_reuse_temp_variable_scope(node);
        self.name_generator.push_scope(reuse);
    }

    // Go: printer/printer.go:6028 popNameGenerationScope
    pub(crate) fn pop_name_generation_scope(&mut self, node: Node) {
        let reuse = self.should_reuse_temp_variable_scope(node);
        self.name_generator.pop_scope(reuse);
    }

    // Go: printer/printer.go:6032 generateAllNames
    pub(crate) fn generate_all_names(&mut self, nodes: NodeList) {
        if nodes.is_nil() {
            return;
        }
        for node in nodes.nodes(self.ast) {
            self.generate_names(node);
        }
    }

    // Go: printer/printer.go:6041 generateNames
    pub(crate) fn generate_names(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }

        match node.kind(self.ast) {
            SyntaxKind::Block | SyntaxKind::CaseClause | SyntaxKind::DefaultClause => {
                self.generate_all_names(node.statement_list(self.ast));
            }
            SyntaxKind::LabeledStatement
            | SyntaxKind::WithStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::WhileStatement => {
                self.generate_names(node.statement(self.ast));
            }
            SyntaxKind::IfStatement => {
                self.generate_names(node.then_statement(self.ast));
                self.generate_names(node.else_statement(self.ast));
            }
            SyntaxKind::ForStatement | SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement => {
                self.generate_names(node.initializer(self.ast));
                self.generate_names(node.statement(self.ast));
            }
            SyntaxKind::SwitchStatement => {
                self.generate_names(node.case_block(self.ast));
            }
            SyntaxKind::CaseBlock => {
                self.generate_all_names(node.clauses(self.ast));
            }
            SyntaxKind::TryStatement => {
                self.generate_names(node.try_block(self.ast));
                self.generate_names(node.catch_clause(self.ast));
                // SUBMILLI INTERVENTION (O-96): the later catch clauses'
                // names too (none in `pin` mode); Go:
                // printer/namegenerator.go:generateNames
                self.generate_all_names(node.later_catch_clauses(self.ast));
                self.generate_names(node.finally_block(self.ast));
            }
            SyntaxKind::CatchClause => {
                self.generate_names(node.variable_declaration(self.ast));
                self.generate_names(node.block(self.ast));
            }
            SyntaxKind::VariableStatement => {
                self.generate_names(node.declaration_list(self.ast));
            }
            SyntaxKind::VariableDeclarationList => {
                self.generate_all_names(node.declarations(self.ast));
            }
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::BindingElement
            | SyntaxKind::ClassDeclaration => {
                self.generate_name_if_needed(node.name(self.ast));
            }
            SyntaxKind::FunctionDeclaration => {
                self.generate_name_if_needed(node.name(self.ast));
                if self.should_reuse_temp_variable_scope(node) {
                    self.generate_all_names(node.parameter_list(self.ast));
                    self.generate_names(node.body(self.ast));
                }
            }
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern => {
                self.generate_all_names(node.element_list(self.ast));
            }
            SyntaxKind::ImportDeclaration => {
                self.generate_names(node.import_clause(self.ast));
            }
            SyntaxKind::ImportClause => {
                self.generate_name_if_needed(node.name(self.ast));
                self.generate_names(node.named_bindings(self.ast));
            }
            SyntaxKind::NamespaceImport | SyntaxKind::NamespaceExport => {
                self.generate_name_if_needed(node.name(self.ast));
            }
            SyntaxKind::NamedImports => {
                self.generate_all_names(node.element_list(self.ast));
            }
            SyntaxKind::ImportSpecifier => {
                let property_name = node.property_name(self.ast);
                if property_name.is_some() {
                    self.generate_name_if_needed(property_name);
                } else {
                    self.generate_name_if_needed(node.name(self.ast));
                }
            }
            _ => {}
        }
    }

    // Go: printer/printer.go:6101 generateAllMemberNames
    pub(crate) fn generate_all_member_names(&mut self, nodes: NodeList) {
        if nodes.is_nil() {
            return;
        }
        // PERF: printfast1. With no auto-generate record, every
        // `generateName` of this walk only reads the text of a name and
        // drops it (see `generate_name`), so the walk changes nothing. The
        // walk adds no record. Type text (`typeToString`) has none.
        if !self.emit_context.has_any_auto_generate_info() {
            return;
        }
        for node in nodes.nodes(self.ast) {
            self.generate_member_names(node);
        }
    }

    // Go: printer/printer.go:6110 generateMemberNames
    pub(crate) fn generate_member_names(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }
        match node.kind(self.ast) {
            SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor => {
                self.generate_name_if_needed(node.name(self.ast));
            }
            _ => {}
        }
    }

    // Go: printer/printer.go:6127 generateNameIfNeeded
    pub(crate) fn generate_name_if_needed(&mut self, name: Node) {
        if name.is_some() {
            if is_member_name(self.ast, name) {
                self.generate_name(name);
            } else if is_binding_pattern(self.ast, name) {
                self.generate_names(name);
            }
        }
    }

    // Generate the text for a generated identifier or private identifier
    // Go: printer/printer.go:6138 generateName
    pub(crate) fn generate_name(&mut self, name: Node) {
        // PERF: printfast1. Go drops the result. For a name with no
        // auto-generate record, Go `GenerateName` (namegenerator.go:114)
        // only returns `GetTextOfNode(name)`, which changes nothing, so the
        // port does not build that string.
        if !self.emit_context.has_auto_generate_info(name) {
            return;
        }
        let _ = self.sync_name_generator().generate_name(name);
    }

    // Returns a value indicating whether a name is unique globally or within the current file.
    // Go: printer/printer.go:6143 isFileLevelUniqueNameInCurrentFile
    pub(crate) fn is_file_level_unique_name_in_current_file(
        &self,
        name: &str,
        _private_name: bool,
    ) -> bool {
        if self.current_source_file.is_some() {
            self.emit_context.is_file_level_unique_name(
                self.current_source_file,
                name,
                self.print_handlers.has_global_name.as_deref(),
            )
        } else {
            true
        }
    }
}
