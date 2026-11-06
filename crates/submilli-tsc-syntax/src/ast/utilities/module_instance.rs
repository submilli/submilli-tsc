//! Whether a namespace is instantiated (`get_module_instance_state`), with the
//! walk's explicit ancestor stack.

use crate::gostd::slices::pointer_append_capacity;
use crate::prelude::*;

// GetModuleInstanceState is used during binding as well as in transformations and tests, and therefore may be invoked
// with a node that does not yet have its `Parent` pointer set. In this case, an `ancestors` represents a stack of
// virtual `Parent` pointers that can be used to walk up the tree. Since `getModuleInstanceStateForAliasTarget` may
// potentially walk up out of the provided `Node`, merely setting the parent pointers for a given `ModuleDeclaration`
// prior to invoking `GetModuleInstanceState` is not sufficient. It is, however, necessary that the `Parent` pointers
// for all ancestors of the `Node` provided to `GetModuleInstanceState` have been set.

// A Go `[]*Node` value of the `ancestors` stack, as a slice header: `len` entries from slot `start` of the
// call's `ModuleInstanceWalk`, in a backing array of capacity `cap`. `NIL` is Go's nil slice.
#[derive(Clone, Copy)]
struct Ancestors {
    start: u32,
    len: u32,
    cap: u32,
}

impl Ancestors {
    const NIL: Self = Self {
        start: 0,
        len: 0,
        cap: 0,
    };
}

// The state of one GetModuleInstanceState call: Go's `visited` map and the backing arrays of its `ancestors`
// slices.
// PORT: Go `append` writes into the backing array while the capacity allows, and `ancestors[:n]` keeps the
// capacity. So a push after a pop writes over entries that an outer frame still holds, and that frame's next
// getModuleInstanceStateForAliasTarget walk reads them: it can then search blocks that are not ancestors of
// the specifier, and the state differs from the real scope in both directions. The port keeps Go's arrays and
// capacities so that each walk reads what Go reads. `visited` is keyed by the Node handle instead of Go
// `NodeId` (same identity).
#[derive(Default)]
struct ModuleInstanceWalk {
    visited: FxHashMap<Node, ModuleInstanceState>,
    // The slots of all live backing arrays, one array after the other.
    slots: Vec<Node>,
    // The nodes the walk visited and the statements and ancestors its alias
    // target searches read, which the binder charges (D-072).
    steps: usize,
    // The steps the binder can still pay for: past them the walk stops (its
    // answer then does not matter, as the binder's charge latches its limit).
    max_steps: usize,
}

impl ModuleInstanceWalk {
    /// True once the walk has taken more steps than `max_steps`.
    #[inline]
    fn exhausted(&self) -> bool {
        self.steps > self.max_steps
    }
}

impl ModuleInstanceWalk {
    // Push a virtual parent pointer onto `ancestors` and return it.
    // PORT: Go `append(ancestors, parent)`. `stack_store` is true while the calling frame's 32-byte stack store
    // for this append is unused: for an append that does not escape, Go 1.27 gives the first append to an
    // empty slice in a frame that store (cap 4) instead of calling growslice (cmd/compile ssagen
    // `(*state).append`).
    // Go: ast/utilities.go:2428 pushAncestor
    #[inline]
    fn push_ancestor(
        &mut self,
        ancestors: Ancestors,
        parent: Node,
        stack_store: &mut bool,
    ) -> Ancestors {
        let Ancestors { start, len, cap } = ancestors;
        if len < cap
            && let Some(slot) = self.slots.get_mut(slot_of(start, len))
        {
            *slot = parent;
            return Ancestors {
                start,
                // `len < cap`, so this does not saturate.
                len: len.saturating_add(1),
                cap,
            };
        }
        self.grow_ancestors(ancestors, parent, stack_store)
    }

    // The `append` of push_ancestor to a full slice: a new backing array at the end of `slots`.
    #[inline(never)]
    fn grow_ancestors(
        &mut self,
        ancestors: Ancestors,
        parent: Node,
        stack_store: &mut bool,
    ) -> Ancestors {
        let Ancestors { start, len, cap } = ancestors;
        let new_cap = if len == 0 && std::mem::take(stack_store) {
            4
        } else {
            pointer_append_capacity(cap as usize, (len as usize).saturating_add(1))
        };
        let new_start = self.slots.len();
        // The copy and the new capacity are work of the walk's step: one step
        // for each 64 slots written (a step is a node visit with a map write).
        self.steps = self
            .steps
            .saturating_add((len as usize).saturating_add(new_cap) / 64);
        // Go copies the slice into the new backing array.
        for i in 0..len {
            let entry = self
                .slots
                .get(slot_of(start, i))
                .copied()
                .unwrap_or_default();
            self.slots.push(entry);
        }
        self.slots.push(parent);
        self.slots
            .resize(new_start.saturating_add(new_cap), Node::NIL);
        // The stacks of one walk are a few thousand slots, far below `u32::MAX`.
        let word = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Ancestors {
            start: word(new_start),
            len: len.saturating_add(1),
            cap: word(new_cap),
        }
    }

    // If a virtual `Parent` exists on the stack, returns the previous stack entry and the virtual `Parent`.
    // Otherwise, we return `nil` and the value of `node.Parent`.
    // Go: ast/utilities.go:2434 popAncestor
    #[inline]
    fn pop_ancestor(&self, ast: &Ast, ancestors: Ancestors, node: Node) -> (Ancestors, Node) {
        let Some(len) = ancestors.len.checked_sub(1) else {
            return (Ancestors::NIL, node.parent(ast));
        };
        let parent = self
            .slots
            .get(slot_of(ancestors.start, len))
            .copied()
            .unwrap_or_default();
        (Ancestors { len, ..ancestors }, parent)
    }
}

/// The slot of entry `i` of a stack that starts at slot `start`.
#[inline]
fn slot_of(start: u32, i: u32) -> usize {
    (start as usize).saturating_add(i as usize)
}

// Go type ModuleInstanceState (ast/utilities.go:2294) lives in crate::flags.

// Go: ast/utilities.go:2451 GetModuleInstanceState
pub fn get_module_instance_state(ast: &Ast, node: Node) -> ModuleInstanceState {
    get_module_instance_state_counted(ast, node, &mut 0, usize::MAX)
}

/// `get_module_instance_state`, adding the nodes its walk visits and the
/// statements, declarations and ancestors its alias target searches read to
/// `steps` (the binder charges them, D-072: each nested namespace walks its
/// whole body, and each export specifier searches its blocks; a push onto a
/// full ancestor stack copies it, one step for each 64 slots). Past
/// `max_steps` steps the walk stops at the next node it visits and answers
/// `INSTANTIATED`: after the rest of a specifier's search at most, which is
/// linear in the file. One call can
/// cost the product of the specifiers and the declarations of a namespace, so
/// it stops at what the binder can still pay for, before the charge.
pub fn get_module_instance_state_counted(
    ast: &Ast,
    node: Node,
    steps: &mut usize,
    max_steps: usize,
) -> ModuleInstanceState {
    // PORT: Go passes a nil `visited` map and getModuleInstanceStateCached allocates it on first use.
    // Every later call shares that map, so allocating it here is equivalent.
    let mut walk = ModuleInstanceWalk {
        visited: FxHashMap::default(),
        slots: Vec::new(),
        steps: 0,
        max_steps,
    };
    let state = get_module_instance_state_unexported(ast, node, Ancestors::NIL, &mut walk);
    *steps = steps.saturating_add(walk.steps);
    state
}

// PORT: Go `getModuleInstanceState` has the same snake name as the exported
// `GetModuleInstanceState`. The exported one keeps the plain name because
// other packages call it; this private one gets the `_unexported` suffix.
// Go: ast/utilities.go:2455 getModuleInstanceState
fn get_module_instance_state_unexported(
    ast: &Ast,
    node: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    let body = node.body(ast);
    if body.is_some() {
        let ancestors = walk.push_ancestor(ancestors, node, &mut true);
        get_module_instance_state_cached(ast, body, ancestors, walk)
    } else {
        ModuleInstanceState::INSTANTIATED
    }
}

// Go: ast/utilities.go:2464 getModuleInstanceStateCached
fn get_module_instance_state_cached(
    ast: &Ast,
    node: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    walk.steps = walk.steps.saturating_add(1);
    if walk.exhausted() {
        return ModuleInstanceState::INSTANTIATED;
    }
    if let Some(&cached) = walk.visited.get(&node) {
        if cached != ModuleInstanceState::UNKNOWN {
            return cached;
        }
        return ModuleInstanceState::NON_INSTANTIATED;
    }
    walk.visited.insert(node, ModuleInstanceState::UNKNOWN);
    // PORT: the arrays that the worker makes are dead when it returns, because no caller holds a slice of them
    // (Go's GC frees them). Its writes into older arrays stay. So the walk keeps only the arrays of the frames on
    // the call stack.
    let live = walk.slots.len();
    let result = get_module_instance_state_worker(ast, node, ancestors, walk);
    walk.slots.truncate(live);
    walk.visited.insert(node, result);
    result
}

/// The `NamedExports` arm of `get_module_instance_state_worker`. It is out of
/// line because the iterator of an owned list would grow the frame of a
/// recursion over the source (I-010).
#[inline(never)]
fn get_module_instance_state_of_named_exports(
    ast: &Ast,
    node: Node,
    export_clause: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    let mut state = ModuleInstanceState::NON_INSTANTIATED;
    let ancestors = walk.push_ancestor(ancestors, node, &mut true);
    let ancestors = walk.push_ancestor(ancestors, export_clause, &mut true);
    for specifier in export_clause.elements(ast) {
        let specifier_state =
            get_module_instance_state_for_alias_target(ast, specifier, ancestors, walk);
        if specifier_state > state {
            state = specifier_state;
        }
        if state == ModuleInstanceState::INSTANTIATED {
            return state;
        }
    }
    state
}

// Go: ast/utilities.go:2481 getModuleInstanceStateWorker
fn get_module_instance_state_worker(
    ast: &Ast,
    node: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    // A module is uninstantiated if it contains only
    match node.kind(ast) {
        SyntaxKind::InterfaceDeclaration | SyntaxKind::TypeAliasDeclaration => {
            return ModuleInstanceState::NON_INSTANTIATED;
        }
        SyntaxKind::EnumDeclaration => {
            if is_enum_const(ast, node) {
                return ModuleInstanceState::CONST_ENUM_ONLY;
            }
        }
        SyntaxKind::ImportDeclaration | SyntaxKind::ImportEqualsDeclaration => {
            if !has_syntactic_modifier(ast, node, ModifierFlags::EXPORT) {
                return ModuleInstanceState::NON_INSTANTIATED;
            }
        }
        SyntaxKind::ExportDeclaration => {
            let export_clause = node.export_clause(ast);
            if node.module_specifier(ast).is_nil()
                && export_clause.is_some()
                && export_clause.kind(ast) == SyntaxKind::NamedExports
            {
                return get_module_instance_state_of_named_exports(
                    ast,
                    node,
                    export_clause,
                    ancestors,
                    walk,
                );
            }
        }
        SyntaxKind::ModuleBlock => {
            let mut state = ModuleInstanceState::NON_INSTANTIATED;
            let ancestors = walk.push_ancestor(ancestors, node, &mut true);
            node.for_each_child(ast, &mut |n: Node| -> bool {
                let child_state = get_module_instance_state_cached(ast, n, ancestors, walk);
                match child_state {
                    ModuleInstanceState::NON_INSTANTIATED => {
                        return false;
                    }
                    ModuleInstanceState::CONST_ENUM_ONLY => {
                        state = ModuleInstanceState::CONST_ENUM_ONLY;
                        return false;
                    }
                    ModuleInstanceState::INSTANTIATED => {
                        state = ModuleInstanceState::INSTANTIATED;
                        return true;
                    }
                    _ => {}
                }
                // Go panics: an internal error, and the walk stops.
                ast.fail("Unhandled case in getModuleInstanceStateWorker");
                true
            });
            return state;
        }
        SyntaxKind::ModuleDeclaration => {
            return get_module_instance_state_unexported(ast, node, ancestors, walk);
        }
        _ => {}
    }
    ModuleInstanceState::INSTANTIATED
}

// Go: ast/utilities.go:2535 getModuleInstanceStateForAliasTarget
fn get_module_instance_state_for_alias_target(
    ast: &Ast,
    node: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    let name = node.property_name_or_name(ast);
    if name.kind(ast) != SyntaxKind::Identifier {
        // Skip for invalid syntax like this: export { "x" }
        return ModuleInstanceState::INSTANTIATED;
    }
    let name_text = name.text_name(ast);
    // PORT: the frame's stack store for the push below. One store serves every iteration of the loop, so only
    // the first push onto an empty stack gets it (see push_ancestor).
    let mut stack_store = true;
    let (mut ancestors, mut p) = walk.pop_ancestor(ast, ancestors, node);
    while p.is_some() {
        if is_block(ast, p) || is_module_block(ast, p) || is_source_file(ast, p) {
            let mut found = ModuleInstanceState::UNKNOWN;
            let statements_ancestors = walk.push_ancestor(ancestors, p, &mut stack_store);
            // PERF: the lists are read in place, as Go ranges over them. A heap copy of each block's statements for
            // each specifier was about half of deep-nested-1500-preserve (followups82).
            for statement in p.statements(ast) {
                walk.steps = walk.steps.saturating_add(1);
                if node_has_name_counted(ast, statement, &name_text, &mut walk.steps) {
                    let state = get_module_instance_state_cached(
                        ast,
                        statement,
                        statements_ancestors,
                        walk,
                    );
                    if found == ModuleInstanceState::UNKNOWN || state > found {
                        found = state;
                    }
                    if found == ModuleInstanceState::INSTANTIATED {
                        return found;
                    }
                    if statement.kind(ast) == SyntaxKind::ImportEqualsDeclaration {
                        // Treat re-exports of import aliases as instantiated since they're ambiguous. This is consistent
                        // with `export import x = mod.x` being treated as instantiated:
                        //   import x = mod.x;
                        //   export { x };
                        found = ModuleInstanceState::INSTANTIATED;
                    }
                }
            }
            if found != ModuleInstanceState::UNKNOWN {
                return found;
            }
        }
        let (next_ancestors, next_p) = walk.pop_ancestor(ast, ancestors, p);
        walk.steps = walk.steps.saturating_add(1);
        ancestors = next_ancestors;
        p = next_p;
    }
    // Couldn't locate, assume could refer to a value
    ModuleInstanceState::INSTANTIATED
}

// Go: ast/utilities.go:2572 IsInstantiatedModule
pub fn is_instantiated_module(ast: &Ast, node: Node, preserve_const_enums: bool) -> bool {
    let module_state = get_module_instance_state(ast, node);
    module_state == ModuleInstanceState::INSTANTIATED
        || (preserve_const_enums && module_state == ModuleInstanceState::CONST_ENUM_ONLY)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod module_instance_state_tests {
    use super::*;
    use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
    use crate::frontend::tspath::Path;

    /// The state of namespace `O` in `body`, which goes in
    /// `declare const y: number; declare namespace O { ... }`.
    fn state_of_o(ast: &Ast, body: &str) -> ModuleInstanceState {
        let text =
            format!("export {{}};\ndeclare const y: number;\ndeclare namespace O {{\n{body}\n}}\n");
        let options = SourceFileParseOptions {
            file_name: "/index.ts".to_string(),
            path: Path("/index.ts".to_string()),
            ..Default::default()
        };
        let file = parse_source_file(ast, &options, FileText::new(text), ScriptKind::TS).root;
        let o = file
            .statements(ast)
            .to_vec()
            .into_iter()
            .find(|s| s.kind(ast) == SyntaxKind::ModuleDeclaration);
        get_module_instance_state(ast, o.unwrap())
    }

    // The counted walk counts the nodes it visits and the statements and
    // declarations its alias searches read, and stops past its step cap: each
    // of 100 specifiers here searches a statement of 1,000 declarations.
    // A push onto a full ancestor stack copies it, which the counted walk
    // counts: 2,047 nested namespaces put each child's push on a full stack of
    // 4,095 entries (a Go capacity), so 1,000 children cost far more steps than
    // at 2,046, where no push grows.
    #[test]
    fn the_counted_walk_counts_its_stack_copies() {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(|| {
                let steps = |depth: usize| {
                    let ast = &Ast::for_tests();
                    let text = format!(
                        "{}{}{}",
                        "namespace a {".repeat(depth),
                        "export{}\n".repeat(1_000),
                        "}".repeat(depth)
                    );
                    let options = SourceFileParseOptions {
                        file_name: "/index.ts".to_string(),
                        path: Path("/index.ts".to_string()),
                        ..Default::default()
                    };
                    let file =
                        parse_source_file(ast, &options, FileText::new(text), ScriptKind::TS).root;
                    let mut steps = 0;
                    let _ = get_module_instance_state_counted(
                        ast,
                        file.statements(ast).get(0),
                        &mut steps,
                        usize::MAX,
                    );
                    steps
                };
                let (no_growth, growth) = (steps(2_046), steps(2_047));
                assert!(growth > no_growth * 10, "{growth} / {no_growth}");
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn the_counted_walk_stops_past_its_cap() {
        let ast = &Ast::for_tests();
        let text = format!(
            "namespace N {{\nexport {{ {} }};\ntype T = 1;\nvar {};\n}}\n",
            (0..100)
                .map(|i| format!("T as X{i}"))
                .collect::<Vec<_>>()
                .join(", "),
            (0..1_000)
                .map(|i| format!("a{i}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let options = SourceFileParseOptions {
            file_name: "/index.ts".to_string(),
            path: Path("/index.ts".to_string()),
            ..Default::default()
        };
        let file = parse_source_file(ast, &options, FileText::new(text), ScriptKind::TS).root;
        let n = file.statements(ast).get(0);
        let mut steps = 0;
        let state = get_module_instance_state_counted(ast, n, &mut steps, usize::MAX);
        assert_eq!(state, ModuleInstanceState::INSTANTIATED);
        assert!(steps > 100 * 1_000, "{steps}");
        let mut capped = 0;
        let state = get_module_instance_state_counted(ast, n, &mut capped, 5_000);
        assert_eq!(state, ModuleInstanceState::INSTANTIATED);
        // At most the rest of one specifier's search past the cap (here one
        // block's statements and declarations): the walk stops at the next
        // node it visits.
        assert!(capped <= 5_000 + 1_003, "{capped}");
    }

    /// Go's `ancestors` slices share backing arrays, so the walk for one
    /// export specifier can write over stack entries that a later walk
    /// reads. Each case gives the state of the Go oracle at the pin
    /// (NonInstantiated: TS2708 at `let v = O;`), not the state of the real
    /// scope, which is the other one in the first three cases
    /// (ancshare1 go-note, cases s1 to s4 and ladder m1).
    #[test]
    fn state_reads_shared_ancestor_arrays_like_go() {
        let ast = &Ast::for_tests();
        let non = ModuleInstanceState::NON_INSTANTIATED;
        let inst = ModuleInstanceState::INSTANTIATED;
        let cases = [
            // T's chain writes over I and its block, so `y` finds `interface y`.
            (
                "s1",
                "namespace I { export { T, y }; } namespace T { interface y {} }",
                non,
            ),
            // T's block goes where P's block was, so `y` skips `interface y` in P.
            (
                "s2",
                "namespace P { interface y {} namespace I { export { T, y }; } } namespace T { }",
                inst,
            ),
            // Two export lists of one block share its array.
            (
                "s3",
                "namespace P { namespace I { export { T }; export { y }; } } namespace T { interface y {} }",
                non,
            ),
            // The array is full, so the second export list copies it first.
            (
                "s4",
                "namespace I { export { T }; export { y }; } namespace T { interface y {} }",
                inst,
            ),
            // Two merged declarations of N: the walk of the first writes over the block of the second.
            (
                "merged",
                "namespace A { namespace B { export { N }; } namespace N { export { Z }; } \
                 namespace N { export { y }; } } namespace Z { interface y {} }",
                non,
            ),
            // The inner walk for Z writes in the cap-8 array while T's chain fits in it, not after.
            (
                "m1-k1",
                "namespace I1 { export { T, y }; } namespace T { namespace D1 { export { Z }; } } \
                 namespace Z { interface y {} }",
                non,
            ),
            (
                "m1-k2",
                "namespace I1 { export { T, y }; } \
                 namespace T { namespace D1 { namespace D2 { export { Z }; } } } \
                 namespace Z { interface y {} }",
                inst,
            ),
        ];
        for (name, body, want) in cases {
            assert_eq!(state_of_o(ast, body), want, "{name}");
        }
    }
}
