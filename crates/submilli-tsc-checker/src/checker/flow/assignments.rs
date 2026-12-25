//! Which symbols are assigned, and where: assignment marking and definite
//! assignment.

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

impl<'a> Checker<'a> {
    // Go: checker/checker.go:32115 isSomeSymbolAssigned
    // Check if a parameter or catch variable (or their bindings elements) is assigned anywhere
    pub fn is_some_symbol_assigned(&mut self, root_declaration: Node) -> bool {
        self.is_some_symbol_assigned_worker(root_declaration.name(self.ast))
    }

    // Go: checker/checker.go:32119 isSomeSymbolAssignedWorker
    pub fn is_some_symbol_assigned_worker(&mut self, node: Node) -> bool {
        if node.kind(self.ast) == SyntaxKind::Identifier {
            let symbol = self.get_symbol_of_declaration(node.parent(self.ast));
            return self.is_symbol_assigned(symbol);
        }
        node.elements(self.ast).iter().any(|e| {
            e.name(self.ast).is_some() && self.is_some_symbol_assigned_worker(e.name(self.ast))
        })
    }

    // Check if a parameter, catch variable, or mutable local variable is definitely assigned anywhere
    // Go: checker/flow.go:2655 isSymbolAssignedDefinitely
    pub fn is_symbol_assigned_definitely(&mut self, symbol: SymbolId) -> bool {
        self.ensure_assignments_marked(symbol);
        self.marked_assignment_symbol_links
            .get(symbol)
            .has_definite_assignment
    }

    // Check if a parameter, catch variable, or mutable local variable is assigned anywhere
    // Go: checker/flow.go:2661 isSymbolAssigned
    pub fn is_symbol_assigned(&mut self, symbol: SymbolId) -> bool {
        self.ensure_assignments_marked(symbol);
        self.marked_assignment_symbol_links
            .get(symbol)
            .last_assignment_pos
            != 0
    }

    // Return true if there are no assignments to the given symbol or if the given location
    // is past the last assignment to the symbol.
    // Go: checker/flow.go:2668 isPastLastAssignment
    pub fn is_past_last_assignment(&mut self, symbol: SymbolId, location: Node) -> bool {
        self.ensure_assignments_marked(symbol);
        let last_assignment_pos = self
            .marked_assignment_symbol_links
            .get(symbol)
            .last_assignment_pos;
        last_assignment_pos == 0
            || location.is_some() && last_assignment_pos < location.pos(self.ast)
    }

    // Go: checker/flow.go:2674 ensureAssignmentsMarked
    pub fn ensure_assignments_marked(&mut self, symbol: SymbolId) {
        let parent = find_ancestor(self.ast, self.sym(symbol).value_declaration, |n| {
            is_function_or_source_file(self.ast, n)
        });
        if parent.is_nil() {
            return;
        }
        let links = self.node_links.get(parent);
        if !links.flags.intersects(NodeCheckFlags::ASSIGNMENTS_MARKED) {
            links.flags |= NodeCheckFlags::ASSIGNMENTS_MARKED;
            if !self.has_parent_with_assignments_marked(parent) {
                let mark_node_assignments = self.mark_node_assignments.clone();
                mark_node_assignments(self, parent);
            }
        }
    }

    // Go: checker/flow.go:2688 hasParentWithAssignmentsMarked
    pub fn has_parent_with_assignments_marked(&mut self, node: Node) -> bool {
        find_ancestor(self.ast, node.parent(self.ast), |node: Node| -> bool {
            is_function_or_source_file(self.ast, node)
                && self
                    .node_links
                    .get(node)
                    .flags
                    .intersects(NodeCheckFlags::ASSIGNMENTS_MARKED)
        })
        .is_some()
    }

    // For all assignments within the given root node, record the last assignment source position for all
    // referenced parameters and mutable local variables. When assignments occur in nested functions  or
    // references occur in export specifiers, record math.MaxInt32 as the assignment position. When
    // assignments occur in compound statements, record the ending source position of the compound statement
    // as the assignment position (this is more conservative than full control flow analysis, but requires
    // only a single walk over the AST).
    // Go: checker/flow.go:2700 markNodeAssignmentsWorker
    // PERF: the kind is read once, and the walk calls this worker directly.
    // `c.markNodeAssignments` is always this worker (`checker/symbols/name_lookup.rs`), so the
    // `Rc` closure clone and call per node are not needed.
    pub fn mark_node_assignments_worker(&mut self, node: Node) -> bool {
        let kind = node.kind(self.ast);
        match kind {
            SyntaxKind::Identifier => {
                // SUBMILLI INTERVENTION (O-203): a name written through an
                // assertion is assigned (`hook_marked_target`, row
                // `asserted-write-narrowing`); Go:
                // checker/checker.go:markNodeAssignments
                let target = self.hook_marked_target(node);
                let assignment_kind = get_assignment_target_kind(self.ast, target);
                if assignment_kind != AssignmentKind::NONE {
                    let symbol = self.get_resolved_symbol(node);
                    if self.is_parameter_or_mutable_local_variable(symbol) {
                        let pos = self
                            .marked_assignment_symbol_links
                            .get(symbol)
                            .last_assignment_pos;
                        if pos == 0 || pos != i32::MAX {
                            let value_declaration = self.sym(symbol).value_declaration;
                            let referencing_function = find_ancestor(self.ast, node, |n| {
                                is_function_or_source_file(self.ast, n)
                            });
                            let declaring_function =
                                find_ancestor(self.ast, value_declaration, |n| {
                                    is_function_or_source_file(self.ast, n)
                                });
                            let last_assignment_pos = if referencing_function == declaring_function
                            {
                                self.extend_assignment_position(node, value_declaration)
                            } else {
                                i32::MAX
                            };
                            self.marked_assignment_symbol_links
                                .get(symbol)
                                .last_assignment_pos = last_assignment_pos;
                        }
                        if assignment_kind == AssignmentKind::DEFINITE {
                            self.marked_assignment_symbol_links
                                .get(symbol)
                                .has_definite_assignment = true;
                        }
                    }
                }
                return false;
            }
            SyntaxKind::ExportSpecifier => {
                let export_declaration = node.parent(self.ast).parent(self.ast);
                let name = node.property_name_or_name(self.ast);
                if !node.is_type_only(self.ast)
                    && !export_declaration.is_type_only(self.ast)
                    && export_declaration.module_specifier(self.ast).is_nil()
                    && !is_string_literal(self.ast, name)
                {
                    let symbol = self.resolve_entity_name(
                        name,
                        SymbolFlags::VALUE,
                        true, /*ignoreErrors*/
                        true, /*dontResolveAlias*/
                        Node::NIL,
                    );
                    if symbol.is_some() && self.is_parameter_or_mutable_local_variable(symbol) {
                        let links = self.marked_assignment_symbol_links.get(symbol);
                        links.last_assignment_pos = i32::MAX;
                    }
                }
                return false;
            }
            SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration => {
                return false;
            }
            _ => {}
        }
        if is_type_node_kind(kind) {
            return false;
        }
        node.for_each_child(self.ast, &mut |child: Node| -> bool {
            self.mark_node_assignments_worker(child)
        })
    }

    // Extend the position of the given assignment target node to the end of any intervening variable statement,
    // expression statement, compound statement, or class declaration occurring between the node and the given
    // declaration node.
    // Go: checker/flow.go:2749 extendAssignmentPosition
    pub fn extend_assignment_position(&mut self, node: Node, declaration: Node) -> i32 {
        let mut node = node;
        let mut pos = node.pos(self.ast);
        while node.is_some() && node.pos(self.ast) > declaration.pos(self.ast) {
            match node.kind(self.ast) {
                SyntaxKind::VariableStatement
                | SyntaxKind::ExpressionStatement
                | SyntaxKind::IfStatement
                | SyntaxKind::DoStatement
                | SyntaxKind::WhileStatement
                | SyntaxKind::ForStatement
                | SyntaxKind::ForInStatement
                | SyntaxKind::ForOfStatement
                | SyntaxKind::WithStatement
                | SyntaxKind::SwitchStatement
                | SyntaxKind::TryStatement
                | SyntaxKind::ClassDeclaration => {
                    pos = node.end(self.ast);
                }
                _ => {}
            }
            node = node.parent(self.ast);
        }
        pos
    }
}
