//! Small Go functions that live outside the ported ranges (emitresolver.go,
//! nodebuilderimpl.go, symbolaccessibility.go) but that ported checker code
//! calls. Also the checker's synthetic flow nodes.

use crate::prelude::*;

/// File index for flow nodes that the checker creates. Go allocates
/// `&ast.FlowNode{}` values; here a thread-local list owns them.
pub const SYNTHETIC_FLOW_FILE: usize = 0xffff_ffff;

/// The synthetic flow nodes of one thread. A slot is `None` once its owner
/// frees it; a freed slot is never used again, so an id never names another
/// flow node.
#[derive(Default)]
struct SyntheticFlows {
    flows: Vec<Option<Rc<FlowNode>>>,
    /// The slots of each program version that owns flow nodes on this
    /// thread (`open_synthetic_flow_owner`), by program version id.
    owners: FxHashMap<u32, Vec<usize>>,
}

thread_local! {
    static SYNTHETIC_FLOWS: RefCell<SyntheticFlows> = RefCell::new(SyntheticFlows::default());
}

/// Reads a flow node that `new_synthetic_flow_node` created. A read of a
/// flow node whose owner freed it panics, as a read of a freed synthetic
/// node does: only the checker of the owner reads it, and the release
/// drops that checker first. The one invariant site stands where the base
/// indexed a list that the worker's exit had emptied (D-044); SAF-002 makes
/// the flow walk's reads fallible.
pub fn synthetic_flow(id: FlowNodeId) -> Rc<FlowNode> {
    let flow = SYNTHETIC_FLOWS.with(|f| f.borrow().flows.get(id.local_index()).cloned().flatten());
    flow.unwrap_or_else(|| panic!("synthetic flow node {} is freed", id.local_index()))
}

/// The synthetic flow nodes of this thread whose owner is not freed. Tests
/// read it.
#[cfg(test)]
pub(crate) fn live_synthetic_flow_count() -> usize {
    SYNTHETIC_FLOWS.with(|f| {
        f.borrow()
            .flows
            .iter()
            .filter(|flow| flow.is_some())
            .count()
    })
}

/// Adds `flow`. It belongs to the current program version when that version
/// is an owner on this thread, else to the thread.
fn push_synthetic_flow(flow: FlowNode) -> FlowNodeId {
    let owner = crate::core::try_prog().map(|program| program.id);
    SYNTHETIC_FLOWS.with(|f| {
        let mut f = f.borrow_mut();
        let slot = f.flows.len();
        f.flows.push(Some(Rc::new(flow)));
        if let Some(slots) = owner.and_then(|owner| f.owners.get_mut(&owner)) {
            slots.push(slot);
        }
        FlowNodeId::new(SYNTHETIC_FLOW_FILE, slot)
    })
}

/// Makes program version `id` an owner on this thread: the synthetic flow
/// nodes made while it is current belong to it, until
/// `free_synthetic_flow_owner(id)` frees them. The checker of a releasable
/// program version opens it (`program::program_checker`), as it opens the
/// owner of its synthetic nodes (`ast::open_synthetic_owner_once`).
pub fn open_synthetic_flow_owner(id: u32) {
    SYNTHETIC_FLOWS.with(|f| {
        f.borrow_mut().owners.entry(id).or_default();
    });
}

/// Frees the synthetic flow nodes of program version `id` on this thread
/// (`program::release_program`). Their ids must not be read again. It does
/// nothing when `id` is not an owner. A holder of a flow node (`get_flow`)
/// keeps it until it lets go.
pub fn free_synthetic_flow_owner(id: u32) {
    let freed: Vec<Rc<FlowNode>> = SYNTHETIC_FLOWS.with(|f| {
        let mut f = f.borrow_mut();
        let Some(slots) = f.owners.remove(&id) else {
            return Vec::new();
        };
        slots
            .into_iter()
            .filter_map(|slot| f.flows.get_mut(slot).and_then(Option::take))
            .collect()
    });
    drop(freed);
}

impl Checker {
    /// Go `&ast.FlowNode{Flags: flags, Node: node, Antecedent: antecedent}` in the checker.
    pub fn new_synthetic_flow_node(
        &mut self,
        flags: FlowFlags,
        node: Node,
        antecedent: FlowNodeId,
    ) -> FlowNodeId {
        push_synthetic_flow(FlowNode {
            flags,
            node,
            antecedent,
            antecedents: Vec::new(),
        })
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

    #[test]
    fn synthetic_flow_guard_survives_its_owner_free() {
        let dir = std::env::temp_dir().join(format!("flow_owner-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.ts"), "export {};\n").unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let program = crate::program::try_load_version(
            crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()),
        )
        .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
        let _ = std::fs::remove_dir_all(&dir);
        let scope = crate::core::enter_program(Some(program));
        open_synthetic_flow_owner(program.id);
        let id0 = push_synthetic_flow(FlowNode {
            flags: FlowFlags::START,
            node: Node::NIL,
            antecedent: FlowNodeId::NIL,
            antecedents: Vec::new(),
        });
        let id1 = push_synthetic_flow(FlowNode {
            flags: FlowFlags::TRUE_CONDITION,
            node: Node(1),
            antecedent: id0,
            antecedents: Vec::new(),
        });
        drop(scope);
        // Made with no current program: it belongs to the thread.
        let kept = push_synthetic_flow(FlowNode {
            flags: FlowFlags::UNREACHABLE,
            node: Node::NIL,
            antecedent: FlowNodeId::NIL,
            antecedents: Vec::new(),
        });
        let held = id0.get_flow();
        assert_eq!(held.flags, FlowFlags::START);
        {
            let flow = id1.get_flow();
            assert_eq!(flow.flags, FlowFlags::TRUE_CONDITION);
            assert_eq!(flow.node, Node(1));
            assert_eq!(flow.antecedent, id0);
        }
        free_synthetic_flow_owner(program.id);
        assert_eq!(held.flags, FlowFlags::START);
        assert!(SYNTHETIC_FLOWS.with(|f| f.borrow().flows[id1.local_index()].is_none()));
        assert_eq!(kept.get_flow().flags, FlowFlags::UNREACHABLE);
        crate::program::release_program(program);
    }
}

// Go: checker/nodebuilderimpl.go:1194 TryGetModuleSpecifierFromDeclaration
pub fn try_get_module_specifier_from_declaration(node: Node) -> Node {
    let res = try_get_module_specifier_from_declaration_worker(node);
    if res.is_nil() || !is_string_literal(res) {
        return Node::NIL;
    }
    res
}

// Go: checker/nodebuilderimpl.go:1202 tryGetModuleSpecifierFromDeclarationWorker
fn try_get_module_specifier_from_declaration_worker(node: Node) -> Node {
    match node.kind() {
        SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement => {
            let module_call = find_ancestor(node.initializer(), |n| {
                is_require_call(n, true /*requireStringLiteralLikeArgument*/) || is_import_call(n)
            });
            if module_call.is_nil() {
                return Node::NIL;
            }
            module_call.arguments().get(0)
        }
        SyntaxKind::ImportDeclaration
        | SyntaxKind::ExportDeclaration
        | SyntaxKind::JsDocImportTag => node.module_specifier(),
        SyntaxKind::ImportEqualsDeclaration => {
            let r = node.module_reference();
            if r.kind() != SyntaxKind::ExternalModuleReference {
                return Node::NIL;
            }
            r.expression()
        }
        SyntaxKind::ImportClause | SyntaxKind::NamespaceExport => node.parent().module_specifier(),
        SyntaxKind::NamespaceImport | SyntaxKind::ExportSpecifier => {
            node.parent().parent().module_specifier()
        }
        SyntaxKind::ImportSpecifier => node.parent().parent().parent().module_specifier(),
        SyntaxKind::ImportType => {
            if is_literal_import_type_node(node) {
                return node.argument().literal();
            }
            Node::NIL
        }
        _ => {
            crate::gostd::debug::assert_never(&crate::gostd::debug::kind_string(node.kind()), None)
        }
    }
}
