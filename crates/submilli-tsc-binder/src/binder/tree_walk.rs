//! The walk of a file: containers and their flags, children in binding order,
//! conditional branches and iteration statements.

use crate::binder::work;
use crate::prelude::*;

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
                self.debug_ensure_locals_container(node);
                self.add_to_container_chain(node);
            }
        } else if container_flags.intersects(ContainerFlags::IS_BLOCK_SCOPED_CONTAINER) {
            self.block_scope_container = node;
            // U1 (d): as above.
            self.debug_ensure_locals_container(node);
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
                // SUBMILLI INTERVENTION (O-132): a member's computed name,
                // bound in the member's own flow as the pin binds it, runs
                // where the class or the object literal is evaluated: one
                // call node of its range on the enclosing flow
                // (`note_call`, nothing in `pin` mode; row
                // `narrowing-across-own-calls`); Go:
                // binder/binder.go:bindContainer
                // (A property declaration's computed name with a call is
                // TS1166.)
                if matches!(
                    kind,
                    SyntaxKind::MethodDeclaration
                        | SyntaxKind::GetAccessor
                        | SyntaxKind::SetAccessor
                ) {
                    let name = node.name(self.ast);
                    if name.kind(self.ast) == SyntaxKind::ComputedPropertyName {
                        self.note_call(name);
                    }
                }
                // SUBMILLI INTERVENTION (O-136): a static field's
                // initializer, bound in its own flow as the pin binds it,
                // runs where the class is evaluated: one call node of its
                // range on the enclosing flow (`note_call`, nothing in
                // `pin` mode), whose calls and writes end a property path's
                // narrowing (row `path-narrowing-across-calls`); a
                // variable's walk (row `narrowing-across-own-calls`, O-132)
                // does not read it; Go: binder/binder.go:bindContainer
                if kind == SyntaxKind::PropertyDeclaration && has_static_modifier(self.ast, node) {
                    let initializer = node.initializer(self.ast);
                    if initializer.is_some() {
                        self.note_call(initializer);
                    }
                }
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

    /// The port's debug check that a container on the chain holds its
    /// next container (U1 (d)).
    fn debug_ensure_locals_container(&self, node: Node) {
        self.ast.debug_ensure(
            || is_locals_container(self.ast, node),
            "container chain on a node that is no locals container",
        );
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
            // SUBMILLI INTERVENTION (O-132): a `new` and a tagged template
            // run a function after their operands: a call node in
            // `submilli` mode (`note_call`), the children bound as in `pin`
            // mode; Go: binder/binder.go:bindChildren
            SyntaxKind::NewExpression | SyntaxKind::TaggedTemplateExpression => {
                self.bind_each_child(node);
                self.note_call(node);
            }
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
    // Debug builds compare the walk with `for_each_child`.
    // `#[inline]`: the `*_flow` functions that call it are on the recursion of
    // nested expressions, and the one crate inlined it into each of them;
    // the binder crate's own codegen units did not (ARC-007, D-064).
    #[inline]
    pub fn bind_each_child(&mut self, node: Node) {
        if let Some(children) = frozen_store_children(self.ast, node) {
            self.ast.debug_ensure(
                || children.eq(node.iter_children(self.ast)),
                "R2-5 child links differ from for_each_child",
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
    // Each loop walks the labels on it (`work::Walk`).
    pub fn set_continue_target(&mut self, node: Node, target: FlowNodeId) -> FlowNodeId {
        let mut walk = work::Walk::new(self.ast);
        let mut label = self.active_label_list.clone();
        let mut node = node;
        while let Some(current) = label.clone() {
            walk.step();
            if node.parent(self.ast).kind(self.ast) != SyntaxKind::LabeledStatement {
                break;
            }
            current.continue_target.set(target);
            label = current.next.clone();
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

// Go: binder/binder.go:2580 GetContainerFlags
pub fn get_container_flags(ast: &Ast, node: Node) -> ContainerFlags {
    get_container_flags_of_kind(ast, node, node.kind(ast))
}

/// `get_container_flags` for a caller that already read `node.kind()`.
pub fn get_container_flags_of_kind(ast: &Ast, node: Node, kind: SyntaxKind) -> ContainerFlags {
    match kind {
        SyntaxKind::ClassExpression
        | SyntaxKind::ClassDeclaration
        | SyntaxKind::EnumDeclaration
        | SyntaxKind::ObjectLiteralExpression
        | SyntaxKind::TypeLiteral => {
            return ContainerFlags::IS_CONTAINER;
        }
        SyntaxKind::InterfaceDeclaration => {
            return ContainerFlags::IS_CONTAINER | ContainerFlags::IS_INTERFACE;
        }
        SyntaxKind::ModuleDeclaration
        | SyntaxKind::TypeAliasDeclaration
        | SyntaxKind::MappedType
        | SyntaxKind::IndexSignature => {
            return ContainerFlags::IS_CONTAINER | ContainerFlags::HAS_LOCALS;
        }
        SyntaxKind::SourceFile => {
            return ContainerFlags::IS_CONTAINER
                | ContainerFlags::IS_CONTROL_FLOW_CONTAINER
                | ContainerFlags::HAS_LOCALS;
        }
        SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::Constructor
        | SyntaxKind::FunctionDeclaration
        | SyntaxKind::ClassStaticBlockDeclaration => {
            if matches!(
                kind,
                SyntaxKind::GetAccessor | SyntaxKind::SetAccessor | SyntaxKind::MethodDeclaration
            ) && is_object_literal_or_class_expression_method_or_accessor(ast, node)
            {
                return ContainerFlags::IS_CONTAINER
                    | ContainerFlags::IS_CONTROL_FLOW_CONTAINER
                    | ContainerFlags::HAS_LOCALS
                    | ContainerFlags::IS_FUNCTION_LIKE
                    | ContainerFlags::IS_OBJECT_LITERAL_OR_CLASS_EXPRESSION_METHOD_OR_ACCESSOR
                    | ContainerFlags::IS_THIS_CONTAINER;
            }
            // Go: fallthrough
            return ContainerFlags::IS_CONTAINER
                | ContainerFlags::IS_CONTROL_FLOW_CONTAINER
                | ContainerFlags::HAS_LOCALS
                | ContainerFlags::IS_FUNCTION_LIKE
                | ContainerFlags::IS_THIS_CONTAINER;
        }
        SyntaxKind::MethodSignature
        | SyntaxKind::CallSignature
        | SyntaxKind::FunctionType
        | SyntaxKind::ConstructSignature
        | SyntaxKind::ConstructorType => {
            return ContainerFlags::IS_CONTAINER
                | ContainerFlags::IS_CONTROL_FLOW_CONTAINER
                | ContainerFlags::HAS_LOCALS
                | ContainerFlags::IS_FUNCTION_LIKE
                | ContainerFlags::PROPAGATES_THIS_KEYWORD;
        }
        SyntaxKind::FunctionExpression => {
            return ContainerFlags::IS_CONTAINER
                | ContainerFlags::IS_CONTROL_FLOW_CONTAINER
                | ContainerFlags::HAS_LOCALS
                | ContainerFlags::IS_FUNCTION_LIKE
                | ContainerFlags::IS_FUNCTION_EXPRESSION
                | ContainerFlags::IS_THIS_CONTAINER;
        }
        SyntaxKind::ArrowFunction => {
            return ContainerFlags::IS_CONTAINER
                | ContainerFlags::IS_CONTROL_FLOW_CONTAINER
                | ContainerFlags::HAS_LOCALS
                | ContainerFlags::IS_FUNCTION_LIKE
                | ContainerFlags::IS_FUNCTION_EXPRESSION
                | ContainerFlags::PROPAGATES_THIS_KEYWORD;
        }
        SyntaxKind::ModuleBlock => {
            return ContainerFlags::IS_CONTROL_FLOW_CONTAINER;
        }
        SyntaxKind::PropertyDeclaration => {
            if node.initializer(ast).is_some() {
                return ContainerFlags::IS_CONTROL_FLOW_CONTAINER
                    | ContainerFlags::IS_THIS_CONTAINER;
            } else {
                return ContainerFlags::NONE;
            }
        }
        SyntaxKind::CatchClause
        | SyntaxKind::ForStatement
        | SyntaxKind::ForInStatement
        | SyntaxKind::ForOfStatement
        | SyntaxKind::CaseBlock => {
            return ContainerFlags::IS_BLOCK_SCOPED_CONTAINER | ContainerFlags::HAS_LOCALS;
        }
        SyntaxKind::Block => {
            if is_function_like(ast, node.parent(ast))
                || is_class_static_block_declaration(ast, node.parent(ast))
            {
                return ContainerFlags::NONE;
            } else {
                return ContainerFlags::IS_BLOCK_SCOPED_CONTAINER | ContainerFlags::HAS_LOCALS;
            }
        }
        _ => {}
    }
    ContainerFlags::NONE
}
