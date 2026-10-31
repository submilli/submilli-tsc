//! Small Go functions that live outside the ported ranges (emitresolver.go,
//! nodebuilderimpl.go, symbolaccessibility.go) but that ported checker code
//! calls. Also the checker's synthetic flow nodes.

use crate::prelude::*;

/// File index for flow nodes that the checker creates. Go allocates
/// `&ast.FlowNode{}` values; here the checker that makes one owns it
/// (`Checker::synthetic_flows`), and the low half of its id is its index
/// there, so the id means nothing to another checker.
pub const SYNTHETIC_FLOW_FILE: usize = 0xffff_ffff;

impl Checker {
    /// Go `&ast.FlowNode{Flags: flags, Node: node, Antecedent: antecedent}` in the checker.
    pub fn new_synthetic_flow_node(
        &mut self,
        flags: FlowFlags,
        node: Node,
        antecedent: FlowNodeId,
    ) -> FlowNodeId {
        let id = FlowNodeId::new(SYNTHETIC_FLOW_FILE, self.synthetic_flows.len());
        self.synthetic_flows.push(Rc::new(FlowNode {
            flags,
            node,
            antecedent,
            antecedents: Vec::new(),
        }));
        id
    }

    /// Reads a flow node that `new_synthetic_flow_node` made. A flow walk
    /// reads only the ids of its own checker, so `flow` has an entry. Nothing
    /// tells the ids of two checkers apart: an id of another checker that is
    /// in range reads a flow node of this one, and only an id past the end
    /// stops here. Nothing outside a checker keeps an id. This is the
    /// invariant site of D-044, which SAF-002 makes fallible.
    pub(crate) fn synthetic_flow(&self, flow: FlowNodeId) -> Rc<FlowNode> {
        match self.synthetic_flows.get(flow.local_index()) {
            Some(data) => Rc::clone(data),
            None => panic!(
                "flow node {} is past the end of this checker's list",
                flow.local_index()
            ),
        }
    }

    /// Go `*FlowNode` dereference of a flow node of this checker's program
    /// or of this checker. The guard holds the read; copy the fields out
    /// rather than keep it.
    pub(crate) fn flow_ref(&self, flow: FlowNodeId) -> FlowRef {
        if flow.file_index() == SYNTHETIC_FLOW_FILE {
            return FlowRef::Synthetic(self.synthetic_flow(flow));
        }
        flow.get_flow(self.ast)
    }

    // Go: checker/emitresolver.go:383 isConstEnumOrConstEnumOnlyModule
    pub fn is_const_enum_or_const_enum_only_module(&self, s: SymbolId) -> bool {
        self.is_const_enum_symbol(s)
            || self
                .sym(s)
                .flags
                .intersects(SymbolFlags::CONST_ENUM_ONLY_MODULE)
    }

    // Go: checker/symbolaccessibility.go:657 compareSymbolChainsWorker
    pub fn compare_symbol_chains_worker(&mut self, a: &[SymbolId], b: &[SymbolId]) -> i32 {
        let chain_len = a.len() as i32 - b.len() as i32;
        if chain_len != 0 {
            return chain_len;
        }
        for idx in 0..a.len() {
            let comparison = self.compare_symbols(a[idx], b[idx]);
            if comparison != 0 {
                return comparison;
            }
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `f` on the checker of a new program of `text`, and releases the
    /// program after it.
    fn with_program_checker<R>(
        ast: &'static Ast,
        text: &str,
        f: impl FnOnce(&mut Checker) -> R,
    ) -> R {
        let dir = std::env::temp_dir().join(format!(
            "flow_owner-{}-{}",
            std::process::id(),
            crate::core::next_program_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.ts"), text).unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let program = crate::program::try_load_version(
            ast,
            crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
        )
        .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
        let _ = std::fs::remove_dir_all(&dir);
        let scope = crate::core::enter_program(Some(program));
        let result = crate::program::with_checker(ast, f);
        drop(scope);
        crate::program::release_program(program);
        result
    }

    fn new_flow(c: &mut Checker, flags: FlowFlags, antecedent: FlowNodeId) -> FlowNodeId {
        c.new_synthetic_flow_node(flags, Node::NIL, antecedent)
    }

    #[test]
    fn synthetic_flows_are_read_through_their_checker() {
        let ast = Ast::registry();
        with_program_checker(ast, "export {};\n", |c| {
            let start = new_flow(c, FlowFlags::START, FlowNodeId::NIL);
            let condition = new_flow(c, FlowFlags::TRUE_CONDITION, start);
            assert_eq!(c.flow_ref(start).flags, FlowFlags::START);
            let flow = c.flow_ref(condition);
            assert_eq!(flow.flags, FlowFlags::TRUE_CONDITION);
            assert_eq!(flow.antecedent, start);
        });
    }

    // I-007: the arena was a list of the thread, which grew by a slot per
    // flow node for as long as the thread lived. Each checker now starts
    // with no flow nodes, and a flow node goes with its checker unless a
    // reader still holds it.
    #[test]
    fn synthetic_flows_go_with_their_checker() {
        let ast = Ast::registry();
        let (first, held) = with_program_checker(ast, "export {};\n", |c| {
            assert!(c.synthetic_flows.is_empty());
            let first = new_flow(c, FlowFlags::START, FlowNodeId::NIL);
            let held = c.flow_ref(first);
            (Rc::downgrade(&c.synthetic_flows[first.local_index()]), held)
        });
        assert_eq!(held.flags, FlowFlags::START);
        assert!(first.upgrade().is_some(), "a reader keeps its flow node");
        drop(held);
        assert!(first.upgrade().is_none(), "the checker's list is gone");
    }

    // Each checker numbers its flow nodes from 0, so a program no longer sees
    // the slots of the one before it (D-044's freed slots). The same id in
    // two checkers names two flow nodes: an id means nothing outside its
    // checker (`synthetic_flow`).
    #[test]
    fn checkers_of_one_thread_own_separate_synthetic_flows() {
        let ast = Ast::registry();
        let first = with_program_checker(ast, "export {};\n", |c| {
            new_flow(c, FlowFlags::START, FlowNodeId::NIL)
        });
        let second = with_program_checker(ast, "export {};\n", |c| {
            let id = new_flow(c, FlowFlags::UNREACHABLE, FlowNodeId::NIL);
            assert_eq!(c.flow_ref(id).flags, FlowFlags::UNREACHABLE);
            id
        });
        assert_eq!(first, second, "each checker starts at slot 0");
    }

    #[test]
    #[should_panic(expected = "is past the end of this checker's list")]
    fn a_flow_id_past_the_list_stops_at_the_invariant_site() {
        let ast = Ast::registry();
        with_program_checker(ast, "export {};\n", |c| {
            let _ = c.synthetic_flow(FlowNodeId::new(SYNTHETIC_FLOW_FILE, 0));
        });
    }
}

// Go: checker/nodebuilderimpl.go:1194 TryGetModuleSpecifierFromDeclaration
pub fn try_get_module_specifier_from_declaration(ast: &Ast, node: Node) -> Node {
    let res = try_get_module_specifier_from_declaration_worker(ast, node);
    if res.is_nil() || !is_string_literal(ast, res) {
        return Node::NIL;
    }
    res
}

// Go: checker/nodebuilderimpl.go:1202 tryGetModuleSpecifierFromDeclarationWorker
fn try_get_module_specifier_from_declaration_worker(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement => {
            let module_call = find_ancestor(ast, node.initializer(ast), |n| {
                is_require_call(ast, n, true /*requireStringLiteralLikeArgument*/)
                    || is_import_call(ast, n)
            });
            if module_call.is_nil() {
                return Node::NIL;
            }
            module_call.arguments(ast).get(0)
        }
        SyntaxKind::ImportDeclaration
        | SyntaxKind::ExportDeclaration
        | SyntaxKind::JsDocImportTag => node.module_specifier(ast),
        SyntaxKind::ImportEqualsDeclaration => {
            let r = node.module_reference(ast);
            if r.kind(ast) != SyntaxKind::ExternalModuleReference {
                return Node::NIL;
            }
            r.expression(ast)
        }
        SyntaxKind::ImportClause | SyntaxKind::NamespaceExport => {
            node.parent(ast).module_specifier(ast)
        }
        SyntaxKind::NamespaceImport | SyntaxKind::ExportSpecifier => {
            node.parent(ast).parent(ast).module_specifier(ast)
        }
        SyntaxKind::ImportSpecifier => node
            .parent(ast)
            .parent(ast)
            .parent(ast)
            .module_specifier(ast),
        SyntaxKind::ImportType => {
            if is_literal_import_type_node(ast, node) {
                return node.argument(ast).literal(ast);
            }
            Node::NIL
        }
        _ => crate::gostd::debug::assert_never(
            &crate::gostd::debug::kind_string(node.kind(ast)),
            None,
        ),
    }
}
