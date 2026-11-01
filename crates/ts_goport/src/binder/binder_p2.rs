//! Go `binder/binder.go` lines 911-1816 (bindFunctionExpression .. bindIterativeStatement).
//!
//! PORT: Go writes binder results straight onto AST nodes and the `SourceFile`.
//! This file reads and writes them through these `Binder` fields (defined in
//! binder_p1.rs) until `bind_source_file` stores the rest in the `GoFile`
//! OnceCells:
//! - `node_bind: NodeBindRecords`, indexed by `NodeId::index()` of `self.file`
//!   nodes: Go `node.Symbol`, `node.Flags` and `FlowNodeData().FlowNode` in the
//!   node records, `node.Locals`, `EndFlowNode` and the other fields in its
//!   extras (`node_symbol`, `node_locals`, `add_node_flags`, ...).
//! - `flow_node_arena: Vec<FlowNode>` indexed by `FlowNodeId::local_index()`.
//! - `symbol_arena` (Go `symbolArena`): the `SymbolArena` (owned or `&mut`).
//! The small module-private helpers below read and write that state.

use crate::astdata::NodeData;
use crate::prelude::*;

// ---------------------------------------------------------------------------
// Module-private access helpers (not Go functions).
// ---------------------------------------------------------------------------

/// Go `node.Flags` during binding: parser flags plus the flags the binder added so far.
#[inline]
fn node_flags(b: &Binder, node: Node) -> NodeFlags {
    b.node_flags(node)
}

fn flow_data<'b>(b: &'b Binder<'_>, flow: FlowNodeId) -> &'b FlowNode {
    debug_assert!(flow.is_some(), "nil flow node dereference");
    &b.flow_nodes[flow.local_index()]
}

fn flow_data_mut<'b>(b: &'b mut Binder<'_>, flow: FlowNodeId) -> &'b mut FlowNode {
    debug_assert!(flow.is_some(), "nil flow node dereference");
    &mut b.flow_nodes[flow.local_index()]
}

/// Go `ast.GetExports(symbol)`: creates the table on first use.
fn binder_get_exports(b: &mut Binder, symbol: SymbolId) -> SymbolTable {
    let exports = b.symbols.sym(symbol).exports;
    if exports.is_some() {
        return exports;
    }
    let table = b.symbols.new_table();
    b.symbols.sym_mut(symbol).exports = table;
    table
}

/// Go `ast.GetMembers(symbol)`: creates the table on first use.
fn binder_get_members(b: &mut Binder, symbol: SymbolId) -> SymbolTable {
    let members = b.symbols.sym(symbol).members;
    if members.is_some() {
        return members;
    }
    let table = b.symbols.new_table();
    b.symbols.sym_mut(symbol).members = table;
    table
}

/// Go `ast.GetLocals(container)`: creates the table on first use.
// PERF: `Binder::get_locals` sizes a new table for the container.
fn binder_get_locals(b: &mut Binder, container: Node) -> SymbolTable {
    b.get_locals(container)
}

/// Go `node.BodyData() != nil`: kinds that embed `ast.BodyBase`.
fn has_body_data(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::FunctionDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::Constructor
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::ModuleDeclaration
    )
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
        self.bind_anonymous_declaration(node, SymbolFlags::FUNCTION, &binding_name);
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
                self.bind_anonymous_declaration(node, SymbolFlags::CLASS, &name_text);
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
        let prototype_symbol =
            self.new_symbol(SymbolFlags::PROPERTY | SymbolFlags::PROTOTYPE, "prototype");
        let prototype_name = self.symbols.sym(prototype_symbol).name.clone();
        let exports = binder_get_exports(self, symbol);
        let symbol_export = self.symbols.get_name(exports, &prototype_name);
        if symbol_export.is_some() {
            let decl = self.symbols.sym(symbol_export).declarations[0];
            let display = symbol_name(self.ast, &self.symbols, prototype_symbol);
            self.error_on_node(decl, diag::Duplicate_identifier_0, args![display]);
        }
        let exports = binder_get_exports(self, symbol);
        self.symbols.set(exports, prototype_name, prototype_symbol);
        self.symbols.sym_mut(prototype_symbol).parent = symbol;
    }

    // Go: binder/binder.go:979 bindPropertyOrMethodOrAccessor
    // PERF: query Q7-3. `d` is the data of `node`, which the caller already
    // loaded with `parsed_node_data`.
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
            self.bind_anonymous_declaration(node, symbol_flags, INTERNAL_SYMBOL_NAME_COMPUTED);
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
        let symbol = self.new_symbol(SymbolFlags::SIGNATURE, &declaration_name);
        self.add_declaration_to_symbol(symbol, node, SymbolFlags::SIGNATURE);
        let type_literal_symbol =
            self.new_symbol(SymbolFlags::TYPE_LITERAL, INTERNAL_SYMBOL_NAME_TYPE);
        self.add_declaration_to_symbol(type_literal_symbol, node, SymbolFlags::TYPE_LITERAL);
        let members = self.symbols.new_table();
        self.symbols.sym_mut(type_literal_symbol).members = members;
        let member_name = self.symbols.sym(symbol).name.clone();
        self.symbols.set(members, member_name, symbol);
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
            .get(exports, INTERNAL_SYMBOL_NAME_ASSIGNMENT_DECLARATION);
        if assignment_symbol.is_nil() {
            assignment_symbol = self.new_symbol(
                SymbolFlags::NONE,
                INTERNAL_SYMBOL_NAME_ASSIGNMENT_DECLARATION,
            );
            self.symbols.set(
                exports,
                INTERNAL_SYMBOL_NAME_ASSIGNMENT_DECLARATION,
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
            let info = &self.expando_assignments[i];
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
        let export_equals = self
            .symbols
            .get(module_exports, INTERNAL_SYMBOL_NAME_EXPORT_EQUALS);
        if export_equals.is_some() {
            for symbol in self.symbols.values(module_exports) {
                let (name, flags) = {
                    let s = self.symbols.sym(symbol);
                    (s.name.clone(), s.flags)
                };
                if name != INTERNAL_SYMBOL_NAME_EXPORT_EQUALS
                    && flags.intersects(SymbolFlags::TYPE | SymbolFlags::NAMESPACE)
                {
                    let exports = binder_get_exports(self, export_equals);
                    self.symbols.set(exports, name, symbol);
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
                    INTERNAL_SYMBOL_NAME_COMPUTED,
                );
                self.add_late_bound_assignment_declaration_to_symbol(node, symbol);
            } else {
                // We declare expandos only when there are no non-expando declarations for that name.
                let exports = binder_get_exports(self, symbol);
                let declaration_name = self.get_declaration_name(node);
                let existing = self.symbols.get_name(exports, &declaration_name);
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
            if is_block_or_catch_scoped(self.ast, node) {
                self.bind_block_scoped_declaration(
                    node,
                    SymbolFlags::BLOCK_SCOPED_VARIABLE,
                    SymbolFlags::BLOCK_SCOPED_VARIABLE_EXCLUDES,
                );
            } else if is_part_of_parameter_declaration(self.ast, node) {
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
            let index: i32 = node
                .parent(self.ast)
                .parameters(self.ast)
                .iter()
                .position(|p| p == node)
                .map_or(-1, |i| i as i32);
            self.bind_anonymous_declaration(
                node,
                SymbolFlags::FUNCTION_SCOPED_VARIABLE,
                &format!("__{index}"),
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
        let mut extends_type = Node::NIL;
        let mut n = node;
        while n.is_some() {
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
        name: &str,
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
                debug_assert!(self.container == self.file);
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
                    &declaration_name,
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
    pub fn lookup_entity(&mut self, node: Node, container: Node) -> SymbolId {
        if is_identifier(self.ast, node) {
            return self.lookup_name(node.text(self.ast), container);
        }
        let entity = self.lookup_entity(node.expression(self.ast), container);
        let symbol = get_initializer_symbol(self.ast, self, entity);
        if symbol.is_some() && self.symbols.sym(symbol).exports.is_some() {
            let name = get_element_or_property_access_name(self.ast, node);
            if name.is_some() {
                let exports = self.symbols.sym(symbol).exports;
                return self.symbols.get(exports, name.text(self.ast));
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
            let local = self.symbols.get(locals, name);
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
            return self.symbols.get(exports, name);
        }
        SymbolId::NIL
    }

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
                    && is_in_top_level_context(self.ast, node)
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
        if get_containing_class(self.ast, node).is_some() {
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
        if get_containing_class(self.ast, node).is_some() {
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

/// `eval` and `arguments`, interned once for `is_eval_or_arguments_identifier`.
static EVAL_NAME: std::sync::LazyLock<Name> = std::sync::LazyLock::new(|| Name::from("eval"));
static ARGUMENTS_NAME: std::sync::LazyLock<Name> =
    std::sync::LazyLock::new(|| Name::from("arguments"));

// Go: binder/binder.go:1449 isEvalOrArgumentsIdentifier
// PERF: U1 (a). Compares name ids (`Node::text_is`), with no text load.
// PERF: binderview1. A published identifier reads its name once for both
// compares (`frozen_store_text_name`).
pub fn is_eval_or_arguments_identifier(ast: &Ast, node: Node) -> bool {
    if is_identifier(ast, node) {
        return match frozen_store_text_name(ast, node) {
            Some(name) => name == *EVAL_NAME || name == *ARGUMENTS_NAME,
            None => node.text_is(ast, &EVAL_NAME) || node.text_is(ast, &ARGUMENTS_NAME),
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
        if get_containing_class(self.ast, node).is_some() {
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

impl<'a> Binder<'a> {
    // Go: binder/binder.go:1479 bindContainer
    // All container nodes are kept on a linked list in declaration order. This list is used by
    // the getLocalNameOfContainer function in the type checker to validate that the local name
    // used for a container is unique.
    pub fn bind_container(&mut self, node: Node, container_flags: ContainerFlags) {
        let kind = node.kind(self.ast);
        // Before we recurse into a node's children, we first save the existing parent, container
        // and block-container.  Then after we pop out of processing the children, we restore
        // these saved values.
        let save_container = self.container;
        let save_this_container = self.this_container;
        let saved_block_scope_container = self.block_scope_container;
        // Depending on what kind of node this is, we may have to adjust the current container
        // and block-container.   If the current node is a container, then it is automatically
        // considered the current block-container as well.  Also, for containers that we know
        // may contain locals, we eagerly initialize the .locals field. We do this because
        // it's highly likely that the .locals will be needed to place some child in (for example,
        // a parameter, or variable declaration).
        //
        // However, we do not proactively create the .locals for block-containers because it's
        // totally normal and common for block-containers to never actually have a block-scoped
        // variable in them.  We don't want to end up allocating an object for every 'block' we
        // run into when most of them won't be necessary.
        //
        // Finally, if this is a block-container, then we clear out any existing .locals object
        // it may contain within it.  This happens in incremental scenarios.  Because we can be
        // reusing a node from a previous compilation, that node may have had 'locals' created
        // for it.  We must clear this so we don't accidentally move any stale data forward from
        // a previous compilation.
        if container_flags.intersects(ContainerFlags::IS_CONTAINER) {
            self.container = node;
            self.block_scope_container = node;
            if container_flags.intersects(ContainerFlags::HAS_LOCALS) {
                // localsContainer := node
                // localsContainer.LocalsContainerData().locals = make(SymbolTable)
                // U1 (d): `Node::next_container` reads nil for other kinds.
                debug_assert!(
                    is_locals_container(self.ast, node),
                    "container chain on a {:?}",
                    kind
                );
                self.add_to_container_chain(node);
            }
        } else if container_flags.intersects(ContainerFlags::IS_BLOCK_SCOPED_CONTAINER) {
            self.block_scope_container = node;
            // U1 (d): as above.
            debug_assert!(
                is_locals_container(self.ast, node),
                "container chain on a {:?}",
                kind
            );
            self.add_to_container_chain(node);
        }
        if container_flags.intersects(ContainerFlags::IS_THIS_CONTAINER) {
            self.this_container = node;
        }
        if container_flags.intersects(ContainerFlags::IS_CONTROL_FLOW_CONTAINER) {
            let save_current_flow = self.current_flow;
            let save_break_target = self.current_break_target;
            let save_continue_target = self.current_continue_target;
            let save_return_target = self.current_return_target;
            let save_exception_target = self.current_exception_target;
            let save_active_label_list = self.active_label_list.clone();
            let save_has_explicit_return = self.has_explicit_return;
            let save_seen_this_keyword = self.seen_this_keyword;
            let is_immediately_invoked = (container_flags
                .intersects(ContainerFlags::IS_FUNCTION_EXPRESSION)
                && !has_syntactic_modifier(self.ast, node, ModifierFlags::ASYNC)
                && !is_generator_function_expression(self.ast, node)
                && get_immediately_invoked_function_expression(self.ast, node).is_some())
                || kind == SyntaxKind::ClassStaticBlockDeclaration;
            // A non-async, non-generator IIFE is considered part of the containing control flow. Return statements behave
            // similarly to break statements that exit to a label just past the statement body.
            if !is_immediately_invoked {
                let flow_start = self.new_flow_node(FlowFlags::START);
                self.current_flow = flow_start;
                if container_flags.intersects(
                    ContainerFlags::IS_FUNCTION_EXPRESSION
                        | ContainerFlags::IS_OBJECT_LITERAL_OR_CLASS_EXPRESSION_METHOD_OR_ACCESSOR,
                ) {
                    flow_data_mut(self, flow_start).node = node;
                }
            }
            // We create a return control flow graph for IIFEs and constructors. For constructors
            // we use the return control flow graph in strict property initialization checks.
            if is_immediately_invoked || kind == SyntaxKind::Constructor {
                self.current_return_target = self.new_flow_node(FlowFlags::BRANCH_LABEL);
            } else {
                self.current_return_target = FlowNodeId::NIL;
            }
            self.current_exception_target = FlowNodeId::NIL;
            self.current_break_target = FlowNodeId::NIL;
            self.current_continue_target = FlowNodeId::NIL;
            self.active_label_list = None;
            self.has_explicit_return = false;
            self.seen_this_keyword = false;
            self.bind_children_of_kind(node, kind, None);
            // Reset flags (for incremental scenarios)
            self.remove_node_flags(
                node,
                NodeFlags::REACHABILITY_AND_EMIT_FLAGS | NodeFlags::CONTAINS_THIS,
            );
            if !flow_data(self, self.current_flow)
                .flags
                .intersects(FlowFlags::UNREACHABLE)
                && container_flags.intersects(ContainerFlags::IS_FUNCTION_LIKE)
            {
                if has_body_data(self.ast, node) && node_is_present(self.ast, node.body(self.ast)) {
                    self.add_node_flags(node, NodeFlags::HAS_IMPLICIT_RETURN);
                    if self.has_explicit_return {
                        self.add_node_flags(node, NodeFlags::HAS_EXPLICIT_RETURN);
                    }
                    let current_flow = self.current_flow;
                    self.set_end_flow_node(node, current_flow);
                }
            }
            if self.seen_this_keyword {
                self.add_node_flags(node, NodeFlags::CONTAINS_THIS);
            }
            if kind == SyntaxKind::SourceFile {
                let emit_flags = self.emit_flags;
                self.add_node_flags(node, emit_flags);
            }
            if self.current_return_target.is_some() {
                let current_return_target = self.current_return_target;
                let current_flow = self.current_flow;
                self.add_antecedent(current_return_target, current_flow);
                self.current_flow = self.finish_flow_label(current_return_target);
                if kind == SyntaxKind::Constructor
                    || kind == SyntaxKind::ClassStaticBlockDeclaration
                {
                    let current_flow = self.current_flow;
                    self.set_return_flow_node(node, current_flow);
                }
            }
            if !is_immediately_invoked {
                self.current_flow = save_current_flow;
            }
            self.current_break_target = save_break_target;
            self.current_continue_target = save_continue_target;
            self.current_return_target = save_return_target;
            self.current_exception_target = save_exception_target;
            self.active_label_list = save_active_label_list;
            self.has_explicit_return = save_has_explicit_return;
            if container_flags.intersects(ContainerFlags::PROPAGATES_THIS_KEYWORD) {
                self.seen_this_keyword = save_seen_this_keyword || self.seen_this_keyword;
            } else {
                self.seen_this_keyword = save_seen_this_keyword;
            }
        } else if container_flags.intersects(ContainerFlags::IS_INTERFACE) {
            let save_seen_this_keyword = self.seen_this_keyword;
            self.seen_this_keyword = false;
            self.bind_children_of_kind(node, kind, None);
            // ContainsThis cannot overlap with HasExtendedUnicodeEscape on Identifier
            if self.seen_this_keyword {
                self.add_node_flags(node, NodeFlags::CONTAINS_THIS);
            } else {
                self.remove_node_flags(node, NodeFlags::CONTAINS_THIS);
            }
            self.seen_this_keyword = save_seen_this_keyword;
        } else {
            self.bind_children_of_kind(node, kind, None);
        }
        if is_source_file(self.ast, node) && is_external_module(self.ast, node)
            || is_ambient_module(self.ast, node)
        {
            let node_symbol = self.node_symbol(node);
            self.bind_common_js_type_exports(node_symbol);
        }
        self.container = save_container;
        self.this_container = save_this_container;
        self.block_scope_container = saved_block_scope_container;
    }

    // Go: binder/binder.go:1646 bindChildren
    pub fn bind_children(&mut self, node: Node) {
        self.bind_children_of_kind(node, node.kind(self.ast), None);
    }

    /// `bind_children` for a caller that already read `node.kind()`, and,
    /// for a BinaryExpression, maybe its fields (`binary`, which `bind`
    /// read for its own arm).
    pub fn bind_children_of_kind(
        &mut self,
        node: Node,
        kind: SyntaxKind,
        binary: Option<&BinaryView>,
    ) {
        let save_in_assignment_pattern = self.in_assignment_pattern;
        // Most nodes aren't valid in an assignment pattern, so we clear the value here
        // and set it before we descend into nodes that could actually be part of an assignment pattern.
        self.in_assignment_pattern = false;

        if self.current_flow == self.unreachable_flow {
            // PORT: Go `if flowNodeData := node.FlowNodeData(); flowNodeData != nil { flowNodeData.FlowNode = nil }`
            // is exactly `setFlowNode(node, nil)`.
            self.set_flow_node(node, FlowNodeId::NIL);
            if is_potentially_executable_node(self.ast, node) {
                self.add_node_flags(node, NodeFlags::UNREACHABLE);
            }
            self.bind_each_child(node);
            self.in_assignment_pattern = save_in_assignment_pattern;
            return;
        }

        if (SyntaxKind::FIRST_STATEMENT as u16) <= (kind as u16)
            && (kind as u16) <= (SyntaxKind::LAST_STATEMENT as u16)
        {
            // PORT: Go sets `FlowNodeData().FlowNode` when the node has flow data, which is `setFlowNode`.
            let current_flow = self.current_flow;
            self.set_flow_node(node, current_flow);
        }

        match kind {
            SyntaxKind::WhileStatement => self.bind_while_statement(node),
            SyntaxKind::DoStatement => self.bind_do_statement(node),
            SyntaxKind::ForStatement => self.bind_for_statement(node),
            SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement => {
                self.bind_for_in_or_for_of_statement(node)
            }
            SyntaxKind::IfStatement => self.bind_if_statement(node),
            SyntaxKind::ReturnStatement => self.bind_return_statement(node),
            SyntaxKind::ThrowStatement => self.bind_throw_statement(node),
            SyntaxKind::BreakStatement => self.bind_break_statement(node),
            SyntaxKind::ContinueStatement => self.bind_continue_statement(node),
            SyntaxKind::TryStatement => self.bind_try_statement(node),
            SyntaxKind::SwitchStatement => self.bind_switch_statement(node),
            SyntaxKind::CaseBlock => self.bind_case_block(node),
            SyntaxKind::CaseClause | SyntaxKind::DefaultClause => {
                self.bind_case_or_default_clause(node)
            }
            SyntaxKind::ExpressionStatement => self.bind_expression_statement(node),
            SyntaxKind::LabeledStatement => self.bind_labeled_statement(node),
            SyntaxKind::PrefixUnaryExpression => self.bind_prefix_unary_expression_flow(node),
            SyntaxKind::PostfixUnaryExpression => self.bind_postfix_unary_expression_flow(node),
            SyntaxKind::BinaryExpression => {
                let bin = match binary {
                    Some(bin) => *bin,
                    None => self.binary_view(node),
                };
                if bin.is_destructuring_assignment(self.ast) {
                    // Carry over whether we are in an assignment pattern to
                    // binary expressions that could actually be an initializer
                    self.in_assignment_pattern = save_in_assignment_pattern;
                    self.bind_destructuring_assignment_flow(&bin);
                    return;
                }
                self.bind_binary_expression_flow(node, &bin);
            }
            SyntaxKind::DeleteExpression => self.bind_delete_expression_flow(node),
            SyntaxKind::ConditionalExpression => self.bind_conditional_expression_flow(node),
            SyntaxKind::VariableDeclaration => self.bind_variable_declaration_flow(node),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.bind_access_expression_flow(node);
            }
            SyntaxKind::CallExpression => self.bind_call_expression_flow(node),
            SyntaxKind::NonNullExpression => self.bind_non_null_expression_flow(node),
            SyntaxKind::SourceFile => {
                // PORT: Go `sourceFile.Statements` (the NodeList field) via `StatementList()`.
                self.bind_each_statement_functions_first(node.statement_list(self.ast));
                self.bind(node.end_of_file_token(self.ast));
            }
            SyntaxKind::Block | SyntaxKind::ModuleBlock => {
                self.bind_each_statement_functions_first(node.statement_list(self.ast));
            }
            SyntaxKind::BindingElement => self.bind_binding_element_flow(node),
            SyntaxKind::Parameter => self.bind_parameter_flow(node),
            SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::SpreadElement => {
                self.in_assignment_pattern = save_in_assignment_pattern;
                self.bind_each_child(node);
            }
            _ => self.bind_each_child(node),
        }
        self.in_assignment_pattern = save_in_assignment_pattern;
    }

    // Go: binder/binder.go:1745 bindEachChild
    // PERF: R2-5. A published store node walks its child links
    // (`frozen_store_children`): the same children in the same order as
    // `for_each_child`, from the first child and next sibling of each slot,
    // so a node that the binder only passes through (type references,
    // unions) never loads its data.
    // bindfast1: a node of a freeable file version (an edited file) walks
    // the link column of its version (`version_links`), so its walk skips
    // the scoped node data reads too.
    // Debug builds compare the walk with `for_each_child`.
    pub fn bind_each_child(&mut self, node: Node) {
        // A clone of the guard (`None` for a static file), so the walk does
        // not borrow `self`.
        let version_links = self.version_links.clone();
        let children = frozen_store_children(self.ast, node).or_else(|| {
            version_links
                .as_ref()
                .and_then(|links| links.children(node))
        });
        if let Some(children) = children {
            debug_assert!(
                children.eq(node.iter_children(self.ast)),
                "R2-5 child links differ from for_each_child"
            );
            for child in children {
                // Go `ForEachChild` stops when the visitor returns true.
                if self.bind(child) {
                    break;
                }
            }
            return;
        }
        // PORT: Go passes the cached `b.bindFunc` closure; a fresh closure is equivalent.
        node.for_each_child(self.ast, &mut |child: Node| self.bind(child));
    }

    // Go: binder/binder.go:1749 bindEach
    pub fn bind_each(&mut self, nodes: &[Node]) {
        for &node in nodes {
            self.bind(node);
        }
    }

    // Go: binder/binder.go:1755 bindNodeList
    pub fn bind_node_list(&mut self, node_list: NodeList) {
        if !node_list.is_nil() {
            for node in node_list.nodes(self.ast) {
                self.bind(node);
            }
        }
    }

    // Go: binder/binder.go:1761 bindModifiers
    pub fn bind_modifiers(&mut self, modifiers: ModifierList) {
        if !modifiers.is_nil() {
            for node in modifiers.nodes(self.ast) {
                self.bind(node);
            }
        }
    }

    // Go: binder/binder.go:1767 bindEachStatementFunctionsFirst
    pub fn bind_each_statement_functions_first(&mut self, statements: NodeList) {
        let nodes = statements.nodes(self.ast);
        for node in nodes.iter() {
            if node.kind(self.ast) == SyntaxKind::FunctionDeclaration {
                self.bind(node);
            }
        }
        for node in nodes.iter() {
            if node.kind(self.ast) != SyntaxKind::FunctionDeclaration {
                self.bind(node);
            }
        }
    }

    // Go: binder/binder.go:1780 setContinueTarget
    pub fn set_continue_target(&mut self, node: Node, target: FlowNodeId) -> FlowNodeId {
        let mut label = self.active_label_list.clone();
        let mut node = node;
        while let Some(current) = label.clone() {
            if node.parent(self.ast).kind(self.ast) != SyntaxKind::LabeledStatement {
                break;
            }
            current.borrow_mut().continue_target = target;
            label = current.borrow().next.clone();
            node = node.parent(self.ast);
        }
        target
    }

    // Go: binder/binder.go:1790 doWithConditionalBranches
    pub fn do_with_conditional_branches(
        &mut self,
        action: &mut dyn FnMut(&mut Binder<'a>, Node) -> bool,
        value: Node,
        true_target: FlowNodeId,
        false_target: FlowNodeId,
    ) {
        let saved_true_target = self.current_true_target;
        let saved_false_target = self.current_false_target;
        self.current_true_target = true_target;
        self.current_false_target = false_target;
        action(self, value);
        self.current_true_target = saved_true_target;
        self.current_false_target = saved_false_target;
    }

    // Go: binder/binder.go:1800 bindCondition
    pub fn bind_condition(
        &mut self,
        node: Node,
        true_target: FlowNodeId,
        false_target: FlowNodeId,
    ) {
        self.do_with_conditional_branches(
            &mut |b: &mut Binder, n: Node| b.bind(n),
            node,
            true_target,
            false_target,
        );
        self.bind_condition_flows(node, true_target, false_target);
    }

    /// The end of `bind_condition`, after `node` is bound: the true and
    /// false condition flows, unless `node` makes its own (a logical
    /// expression or an outermost optional chain). The binary frames
    /// (`bind_binary_expression_flow`) run it for an operand they bind.
    #[inline]
    pub fn bind_condition_flows(
        &mut self,
        node: Node,
        true_target: FlowNodeId,
        false_target: FlowNodeId,
    ) {
        if node.is_nil()
            || !is_logical_assignment_expression(self.ast, node)
                && !is_logical_expression(self.ast, node)
                && !(is_optional_chain(self.ast, node)
                    && is_outermost_optional_chain(self.ast, node))
        {
            let current_flow = self.current_flow;
            let true_flow =
                self.create_flow_condition(FlowFlags::TRUE_CONDITION, current_flow, node);
            self.add_antecedent(true_target, true_flow);
            let current_flow = self.current_flow;
            let false_flow =
                self.create_flow_condition(FlowFlags::FALSE_CONDITION, current_flow, node);
            self.add_antecedent(false_target, false_flow);
        }
    }

    // Go: binder/binder.go:1808 bindIterativeStatement
    pub fn bind_iterative_statement(
        &mut self,
        node: Node,
        break_target: FlowNodeId,
        continue_target: FlowNodeId,
    ) {
        let save_break_target = self.current_break_target;
        let save_continue_target = self.current_continue_target;
        self.current_break_target = break_target;
        self.current_continue_target = continue_target;
        self.bind(node);
        self.current_break_target = save_break_target;
        self.current_continue_target = save_continue_target;
    }
}
