//! The entry points (`emit`, `write`) and source file directives.

use crate::gostd::debug::kind_string;
use crate::prelude::*;
use crate::printer::semicolon_writer::get_trailing_semicolon_deferring_writer;

//
// Top-level nodes
//

impl<'a> Printer<'a> {
    // Go: printer.go:4612 emitShebangIfNeeded
    pub(crate) fn emit_shebang_if_needed(&mut self, node: Node) {
        if node_is_synthesized(self.ast, node) {
            return;
        }
        let shebang = get_shebang(&source_file_text(self.ast, node));
        if !shebang.is_empty() {
            self.write_comment(&shebang);
            self.write_line();
        }
    }

    // Go: printer.go:4623 emitPrologueDirectives
    pub(crate) fn emit_prologue_directives(&mut self, statements: NodeList) -> i32 {
        for (i, statement) in statements.nodes(self.ast).iter().enumerate() {
            if is_prologue_directive(self.ast, statement) {
                self.write_line();
                self.emit_statement(statement);
            } else {
                return i as i32;
            }
        }
        statements.nodes(self.ast).len() as i32
    }

    // Go: printer.go:4635 emitHelpers
    pub(crate) fn emit_helpers(&mut self, node: Node) -> bool {
        let mut helpers_emitted = false;
        let source_file = self.current_source_file;
        let should_skip = source_file != Node::NIL
            && self.emit_context.has_recorded_external_helpers(source_file);
        let mut helpers = self.emit_context.get_emit_helpers(node).to_vec();
        if !helpers.is_empty() {
            // Go: printer/printer.go:4634 slices.SortStableFunc(helpers, compareEmitHelpers)
            crate::gostd::slices::sort_stable_func(&mut helpers, |x, y| compare_emit_helpers(x, y));
            for helper in &helpers {
                if !helper.scoped {
                    if should_skip {
                        continue;
                    }
                }
                if let Some(text_callback) = &helper.text_callback {
                    // PORT: Go passes the `p.makeFileLevelOptimisticUniqueName`
                    // func value. Here a closure calls the Printer method.
                    let text = text_callback(&mut |name: &str| {
                        self.make_file_level_optimistic_unique_name(name)
                    });
                    self.write_lines(&text);
                } else {
                    self.write_lines(&helper.text);
                }
                helpers_emitted = true;
            }
        }

        helpers_emitted
    }

    // Go: printer.go:4663 emitSourceFile
    pub(crate) fn emit_source_file(&mut self, node: Node) {
        let saved_current_source_file = self.current_source_file;
        let saved_comments_disabled = self.comments_disabled;
        self.current_source_file = node;

        self.write_line();

        let statements = node.statement_list(self.ast);
        self.push_name_generation_scope(node);
        self.generate_all_names(statements);

        let mut index = 0;
        let info = source_file_parser_fields(self.ast, node);
        // PORT: Go `var state *commentState` starts nil; both branches assign it.
        let state;
        if info.script_kind != ScriptKind::JSON {
            self.emit_shebang_if_needed(node);
            index = self.emit_prologue_directives(statements);
            if !self.writer().is_at_start_of_line() {
                self.write_line();
            }
            state =
                self.emit_detached_comments_before_statement_list(node, statements.loc(self.ast));
            self.emit_helpers(node);
            if info.is_declaration_file {
                self.emit_triple_slash_directives(node);
            }
        } else {
            state =
                self.emit_detached_comments_before_statement_list(node, statements.loc(self.ast));
        }

        // !!! Emit triple-slash directives
        self.emit_list_range(
            Printer::emit_statement,
            node,
            statements,
            ListFormat::MULTI_LINE,
            index,
            -1, /*count*/
        );
        self.pop_name_generation_scope(node);
        self.emit_detached_comments_after_statement_list(node, statements.loc(self.ast), state);
        self.current_source_file = saved_current_source_file;
        self.comments_disabled = saved_comments_disabled;
    }

    // Go: printer.go:4705 emitTripleSlashDirectives
    pub(crate) fn emit_triple_slash_directives(&mut self, node: Node) {
        let info = source_file_parser_fields(self.ast, node);
        self.emit_directive("path", &info.referenced_files);
        self.emit_directive("types", &info.type_reference_directives);
        self.emit_directive("lib", &info.lib_reference_directives);
    }

    // Go: printer.go:4711 emitDirective
    pub(crate) fn emit_directive(&mut self, kind: &str, refs: &[FileReference]) {
        for ref_ in refs {
            let mut resolution_mode = String::new();
            if ref_.resolution_mode != ResolutionMode::NONE {
                resolution_mode = format!(
                    "resolution-mode=\"{}\" ",
                    if ref_.resolution_mode == ResolutionMode::ESM {
                        "import"
                    } else {
                        "require"
                    }
                );
            }
            self.write_comment(&format!(
                "/// <reference {}=\"{}\" {}{}/>",
                kind,
                ref_.file_name,
                resolution_mode,
                if ref_.preserve {
                    "preserve=\"true\" "
                } else {
                    ""
                }
            ));
            self.write_line();
        }
    }

    //
    // General
    //

    // Go: printer/printer.go:5044 Emit
    pub fn emit(&mut self, node: Node, source_file: Node) -> String {
        // ensure a reusable writer
        if self.own_writer.is_none() {
            let writer: Rc<RefCell<dyn EmitTextWriter>> = Rc::new(RefCell::new(new_text_writer(
                self.options.new_line.get_new_line_character(),
                0,
            )));
            self.own_writer = Some(writer);
        }

        let own_writer = self.own_writer.clone().expect("own writer");
        self.write_exported(node, source_file, own_writer.clone());
        let text = own_writer.borrow().string();

        own_writer.borrow_mut().clear();
        text
    }

    // Go: printer/printer.go:5057 EmitSourceFile
    // PORT: `_exported` suffix, because the unexported Go `emitSourceFile`
    // has the same snake name.
    pub fn emit_source_file_exported(&mut self, source_file: Node) -> String {
        self.emit(source_file, source_file)
    }

    // Go: printer/printer.go:5061 setSourceFile
    pub(crate) fn set_source_file(&mut self, source_file: Node) {
        self.current_source_file = source_file;
        // PERF: clear the one-entry caches of the current file (`state.rs`).
        self.current_original_cache.take();
        self.current_line_map_cache.take();
        self.current_text_cache.take();
        self.unique_helper_names = None;
        self.external_helpers_module_name = Node::NIL;
        if source_file.is_some() {
            if self
                .emit_context
                .emit_flags(self.emit_context.most_original(source_file))
                .intersects(EmitFlags::EXTERNAL_HELPERS)
            {
                self.unique_helper_names = Some(FxHashMap::default());
            }
            self.external_helpers_module_name = self
                .emit_context
                .get_external_helpers_module_name(source_file);
        }

        // !!!
    }

    // Go: printer/printer.go:5076 Write
    // PORT: `_exported` suffix, because the unexported Go `write` has the
    // same snake name.
    pub fn write_exported(
        &mut self,
        node: Node,
        source_file: Node,
        writer: Rc<RefCell<dyn EmitTextWriter>>,
    ) {
        let saved_current_source_file = self.current_source_file;
        let saved_writer = self.writer.clone();
        let saved_unique_helper_names = self.unique_helper_names.take();
        self.set_source_file(source_file);
        let mut writer = writer;
        if self.options.omit_trailing_semicolon {
            writer = get_trailing_semicolon_deferring_writer(writer);
        }
        self.writer = Some(writer);
        self.writer_mut().clear();
        // PORT: Go grows the writer buffer to the source text length when the
        // writer supports it. That only reserves capacity, so it is skipped.

        match node.kind(self.ast) {
            // Pseudo-literals
            SyntaxKind::TemplateHead => self.emit_template_head(node),
            SyntaxKind::TemplateMiddle => self.emit_template_middle(node),
            SyntaxKind::TemplateTail => self.emit_template_tail(node),

            // Identifiers
            SyntaxKind::Identifier => self.emit_identifier_name(node),

            // PrivateIdentifiers
            SyntaxKind::PrivateIdentifier => self.emit_private_identifier(node),

            // Parse tree nodes
            // Names
            SyntaxKind::QualifiedName => self.emit_qualified_name(node),
            SyntaxKind::ComputedPropertyName => self.emit_computed_property_name(node),

            // Signature elements
            SyntaxKind::TypeParameter => self.emit_type_parameter(node),
            SyntaxKind::Parameter => self.emit_parameter(node),
            SyntaxKind::Decorator => self.emit_decorator(node),

            // Type members
            SyntaxKind::PropertySignature => self.emit_property_signature(node),
            SyntaxKind::PropertyDeclaration => self.emit_property_declaration(node),
            SyntaxKind::MethodSignature => self.emit_method_signature(node),
            SyntaxKind::MethodDeclaration => self.emit_method_declaration(node),
            SyntaxKind::ClassStaticBlockDeclaration => {
                self.emit_class_static_block_declaration(node)
            }
            SyntaxKind::Constructor => self.emit_constructor(node),
            SyntaxKind::GetAccessor => self.emit_get_accessor_declaration(node),
            SyntaxKind::SetAccessor => self.emit_set_accessor_declaration(node),
            SyntaxKind::CallSignature => self.emit_call_signature(node),
            SyntaxKind::ConstructSignature => self.emit_construct_signature(node),
            SyntaxKind::IndexSignature => self.emit_index_signature(node),

            // Binding patterns
            SyntaxKind::ObjectBindingPattern => self.emit_object_binding_pattern(node),
            SyntaxKind::ArrayBindingPattern => self.emit_array_binding_pattern(node),
            SyntaxKind::BindingElement => self.emit_binding_element(node),

            // Misc
            SyntaxKind::TemplateSpan => self.emit_template_span(node),
            SyntaxKind::SemicolonClassElement => self.emit_semicolon_class_element(node),

            // Declarations (non-statement)
            SyntaxKind::VariableDeclaration => self.emit_variable_declaration(node),
            SyntaxKind::VariableDeclarationList => self.emit_variable_declaration_list(node),
            SyntaxKind::ModuleBlock => self.emit_module_block(node),
            SyntaxKind::CaseBlock => self.emit_case_block(node),
            SyntaxKind::ImportClause => self.emit_import_clause(node),
            SyntaxKind::NamespaceImport => self.emit_namespace_import(node),
            SyntaxKind::NamespaceExport => self.emit_namespace_export(node),
            SyntaxKind::NamedImports => self.emit_named_imports(node),
            SyntaxKind::ImportSpecifier => self.emit_import_specifier(node),
            SyntaxKind::NamedExports => self.emit_named_exports(node),
            SyntaxKind::ExportSpecifier => self.emit_export_specifier(node),
            SyntaxKind::ImportAttributes => self.emit_import_attributes(node),
            SyntaxKind::ImportAttribute => self.emit_import_attribute(node),

            // Module references
            SyntaxKind::ExternalModuleReference => self.emit_external_module_reference(node),

            // Clauses
            SyntaxKind::CaseClause => self.emit_case_clause(node),
            SyntaxKind::DefaultClause => self.emit_default_clause(node),
            SyntaxKind::HeritageClause => self.emit_heritage_clause(node),
            SyntaxKind::CatchClause => self.emit_catch_clause(node),

            // Property assignments
            SyntaxKind::PropertyAssignment => self.emit_property_assignment(node),
            SyntaxKind::ShorthandPropertyAssignment => {
                self.emit_shorthand_property_assignment(node)
            }
            SyntaxKind::SpreadAssignment => self.emit_spread_assignment(node),

            // Enum
            SyntaxKind::EnumMember => self.emit_enum_member(node),

            // Top-level nodes
            SyntaxKind::SourceFile => self.emit_source_file(node),

            // Transformation nodes
            SyntaxKind::NotEmittedTypeElement => self.emit_not_emitted_type_element(node),

            _ => {
                if is_type_node(self.ast, node) {
                    self.emit_type_node_outside_extends(node);
                } else if is_statement(self.ast, node) {
                    self.emit_statement(node);
                } else if is_expression(self.ast, node) {
                    self.emit_expression(node, OperatorPrecedence::LOWEST);
                } else if is_keyword_kind(node.kind(self.ast)) {
                    self.emit_keyword_node(node);
                } else if is_punctuation_kind(node.kind(self.ast)) {
                    self.emit_punctuation_node(node);
                } else if is_js_doc_kind(node.kind(self.ast)) {
                    self.emit_js_doc_node(node);
                } else {
                    panic!("unhandled Node: {}", kind_string(node.kind(self.ast)));
                }
            }
        }

        self.current_source_file = saved_current_source_file;
        self.writer = saved_writer;
        self.unique_helper_names = saved_unique_helper_names;
    }
}
