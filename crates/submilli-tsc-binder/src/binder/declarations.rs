//! Binds declarations: the dispatch of `bind`, modules, imports and exports,
//! functions, classes, enums, variables and expando assignments. The symbol
//! tables they declare into are `binder/symbols.rs`.

use submilli_tsc_core::budget::Bound;

use crate::ast::node_span;
use crate::binder::work;
use crate::prelude::*;

impl<'a> Binder<'a> {
    // Go: binder/binder.go:577 bind
    //
    // Every level of the binder's recursion passes here, so its depth is
    // bounded here (`Bound::BindDepth`, D-072): past the bound, and once the
    // program's budget holds any failure, `node` and its subtree stay
    // unbound. The binary frames bind a chain of BinaryExpressions in one
    // level.
    pub fn bind(&mut self, node: Node) -> bool {
        if node.is_nil() {
            return false;
        }
        if !self.enter_bind_level(node) {
            return false;
        }
        // Even though in the AST the jsdoc @typedef node belongs to the current node,
        // its symbol might be in the same scope with the current node's symbol. Consider:
        //
        //     /** @typedef {string | number} MyType */
        //     function foo();
        //
        // Here the current node is "foo", which is a container, but the scope of "MyType" should
        // not be inside "foo". Therefore we always bind @typedef before bind the parent node,
        // and skip binding this tag later when binding all the other jsdoc tags.

        // First we bind declaration nodes to a symbol if possible. We'll both create a symbol
        // and then potentially add the symbol to an appropriate symbol table. Possible
        // destination symbol tables are:
        //
        //  1) The 'exports' table of the current container's symbol.
        //  2) The 'members' table of the current container's symbol.
        //  3) The 'locals' table of the current container.
        //
        // However, not all symbols will end up in any of these tables. 'Anonymous' symbols
        // (like TypeLiterals for example) will not be put in any table.
        // PORT: the kind is read once. The binder never changes a node's kind.
        // PERF: query Q7-3. The property, method and accessor arms load the
        // node data once (`parsed_node_data`) and pass it on, so their field reads
        // (`postfix_token`, `modifiers`, `name`) skip the node lookup.
        let kind = node.kind(self.ast);
        // PERF: binderview1. The fields of a BinaryExpression, read once in
        // its arm below for the arm and for `bind_children_of_kind`.
        let mut binary = None;
        match kind {
            SyntaxKind::Identifier => {
                let flow = self.current_flow;
                self.node_bind.set_flow_node(node.node_id().index(), flow);
                self.check_contextual_identifier(node);
            }
            SyntaxKind::ThisKeyword | SyntaxKind::SuperKeyword => {
                if kind == SyntaxKind::ThisKeyword {
                    self.seen_this_keyword = true;
                }
                let flow = self.current_flow;
                self.node_bind.set_flow_node(node.node_id().index(), flow);
            }
            SyntaxKind::QualifiedName => {
                if self.current_flow.is_some() && self.is_part_of_type_query_charged(node) {
                    let flow = self.current_flow;
                    self.node_bind.set_flow_node(node.node_id().index(), flow);
                }
            }
            SyntaxKind::MetaProperty => {
                let flow = self.current_flow;
                self.node_bind.set_flow_node(node.node_id().index(), flow);
            }
            SyntaxKind::PrivateIdentifier => {
                self.check_private_identifier(node);
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                if self.current_flow.is_some() && is_narrowable_reference(self.ast, node) {
                    let flow = self.current_flow;
                    self.set_flow_node(node, flow);
                }
            }
            SyntaxKind::BinaryExpression => {
                binary = Some(self.bind_binary_expression_arm(node));
            }
            SyntaxKind::CatchClause => {
                self.check_strict_mode_catch_clause(node);
            }
            SyntaxKind::DeleteExpression => {
                self.check_strict_mode_delete_expression(node);
            }
            SyntaxKind::PostfixUnaryExpression => {
                self.check_strict_mode_postfix_unary_expression(node);
            }
            SyntaxKind::PrefixUnaryExpression => {
                self.check_strict_mode_prefix_unary_expression(node);
            }
            SyntaxKind::WithStatement => {
                self.check_strict_mode_with_statement(node);
            }
            SyntaxKind::LabeledStatement => {
                self.check_strict_mode_labeled_statement(node);
            }
            SyntaxKind::ThisType => {
                self.seen_this_keyword = true;
            }
            SyntaxKind::TypeParameter => {
                self.bind_type_parameter(node);
            }
            SyntaxKind::Parameter => {
                self.bind_parameter(node);
            }
            SyntaxKind::VariableDeclaration => {
                self.bind_variable_declaration_or_binding_element(node);
            }
            SyntaxKind::BindingElement => {
                let flow = self.current_flow;
                self.node_bind.set_flow_node(node.node_id().index(), flow);
                self.bind_variable_declaration_or_binding_element(node);
            }
            SyntaxKind::PropertyDeclaration | SyntaxKind::PropertySignature => {
                self.bind_property_worker(node, parsed_node_data(self.ast, node));
            }
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                self.bind_property_or_method_or_accessor(
                    node,
                    parsed_node_data(self.ast, node),
                    SymbolFlags::PROPERTY,
                    SymbolFlags::PROPERTY_EXCLUDES,
                );
            }
            SyntaxKind::EnumMember => {
                self.bind_property_or_method_or_accessor(
                    node,
                    parsed_node_data(self.ast, node),
                    SymbolFlags::ENUM_MEMBER,
                    SymbolFlags::ENUM_MEMBER_EXCLUDES,
                );
            }
            SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature
            | SyntaxKind::IndexSignature => {
                self.declare_symbol_and_add_to_symbol_table(
                    node,
                    SymbolFlags::SIGNATURE,
                    SymbolFlags::NONE,
                );
            }
            SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature => {
                let d = parsed_node_data(self.ast, node);
                let excludes = self.method_excludes(node, kind);
                self.bind_property_or_method_or_accessor(
                    node,
                    d,
                    SymbolFlags::METHOD | get_optional_symbol_flag_for_node(self.ast, node, d),
                    excludes,
                );
            }
            SyntaxKind::FunctionDeclaration => {
                self.bind_function_declaration(node);
            }
            SyntaxKind::Constructor => {
                self.declare_symbol_and_add_to_symbol_table(
                    node,
                    SymbolFlags::CONSTRUCTOR,
                    SymbolFlags::NONE,
                );
            }
            SyntaxKind::GetAccessor => {
                self.bind_property_or_method_or_accessor(
                    node,
                    parsed_node_data(self.ast, node),
                    SymbolFlags::GET_ACCESSOR,
                    SymbolFlags::GET_ACCESSOR_EXCLUDES,
                );
            }
            SyntaxKind::SetAccessor => {
                self.bind_property_or_method_or_accessor(
                    node,
                    parsed_node_data(self.ast, node),
                    SymbolFlags::SET_ACCESSOR,
                    SymbolFlags::SET_ACCESSOR_EXCLUDES,
                );
            }
            SyntaxKind::FunctionType | SyntaxKind::ConstructorType => {
                self.bind_function_or_constructor_type(node);
            }
            SyntaxKind::TypeLiteral | SyntaxKind::MappedType => {
                self.bind_anonymous_declaration(
                    node,
                    SymbolFlags::TYPE_LITERAL,
                    Name::INTERNAL_TYPE,
                );
            }
            SyntaxKind::ObjectLiteralExpression => {
                self.bind_anonymous_declaration(
                    node,
                    SymbolFlags::OBJECT_LITERAL,
                    Name::INTERNAL_OBJECT,
                );
            }
            SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction => {
                self.bind_function_expression(node);
            }
            SyntaxKind::ClassExpression | SyntaxKind::ClassDeclaration => {
                self.bind_class_like_declaration(node);
            }
            SyntaxKind::InterfaceDeclaration => {
                self.bind_block_scoped_declaration(
                    node,
                    SymbolFlags::INTERFACE,
                    SymbolFlags::INTERFACE_EXCLUDES,
                );
            }
            SyntaxKind::TypeAliasDeclaration => {
                self.bind_block_scoped_declaration(
                    node,
                    SymbolFlags::TYPE_ALIAS,
                    SymbolFlags::TYPE_ALIAS_EXCLUDES,
                );
            }
            SyntaxKind::EnumDeclaration => {
                self.bind_enum_declaration(node);
            }
            SyntaxKind::ModuleDeclaration => {
                self.bind_module_declaration(node);
            }
            SyntaxKind::ImportEqualsDeclaration
            | SyntaxKind::NamespaceImport
            | SyntaxKind::ImportSpecifier
            | SyntaxKind::ExportSpecifier => {
                self.declare_symbol_and_add_to_symbol_table(
                    node,
                    SymbolFlags::ALIAS,
                    SymbolFlags::ALIAS_EXCLUDES,
                );
            }
            SyntaxKind::NamespaceExportDeclaration => {
                self.bind_namespace_export_declaration(node);
            }
            SyntaxKind::ImportClause => {
                self.bind_import_clause(node);
            }
            SyntaxKind::ExportDeclaration => {
                self.bind_export_declaration(node);
            }
            SyntaxKind::ExportAssignment => {
                self.bind_export_assignment(node);
            }
            SyntaxKind::SourceFile => {
                self.bind_source_file_if_external_module();
            }
            _ => {}
        }
        // Then we recurse into the children of the node to bind them as well. For certain
        // symbols we do specialized work when we recurse. For example, we'll keep track of
        // the current 'container' node when it changes. This helps us know which symbol table
        // a local should go into for example. Since terminal nodes are known not to have
        // children, as an optimization we don't process those.
        let mut this_node_or_any_subnodes_has_error = self
            .node_flags(node)
            .intersects(NodeFlags::THIS_NODE_HAS_ERROR);
        if (kind as u16) > (SyntaxKind::LAST_TOKEN as u16) {
            let save_seen_parse_error = self.seen_parse_error;
            self.seen_parse_error = false;
            let container_flags = get_container_flags_of_kind(self.ast, node, kind);
            if container_flags == ContainerFlags::NONE {
                self.bind_children_of_kind(node, kind, binary.as_ref());
            } else {
                self.bind_container(node, container_flags);
            }
            if self.seen_parse_error {
                this_node_or_any_subnodes_has_error = true;
            }
            self.seen_parse_error = save_seen_parse_error;
        }
        if this_node_or_any_subnodes_has_error {
            self.add_node_flags(node, NodeFlags::THIS_NODE_OR_ANY_SUB_NODES_HAS_ERROR);
            self.seen_parse_error = true;
        }
        self.bind_depth = self.bind_depth.saturating_sub(1);
        false
    }

    /// Enters the level of `bind` for `node`: false, with nothing entered,
    /// when the level passes `Bound::BindDepth` (which latches the limit,
    /// located at `node`) or the budget holds a failure.
    // Out of line: `bind` is on the recursion of every nested node.
    #[inline(never)]
    fn enter_bind_level(&mut self, node: Node) -> bool {
        let depth = self.bind_depth.saturating_add(1);
        let ast = self.ast;
        let entered = ast
            .budget()
            .check_at(Bound::BindDepth, depth, || node_span(ast, node))
            .is_ok();
        if entered {
            self.bind_depth = depth;
        }
        entered
    }

    /// Go `ast.IsPartOfTypeQuery(node)` in `bind`'s qualified name arm, with
    /// the ancestors it walks charged (`work::NODE_STEP` each): each name of a
    /// long qualified name in a type query walks up the rest of it.
    // Out of line: `bind` is on the recursion of every nested node.
    #[inline(never)]
    fn is_part_of_type_query_charged(&self, node: Node) -> bool {
        let mut steps = 0;
        let answer = is_part_of_type_query_counted(self.ast, node, &mut steps);
        work::charge(self.ast, work::units(steps, work::NODE_STEP));
        answer
    }

    /// The excludes of a method in `bind`'s method arm: Go
    /// `ast.IsObjectLiteralMethod(node)` with the kind known.
    // Out of line: `bind` is on the recursion of every nested node, and with
    // the parent's kind read inline its frame grew by 16 bytes when the crate
    // split put `Node::parent` and `Node::kind` in another crate (ARC-007).
    #[inline(never)]
    fn method_excludes(&self, node: Node, kind: SyntaxKind) -> SymbolFlags {
        if kind == SyntaxKind::MethodDeclaration
            && node.parent(self.ast).kind(self.ast) == SyntaxKind::ObjectLiteralExpression
        {
            SymbolFlags::VALUE
        } else {
            SymbolFlags::METHOD_EXCLUDES
        }
    }

    // Out of line: `bind` is on the recursion of every nested node. With this
    // arm inline, LLVM kept the view in its own slot of `bind`'s frame (ARC-006).
    // The calls and their order are those of the arm.
    #[inline(never)]
    fn bind_binary_expression_arm(&mut self, node: Node) -> BinaryView {
        let bin = self.binary_view(node);
        self.bind_binary_expression_kind(node, &bin);
        bin
    }

    /// The BinaryExpression arm of `bind` (Go binder.go:622-633): the
    /// assignment declaration, then the strict mode check. `bind` and the
    /// binary frames (`bind_binary_expression_flow`) run it.
    #[inline]
    pub fn bind_binary_expression_kind(&mut self, node: Node, bin: &BinaryView) {
        if get_binary_assignment_declaration_kind(self.ast, bin) == JSDeclarationKind::PROPERTY {
            self.bind_expando_property_assignment(node);
        }
        self.check_strict_mode_binary_expression(node, bin);
    }

    // Go: binder/binder.go:752 bindPropertyWorker
    // PERF: query Q7-3. `d` is the data of `node`, loaded once by `bind`.
    pub fn bind_property_worker(&mut self, node: Node, d: LoadedData) {
        // Go `ast.IsAutoAccessorPropertyDeclaration(node)` on the loaded data.
        let is_auto_accessor = is_property_declaration(self.ast, node)
            && has_syntactic_modifier_in(self.ast, node, d, ModifierFlags::ACCESSOR);
        let includes = if is_auto_accessor {
            SymbolFlags::ACCESSOR
        } else {
            SymbolFlags::PROPERTY
        };
        let excludes = if is_auto_accessor {
            SymbolFlags::ACCESSOR_EXCLUDES
        } else {
            SymbolFlags::PROPERTY_EXCLUDES
        };
        self.bind_property_or_method_or_accessor(
            node,
            d,
            includes | get_optional_symbol_flag_for_node(self.ast, node, d),
            excludes,
        );
    }

    // Go: binder/binder.go:759 bindSourceFileIfExternalModule
    pub fn bind_source_file_if_external_module(&mut self) {
        let file = self.file;
        self.set_export_context_flag(file);
        if is_external_module(self.ast, file) {
            self.bind_source_file_as_external_module();
        } else if is_json_source_file(self.ast, file) {
            self.bind_source_file_as_external_module();
            // Create symbol equivalent for the module.exports = {}
            let original_symbol = self.node_symbol(file);
            let exports = get_exports(&mut self.symbols, original_symbol);
            self.declare_symbol(
                exports,
                original_symbol,
                file,
                SymbolFlags::PROPERTY,
                SymbolFlags::ALL,
            );
            self.set_node_symbol(file, original_symbol);
        }
    }

    // Go: binder/binder.go:772 bindSourceFileAsExternalModule
    pub fn bind_source_file_as_external_module(&mut self) {
        let name = format!(
            "\"{}\"",
            remove_file_extension(source_file_file_name(self.ast, self.file))
        );
        self.bind_anonymous_declaration(
            self.file,
            SymbolFlags::VALUE_MODULE,
            self.ast.names.intern(&name),
        );
    }

    // Go: binder/binder.go:828 bindNamespaceExportDeclaration
    pub fn bind_namespace_export_declaration(&mut self, node: Node) {
        if !node.modifiers(self.ast).is_nil() {
            self.error_on_node(node, diag::Modifiers_cannot_appear_here, vec![]);
        }
        let parent = node.parent(self.ast);
        if !is_source_file(self.ast, parent) {
            self.error_on_node(
                node,
                diag::Global_module_exports_may_only_appear_at_top_level,
                vec![],
            );
        } else if !is_external_module(self.ast, parent) {
            self.error_on_node(
                node,
                diag::Global_module_exports_may_only_appear_in_module_files,
                vec![],
            );
        } else if !with_source_file_info(self.ast, parent, |info| info.is_declaration_file) {
            self.error_on_node(
                node,
                diag::Global_module_exports_may_only_appear_in_declaration_files,
                vec![],
            );
        } else {
            let global_exports = self.get_global_exports();
            let file_symbol = self.node_symbol(self.file);
            self.declare_symbol(
                global_exports,
                file_symbol,
                node,
                SymbolFlags::ALIAS,
                SymbolFlags::ALIAS_EXCLUDES,
            );
        }
    }

    // Go: binder/binder.go:844 bindImportClause
    pub fn bind_import_clause(&mut self, node: Node) {
        if node.name(self.ast).is_some() {
            self.declare_symbol_and_add_to_symbol_table(
                node,
                SymbolFlags::ALIAS,
                SymbolFlags::ALIAS_EXCLUDES,
            );
        }
    }

    // Go: binder/binder.go:850 bindExportDeclaration
    pub fn bind_export_declaration(&mut self, node: Node) {
        let export_clause = node.export_clause(self.ast);
        let container_symbol = self.node_symbol(self.container);
        if container_symbol.is_nil() {
            // Export * in some sort of block construct
            let name = self.get_declaration_name(node);
            self.bind_anonymous_declaration(node, SymbolFlags::EXPORT_STAR, name);
        } else if export_clause.is_nil() {
            // All export * declarations are collected in an __export symbol
            let exports = self.get_container_exports(self.container, container_symbol);
            self.declare_symbol(
                exports,
                container_symbol,
                node,
                SymbolFlags::EXPORT_STAR,
                SymbolFlags::NONE,
            );
        } else if is_namespace_export(self.ast, export_clause) {
            let exports = self.get_container_exports(self.container, container_symbol);
            self.declare_symbol(
                exports,
                container_symbol,
                export_clause,
                SymbolFlags::ALIAS,
                SymbolFlags::ALIAS_EXCLUDES,
            );
        }
    }

    // Go: binder/binder.go:863 bindExportAssignment
    pub fn bind_export_assignment(&mut self, node: Node) {
        let container = self.container;
        let container_symbol = self.node_symbol(container);
        if container_symbol.is_nil() && is_export_assignment(self.ast, node) {
            // Incorrect export assignment in some sort of block construct
            let name = self.get_declaration_name(node);
            self.bind_anonymous_declaration(node, SymbolFlags::VALUE, name);
        } else {
            // If there is an `export default x;` alias declaration, can't `export default` anything else.
            // (In contrast, you can still have `export default function f() {}` and `export default interface I {}`.)
            let flags = if expression_is_alias(self.ast, node.expression(self.ast)) {
                SymbolFlags::ALIAS
            } else {
                SymbolFlags::PROPERTY
            };
            let exports = self.get_container_exports(container, container_symbol);
            let symbol =
                self.declare_symbol(exports, container_symbol, node, flags, SymbolFlags::ALL);
            if node.is_export_equals(self.ast) {
                // Ensure export assignments have a ValueDeclaration set.
                set_value_declaration(self.ast, &mut self.symbols, symbol, node);
            }
        }
    }

    // Go: binder/binder.go:888 setExportContextFlag
    pub fn set_export_context_flag(&mut self, node: Node) {
        // A declaration source file or ambient module declaration that contains no export declarations (but possibly regular
        // declarations with export modifiers) is an export context in which declarations are implicitly exported.
        if self.node_flags(node).intersects(NodeFlags::AMBIENT)
            && !self.has_export_declarations(node)
        {
            self.add_node_flags(node, NodeFlags::EXPORT_CONTEXT);
        } else {
            self.remove_node_flags(node, NodeFlags::EXPORT_CONTEXT);
        }
    }

    // Go: binder/binder.go:898 hasExportDeclarations
    pub fn has_export_declarations(&self, node: Node) -> bool {
        let mut statements: Vec<Node> = Vec::new();
        match node.kind(self.ast) {
            SyntaxKind::SourceFile => {
                statements = node.statements(self.ast).to_vec();
            }
            SyntaxKind::ModuleDeclaration => {
                let body = node.body(self.ast);
                if body.is_some() && is_module_block(self.ast, body) {
                    statements = body.statements(self.ast).to_vec();
                }
            }
            _ => {}
        }
        statements
            .iter()
            .any(|&s| is_export_declaration(self.ast, s) || is_export_assignment(self.ast, s))
    }
}

// Go: tspath/extension.go:45 RemoveFileExtension
//
// PORT: private copy; the contract names no crate module for Go `tspath`.
fn remove_file_extension(path: &str) -> &str {
    // Go: tspath/extension.go:43 extensionsToRemove
    const EXTENSIONS_TO_REMOVE: [&str; 12] = [
        ".d.ts", ".d.mts", ".d.cts", ".mjs", ".mts", ".cjs", ".cts", ".ts", ".js", ".tsx", ".jsx",
        ".json",
    ];
    // Remove any known extension even if it has more than one dot
    for ext in EXTENSIONS_TO_REMOVE {
        if let Some(stripped) = path.strip_suffix(ext) {
            return stripped;
        }
    }
    path
}

impl<'a> Binder<'a> {
    // Go: binder/binder.go:914 bindFunctionExpression
    pub fn bind_function_expression(&mut self, node: Node) {
        if !with_source_file_info(self.ast, self.file, |info| info.is_declaration_file)
            && !node_flags(self, node).intersects(NodeFlags::AMBIENT)
            && is_async_function(self.ast, node)
        {
            self.emit_flags |= NodeFlags::HAS_ASYNC_FUNCTIONS;
        }
        let current_flow = self.current_flow;
        self.set_flow_node(node, current_flow);
        let mut binding_name: String = INTERNAL_SYMBOL_NAME_FUNCTION.to_string();
        if is_function_expression(self.ast, node) && node.name(self.ast).is_some() {
            self.check_strict_mode_function_name(node);
            binding_name = node.name(self.ast).text(self.ast).to_string();
        }
        self.bind_anonymous_declaration(
            node,
            SymbolFlags::FUNCTION,
            self.ast.names.intern(&binding_name),
        );
    }

    // Go: binder/binder.go:948 bindClassLikeDeclaration
    pub fn bind_class_like_declaration(&mut self, node: Node) {
        let name = node.name(self.ast);
        match node.kind(self.ast) {
            SyntaxKind::ClassDeclaration => {
                self.bind_block_scoped_declaration(
                    node,
                    SymbolFlags::CLASS,
                    SymbolFlags::CLASS_EXCLUDES,
                );
            }
            SyntaxKind::ClassExpression => {
                let mut name_text: String = INTERNAL_SYMBOL_NAME_CLASS.to_string();
                if name.is_some() {
                    name_text = name.text(self.ast).to_string();
                }
                self.bind_anonymous_declaration(
                    node,
                    SymbolFlags::CLASS,
                    self.ast.names.intern(&name_text),
                );
            }
            _ => {}
        }
        let symbol = self.node_symbol(node);
        // TypeScript 1.0 spec (April 2014): 8.4
        // Every class automatically contains a static property member named 'prototype', the
        // type of which is an instantiation of the class type with type Any supplied as a type
        // argument for each type parameter. It is an error to explicitly declare a static
        // property member with the name 'prototype'.
        //
        // Note: we check for this here because this class may be merging into a module.  The
        // module might have an exported variable called 'prototype'.  We can't allow that as
        // that would clash with the built-in 'prototype' for the class.
        let prototype_symbol = self.new_symbol(
            SymbolFlags::PROPERTY | SymbolFlags::PROTOTYPE,
            Name::PROTOTYPE,
        );
        let prototype_name = self.symbols.sym(prototype_symbol).name.clone();
        let exports = binder_get_exports(self, symbol);
        let symbol_export = self.symbols.get(exports, &prototype_name);
        if symbol_export.is_some() {
            // A symbol of a table has a declaration; Go indexes the first.
            match self
                .symbols
                .sym(symbol_export)
                .declarations
                .first()
                .copied()
            {
                Some(decl) => {
                    let display = symbol_name(self.ast, &self.symbols, prototype_symbol);
                    self.error_on_node(decl, diag::Duplicate_identifier_0, args![display]);
                }
                None => self
                    .ast
                    .fail("bindClassLikeDeclaration: an export with no declaration"),
            }
        }
        let exports = binder_get_exports(self, symbol);
        self.symbols.set(exports, &prototype_name, prototype_symbol);
        self.symbols.sym_mut(prototype_symbol).parent = symbol;
    }

    // Go: binder/binder.go:979 bindPropertyOrMethodOrAccessor
    // PERF: query Q7-3. `d` is the data of `node`, which the caller already
    // loaded with `parsed_node_data`.
    // Out of line: see `get_optional_symbol_flag_for_node`.
    #[inline(never)]
    pub fn bind_property_or_method_or_accessor(
        &mut self,
        node: Node,
        d: LoadedData,
        symbol_flags: SymbolFlags,
        symbol_excludes: SymbolFlags,
    ) {
        if !with_source_file_info(self.ast, self.file, |info| info.is_declaration_file)
            && !node_flags(self, node).intersects(NodeFlags::AMBIENT)
            && is_async_function(self.ast, node)
        {
            self.emit_flags |= NodeFlags::HAS_ASYNC_FUNCTIONS;
        }
        if self.current_flow.is_some()
            && is_object_literal_or_class_expression_method_or_accessor(self.ast, node)
        {
            let current_flow = self.current_flow;
            self.set_flow_node(node, current_flow);
        }
        if has_dynamic_name_in(self.ast, node, d) {
            self.bind_anonymous_declaration(node, symbol_flags, Name::INTERNAL_COMPUTED);
        } else {
            self.declare_symbol_and_add_to_symbol_table(node, symbol_flags, symbol_excludes);
        }
    }

    // Go: binder/binder.go:993 bindFunctionOrConstructorType
    pub fn bind_function_or_constructor_type(&mut self, node: Node) {
        // For a given function symbol "<...>(...) => T" we want to generate a symbol identical
        // to the one we would get for: { <...>(...): T }
        //
        // We do that by making an anonymous type literal symbol, and then setting the function
        // symbol as its sole member. To the rest of the system, this symbol will be indistinguishable
        // from an actual type literal symbol you would have gotten had you used the long form.
        let declaration_name = self.get_declaration_name(node);
        let symbol = self.new_symbol(SymbolFlags::SIGNATURE, declaration_name);
        self.add_declaration_to_symbol(symbol, node, SymbolFlags::SIGNATURE);
        let type_literal_symbol = self.new_symbol(SymbolFlags::TYPE_LITERAL, Name::INTERNAL_TYPE);
        self.add_declaration_to_symbol(type_literal_symbol, node, SymbolFlags::TYPE_LITERAL);
        let members = self.symbols.new_table();
        self.symbols.sym_mut(type_literal_symbol).members = members;
        let member_name = self.symbols.sym(symbol).name.clone();
        self.symbols.set(members, &member_name, symbol);
    }

    // Go: binder/binder.go:1008 addLateBoundAssignmentDeclarationToSymbol
    pub fn add_late_bound_assignment_declaration_to_symbol(
        &mut self,
        node: Node,
        symbol: SymbolId,
    ) {
        let exports = binder_get_exports(self, symbol);
        let mut assignment_symbol = self
            .symbols
            .get(exports, &Name::INTERNAL_ASSIGNMENT_DECLARATION);
        if assignment_symbol.is_nil() {
            assignment_symbol =
                self.new_symbol(SymbolFlags::NONE, Name::INTERNAL_ASSIGNMENT_DECLARATION);
            self.symbols.set(
                exports,
                &Name::INTERNAL_ASSIGNMENT_DECLARATION,
                assignment_symbol,
            );
        }
        self.symbols
            .sym_mut(assignment_symbol)
            .declarations
            .push(node);
    }

    // Go: binder/binder.go:1027 bindExpandoPropertyAssignment
    pub fn bind_expando_property_assignment(&mut self, node: Node) {
        self.expando_assignments.push(ExpandoAssignmentInfo {
            node,
            container: self.container,
            block_scope_container: self.block_scope_container,
        });
    }

    // Go: binder/binder.go:1035 bindDeferredExpandoAssignments
    pub fn bind_deferred_expando_assignments(&mut self) {
        let count = self.expando_assignments.len();
        for i in 0..count {
            // Once the budget holds a failure nothing that the bind makes is
            // published: the rest of the expandos would scan the declarations
            // of their names with no charge to stop them.
            if work::stopped(self.ast) {
                break;
            }
            let Some(&info) = self.expando_assignments.get(i) else {
                break;
            };
            let (node, container, block_scope_container) =
                (info.node, info.container, info.block_scope_container);
            self.container = container;
            self.block_scope_container = block_scope_container;
            self.bind_deferred_expando_assignment(node);
        }
    }

    // Go: binder/binder.go:1046 bindCommonJSTypeExports
    // If the given module symbol has an export= symbol, promote exports with a type or namespace meaning
    // from the module symbol onto the export= symbol and, if any such exports exist, mark the export=
    // symbol as a namespace module.
    pub fn bind_common_js_type_exports(&mut self, module_symbol: SymbolId) {
        let module_exports = self.symbols.sym(module_symbol).exports;
        let export_equals = self.symbols.get(module_exports, &Name::EXPORT_EQUALS);
        if export_equals.is_some() {
            for symbol in self.symbols.values(module_exports) {
                let (name, flags) = {
                    let s = self.symbols.sym(symbol);
                    (s.name.clone(), s.flags)
                };
                if name != Name::EXPORT_EQUALS
                    && flags.intersects(SymbolFlags::TYPE | SymbolFlags::NAMESPACE)
                {
                    let exports = binder_get_exports(self, export_equals);
                    self.symbols.set(exports, &name, symbol);
                    self.symbols.sym_mut(export_equals).flags |= SymbolFlags::NAMESPACE_MODULE;
                }
            }
        }
    }

    // Go: binder/binder.go:1058 bindDeferredExpandoAssignment
    pub fn bind_deferred_expando_assignment(&mut self, node: Node) {
        // Go: binder/binder.go:1078 getParentOfPropertyAssignment
        let parent = node.left(self.ast).expression(self.ast);
        let block_scope_container = self.block_scope_container;
        let mut symbol = self.lookup_entity(parent, block_scope_container);
        if symbol.is_nil() {
            let container = self.container;
            symbol = self.lookup_entity(parent, container);
        }
        symbol = get_initializer_symbol(self.ast, self, symbol);
        if symbol.is_some() {
            if has_dynamic_name(self.ast, node) {
                self.bind_anonymous_declaration(
                    node,
                    SymbolFlags::PROPERTY | SymbolFlags::ASSIGNMENT,
                    Name::INTERNAL_COMPUTED,
                );
                self.add_late_bound_assignment_declaration_to_symbol(node, symbol);
            } else {
                // We declare expandos only when there are no non-expando declarations for that name.
                let exports = binder_get_exports(self, symbol);
                let declaration_name = self.get_declaration_name(node);
                let existing = self.symbols.get(exports, &declaration_name);
                if existing.is_nil()
                    || self
                        .symbols
                        .sym(existing)
                        .flags
                        .intersects(SymbolFlags::ASSIGNMENT)
                {
                    self.declare_symbol(
                        exports,
                        symbol,
                        node,
                        SymbolFlags::PROPERTY | SymbolFlags::ASSIGNMENT,
                        SymbolFlags::PROPERTY_EXCLUDES,
                    );
                }
            }
        }
    }
}

// Go: binder/binder.go:1096 getInitializerSymbol
// PORT: Go reads `initializer.Symbol()` from the node; during binding that lives in
// the binder, so this takes the binder instead of only the symbol arena.
pub fn get_initializer_symbol(ast: &Ast, b: &Binder, symbol: SymbolId) -> SymbolId {
    if symbol.is_nil() || b.symbols.sym(symbol).value_declaration.is_nil() {
        return SymbolId::NIL;
    }
    let declaration = b.symbols.sym(symbol).value_declaration;
    // For an assignment 'fn.xxx = ...', where 'fn' is a previously declared function or a previously
    // declared const variable initialized with a function expression or arrow function, we add expando
    // property declarations to the function's symbol.
    if is_function_declaration(ast, declaration) {
        return symbol;
    } else if is_variable_declaration(ast, declaration)
        && node_flags(b, declaration.parent(ast)).intersects(NodeFlags::CONST)
    {
        let initializer = declaration.initializer(ast);
        if is_expando_initializer(ast, initializer) {
            return b.node_symbol(initializer);
        }
    }
    SymbolId::NIL
}

impl<'a> Binder<'a> {
    // Go: binder/binder.go:1164 bindEnumDeclaration
    pub fn bind_enum_declaration(&mut self, node: Node) {
        if is_enum_const(self.ast, node) {
            self.bind_block_scoped_declaration(
                node,
                SymbolFlags::CONST_ENUM,
                SymbolFlags::CONST_ENUM_EXCLUDES,
            );
        } else {
            self.bind_block_scoped_declaration(
                node,
                SymbolFlags::REGULAR_ENUM,
                SymbolFlags::REGULAR_ENUM_EXCLUDES,
            );
        }
    }

    // Go: binder/binder.go:1172 bindVariableDeclarationOrBindingElement
    pub fn bind_variable_declaration_or_binding_element(&mut self, node: Node) {
        // PERF: parsefast1 item 2. The name is read once (Go reads the field
        // twice).
        let name = node.name(self.ast);
        self.check_strict_mode_eval_or_arguments(node, name);
        if name.is_some() && !is_binding_pattern(self.ast, name) {
            let ast = self.ast;
            if work::counted(ast, |steps| {
                is_block_or_catch_scoped_counted(ast, node, steps)
            }) {
                self.bind_block_scoped_declaration(
                    node,
                    SymbolFlags::BLOCK_SCOPED_VARIABLE,
                    SymbolFlags::BLOCK_SCOPED_VARIABLE_EXCLUDES,
                );
            } else if work::counted(ast, |steps| {
                is_part_of_parameter_declaration_counted(ast, node, steps)
            }) {
                // It is safe to walk up parent chain to find whether the node is a destructuring parameter declaration
                // because its parent chain has already been set up, since parents are set before descending into children.
                //
                // If node is a binding element in parameter declaration, we need to use ParameterExcludes.
                // Using ParameterExcludes flag allows the compiler to report an error on duplicate identifiers in Parameter Declaration
                // For example:
                //      function foo([a,a]) {} // Duplicate Identifier error
                //      function bar(a,a) {}   // Duplicate Identifier error, parameter declaration in this case is handled in bindParameter
                //                             // which correctly set excluded symbols
                self.declare_symbol_and_add_to_symbol_table(
                    node,
                    SymbolFlags::FUNCTION_SCOPED_VARIABLE,
                    SymbolFlags::PARAMETER_EXCLUDES,
                );
            } else {
                self.declare_symbol_and_add_to_symbol_table(
                    node,
                    SymbolFlags::FUNCTION_SCOPED_VARIABLE,
                    SymbolFlags::FUNCTION_SCOPED_VARIABLE_EXCLUDES,
                );
            }
        }
    }

    // Go: binder/binder.go:1197 bindParameter
    pub fn bind_parameter(&mut self, node: Node) {
        // PERF: query Q7-3. The node data is looked up once, and the field
        // reads below (name, modifiers, question token) use it.
        let d = parsed_node_data(self.ast, node);
        let decl_name = node.name_in(self.ast, d);
        if !node_flags(self, node).intersects(NodeFlags::AMBIENT) {
            // It is a SyntaxError if the identifier eval or arguments appears within a FormalParameterList of a
            // strict mode FunctionLikeDeclaration or FunctionExpression(13.1)
            self.check_strict_mode_eval_or_arguments(node, decl_name);
        }
        if is_binding_pattern(self.ast, decl_name) {
            // Go `"__" + strconv.Itoa(slices.Index(...))`: -1 when absent.
            let parameters = node.parent(self.ast).parameters(self.ast);
            let position = parameters.iter().position(|p| p == node);
            // Each pattern parameter scans the parameters before it, a node
            // list read (`work::NODE_STEP` a parameter).
            work::charge(
                self.ast,
                work::units(
                    position.map_or(parameters.len(), |index| index.saturating_add(1)),
                    work::NODE_STEP,
                ),
            );
            let name = match position {
                Some(index) => format!("__{index}"),
                None => "__-1".to_string(),
            };
            self.bind_anonymous_declaration(
                node,
                SymbolFlags::FUNCTION_SCOPED_VARIABLE,
                self.ast.names.intern(&name),
            );
        } else {
            self.declare_symbol_and_add_to_symbol_table(
                node,
                SymbolFlags::FUNCTION_SCOPED_VARIABLE,
                SymbolFlags::PARAMETER_EXCLUDES,
            );
        }
        // If this is a property-parameter, then also declare the property symbol into the
        // containing class.
        // Go `ast.IsParameterPropertyDeclaration(node, node.Parent)` on the loaded data.
        let parent = node.parent(self.ast);
        if is_parameter_declaration(self.ast, node)
            && has_syntactic_modifier_in(
                self.ast,
                node,
                d,
                ModifierFlags::PARAMETER_PROPERTY_MODIFIER,
            )
            && parent.kind(self.ast) == SyntaxKind::Constructor
        {
            let class_declaration = parent.parent(self.ast);
            let flags = SymbolFlags::PROPERTY
                | if node.question_token_in(self.ast, d).is_some() {
                    SymbolFlags::OPTIONAL
                } else {
                    SymbolFlags::NONE
                };
            let class_symbol = self.node_symbol(class_declaration);
            let members = binder_get_members(self, class_symbol);
            self.declare_symbol(
                members,
                class_symbol,
                node,
                flags,
                SymbolFlags::PROPERTY_EXCLUDES,
            );
        }
    }

    // Go: binder/binder.go:1219 bindFunctionDeclaration
    pub fn bind_function_declaration(&mut self, node: Node) {
        if !with_source_file_info(self.ast, self.file, |info| info.is_declaration_file)
            && !node_flags(self, node).intersects(NodeFlags::AMBIENT)
            && is_async_function(self.ast, node)
        {
            self.emit_flags |= NodeFlags::HAS_ASYNC_FUNCTIONS;
        }
        self.check_strict_mode_function_name(node);
        self.bind_block_scoped_declaration(
            node,
            SymbolFlags::FUNCTION,
            SymbolFlags::FUNCTION_EXCLUDES,
        );
    }

    // Go: binder/binder.go:1227 getInferTypeContainer
    pub fn get_infer_type_container(&self, node: Node) -> Node {
        // PORT: Go `ast.FindAncestor(node, callback)` inlined (same walk up the parent chain).
        // Each `infer` type walks its ancestors (`work::Walk`).
        let mut walk = work::Walk::new(self.ast);
        let mut extends_type = Node::NIL;
        let mut n = node;
        while n.is_some() {
            walk.step();
            let parent = n.parent(self.ast);
            if parent.is_some()
                && is_conditional_type_node(self.ast, parent)
                && parent.extends_type(self.ast) == n
            {
                extends_type = n;
                break;
            }
            n = n.parent(self.ast);
        }
        if extends_type.is_some() {
            return extends_type.parent(self.ast);
        }
        Node::NIL
    }

    // Go: binder/binder.go:1238 bindAnonymousDeclaration
    pub fn bind_anonymous_declaration(
        &mut self,
        node: Node,
        symbol_flags: SymbolFlags,
        name: Name,
    ) {
        let symbol = self.new_symbol(symbol_flags, name);
        if symbol_flags.intersects(SymbolFlags::ENUM_MEMBER | SymbolFlags::CLASS_MEMBER) {
            let container = self.container;
            let container_symbol = self.node_symbol(container);
            self.symbols.sym_mut(symbol).parent = container_symbol;
        }
        self.add_declaration_to_symbol(symbol, node, symbol_flags);
    }

    // Go: binder/binder.go:1246 bindBlockScopedDeclaration
    pub fn bind_block_scoped_declaration(
        &mut self,
        node: Node,
        symbol_flags: SymbolFlags,
        symbol_excludes: SymbolFlags,
    ) {
        match self.block_scope_container.kind(self.ast) {
            SyntaxKind::ModuleDeclaration => {
                self.declare_module_member(node, symbol_flags, symbol_excludes);
                return;
            }
            SyntaxKind::SourceFile => {
                let (container, file) = (self.container, self.file);
                self.ast.debug_ensure(
                    || container == file,
                    "bindBlockScopedDeclaration: a SourceFile block scope in another container",
                );
                if is_external_module(self.ast, self.container) {
                    self.declare_module_member(node, symbol_flags, symbol_excludes);
                    return;
                }
                // fallthrough
            }
            _ => {}
        }
        let block_scope_container = self.block_scope_container;
        let locals = binder_get_locals(self, block_scope_container);
        self.declare_symbol(
            locals,
            SymbolId::NIL, /*parent*/
            node,
            symbol_flags,
            symbol_excludes,
        );
    }

    // Go: binder/binder.go:1261 bindTypeParameter
    pub fn bind_type_parameter(&mut self, node: Node) {
        if node.parent(self.ast).kind(self.ast) == SyntaxKind::InferType {
            let container = self.get_infer_type_container(node.parent(self.ast));
            if container.is_some() {
                let locals = binder_get_locals(self, container);
                self.declare_symbol(
                    locals,
                    SymbolId::NIL, /*parent*/
                    node,
                    SymbolFlags::TYPE_PARAMETER,
                    SymbolFlags::TYPE_PARAMETER_EXCLUDES,
                );
            } else {
                let declaration_name = self.get_declaration_name(node);
                self.bind_anonymous_declaration(
                    node,
                    SymbolFlags::TYPE_PARAMETER,
                    declaration_name,
                );
            }
        } else {
            self.declare_symbol_and_add_to_symbol_table(
                node,
                SymbolFlags::TYPE_PARAMETER,
                SymbolFlags::TYPE_PARAMETER_EXCLUDES,
            );
        }
    }

    // Go: binder/binder.go:1274 lookupEntity
    // PORT: Go recurses down `node.Expression()` to the identifier, one level
    // for each link of an entity name `a.b.c`, which the parser builds in a
    // loop (no nesting bound caps it). Here the links go on a work stack, and
    // the lookups run from the identifier up, in Go's order.
    pub fn lookup_entity(&mut self, node: Node, container: Node) -> SymbolId {
        let mut links = Vec::new();
        let mut base = node;
        loop {
            if base.is_nil() {
                self.ast.fail("lookupEntity: a nil entity name");
                return SymbolId::NIL;
            }
            if is_identifier(self.ast, base) {
                break;
            }
            links.push(base);
            base = base.expression(self.ast);
        }
        let mut entity = self.lookup_name(base.text(self.ast), container);
        for &link in links.iter().rev() {
            entity = self.lookup_entity_link(link, entity);
        }
        entity
    }

    /// One level of Go `lookupEntity` above the identifier: the symbol that
    /// `node` names, given `entity`, the symbol of `node.Expression()`.
    fn lookup_entity_link(&mut self, node: Node, entity: SymbolId) -> SymbolId {
        let symbol = get_initializer_symbol(self.ast, self, entity);
        if symbol.is_some() && self.symbols.sym(symbol).exports.is_some() {
            let name = get_element_or_property_access_name(self.ast, node);
            if name.is_some() {
                let exports = self.symbols.sym(symbol).exports;
                return self
                    .symbols
                    .get_text(&self.ast.names, exports, name.text(self.ast));
            }
        }
        SymbolId::NIL
    }

    // Go: binder/binder.go:1294 lookupName
    pub fn lookup_name(&self, name: &str, container: Node) -> SymbolId {
        // PORT: Go checks `LocalsContainerData() != nil` and `DeclarationData() != nil`; every
        // node has a NodeBindData here, and nodes without that Go data keep nil locals/symbol.
        let locals = self.node_locals(container);
        if locals.is_some() {
            let local = self.symbols.get_text(&self.ast.names, locals, name);
            if local.is_some() {
                let export_symbol = self.symbols.sym(local).export_symbol;
                return if export_symbol.is_some() {
                    export_symbol
                } else {
                    local
                };
            }
        }
        let declaration_symbol = self.node_symbol(container);
        if declaration_symbol.is_some() {
            let exports = self.symbols.sym(declaration_symbol).exports;
            return self.symbols.get_text(&self.ast.names, exports, name);
        }
        SymbolId::NIL
    }
}
