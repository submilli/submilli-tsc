//! `as const` contexts: whether a node is in one, which arguments allow it, and
//! const type variables with their memo.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:13866 isConstContext
    // PERF: deferbody1. Go reads `node.Kind`, `node.Parent` and
    // `parent.Kind` as fields, more than once across the tests and helpers.
    // Here each read was a block lookup, so the node's view, its kind, its
    // parent and the parent's kind are read once and passed on. The tests
    // and their order are Go's.
    pub fn is_const_context(&mut self, node: Node) -> bool {
        // SUBMILLI INTERVENTION (O-130): the step is charged within a
        // charged loop analysis (`charge_context_step`, row
        // `loop-incomplete-narrowing`): the walk up to a const context asks
        // again at each parent; Go: checker/checker.go:isConstContext
        self.charge_context_step();
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return false;
        }
        let view = NodeRef::new(self.ast, node);
        let parent = view.parent(self.ast);
        let parent_kind = parent.kind(self.ast);
        // Go `ast.IsConstAssertion(parent)`.
        if matches!(
            parent_kind,
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        ) && is_const_type_reference(self.ast, parent.type_(self.ast))
        {
            return true;
        }
        let kind = view.kind(self.ast);
        // Go `c.isInlineImportAttributes(node)`; its first two tests are here,
        // on the kinds read above, so most nodes make no call.
        if kind == SyntaxKind::ObjectLiteralExpression
            && parent_kind == SyntaxKind::PropertyAssignment
            && is_inline_import_attributes(self.ast, node, parent.node())
        {
            return true;
        }
        if self.is_valid_const_assertion_argument_of(node, kind) {
            let contextual_type = self.get_contextual_type(node, ContextFlags::NONE);
            if self.is_const_type_variable(contextual_type, 0) {
                return true;
            }
        }
        let parent = parent.node();
        match parent_kind {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::SpreadElement => self.is_const_context(parent),
            SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::TemplateSpan => self.is_const_context(parent.parent(self.ast)),
            _ => false,
        }
    }

    // Go: checker/checker.go:13891 isValidConstAssertionArgument
    pub fn is_valid_const_assertion_argument(&mut self, node: Node) -> bool {
        self.is_valid_const_assertion_argument_of(node, node.kind(self.ast))
    }

    /// `is_valid_const_assertion_argument` of `node`, whose kind `kind` the
    /// caller has read already (`is_const_context`).
    #[inline]
    fn is_valid_const_assertion_argument_of(&mut self, node: Node, kind: SyntaxKind) -> bool {
        match kind {
            SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::TemplateExpression => true,
            SyntaxKind::ParenthesizedExpression => {
                self.is_valid_const_assertion_argument(node.expression(self.ast))
            }
            SyntaxKind::PrefixUnaryExpression => {
                let op = node.operator(self.ast);
                let arg = node.operand(self.ast);
                op == SyntaxKind::MinusToken
                    && (arg.kind(self.ast) == SyntaxKind::NumericLiteral
                        || arg.kind(self.ast) == SyntaxKind::BigIntLiteral)
                    || op == SyntaxKind::PlusToken
                        && arg.kind(self.ast) == SyntaxKind::NumericLiteral
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let expr = skip_parentheses(self.ast, node.expression(self.ast));
                let mut symbol = SymbolId::NIL;
                if is_entity_name_expression(self.ast, expr) {
                    symbol = self.resolve_entity_name(
                        expr,
                        SymbolFlags::VALUE,
                        true, /*ignoreErrors*/
                        false,
                        Node::NIL,
                    );
                }
                symbol.is_some() && self.sym(symbol).flags.intersects(SymbolFlags::ENUM)
            }
            _ => false,
        }
    }

    // Go: checker/checker.go:13913 isConstTypeVariable
    // PERF (constvar1, not in Go): the answer of a union, intersection or
    // conditional type is kept in `const_type_variable_memo` (see there).
    pub fn is_const_type_variable(&mut self, t: TypeId, depth: i32) -> bool {
        if depth >= 5 || t.is_nil() {
            return false;
        }
        if !self
            .ty(t)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION | TypeFlags::CONDITIONAL)
        {
            return self.is_const_type_variable_walk(t, depth);
        }
        let key = ConstTypeVariableMemo::key(t, depth);
        if let Some(answer) = self.const_type_variable_memo.get(key) {
            return answer;
        }
        let mark = self.const_type_variable_memo.mark;
        let answer = self.is_const_type_variable_walk(t, depth);
        if self.const_type_variable_memo.mark == mark {
            self.const_type_variable_memo.put(key, answer);
        }
        answer
    }

    /// The body of Go `isConstTypeVariable` after its first test: `t` is not
    /// nil and `depth` is less than 5.
    fn is_const_type_variable_walk(&mut self, t: TypeId, depth: i32) -> bool {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::TYPE_PARAMETER) {
            let symbol = self.ty(t).symbol;
            return symbol.is_some()
                && self
                    .sym(symbol)
                    .declarations
                    .iter()
                    .any(|&d| has_syntactic_modifier(self.ast, d, ModifierFlags::CONST));
        } else if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            let types = self.ty(t).types_list();
            for s in types {
                if self.is_const_type_variable(s, depth) {
                    return true;
                }
            }
            return false;
        } else if flags.intersects(TypeFlags::INDEXED_ACCESS) {
            let object_type = self.ty(t).as_indexed_access_type().object_type;
            return self.is_const_type_variable(object_type, depth + 1);
        } else if flags.intersects(TypeFlags::CONDITIONAL) {
            let constraint = self.get_constraint_of_conditional_type(t);
            return self.is_const_type_variable(constraint, depth + 1);
        } else if flags.intersects(TypeFlags::SUBSTITUTION) {
            let base_type = self.ty(t).as_substitution_type().base_type;
            return self.is_const_type_variable(base_type, depth);
        } else if self.ty(t).object_flags.intersects(ObjectFlags::MAPPED) {
            let type_variable = self.get_homomorphic_type_variable(t);
            return type_variable.is_some() && self.is_const_type_variable(type_variable, depth);
        } else if self.is_generic_tuple_type(t) {
            let element_types = self.get_element_types(t);
            for (i, s) in element_types.into_iter().enumerate() {
                if self.target_tuple_type(t).element_infos[i]
                    .flags
                    .intersects(ElementFlags::VARIADIC)
                    && self.is_const_type_variable(s, depth)
                {
                    return true;
                }
            }
        }
        false
    }
}

/// PERF (constvar1, not in Go): `Checker::const_type_variable_memo`, the
/// answers of `is_const_type_variable` for union, intersection and
/// conditional types, keyed by (type, depth). Go walks again on every call.
///
/// A stored answer equals a fresh Go walk (`isConstTypeVariable`,
/// checker.go:13913), and that walk has no side effects, because a repeat
/// walk reads only immutable type data and lazy fields that the first walk
/// filled. Of those fields, the base constraint of a conditional type keeps
/// its first value; the conditions below keep the others:
/// - `mark` did not move during the first walk. It moves when
///   `push_type_resolution` fails (a field read gave a value that is not
///   cached), when `get_actual_type_variable` makes an indexed access again
///   (that call can read lazy state that has no guard), and at the
///   instantiation limits. An answer is stored only when `mark` did not move.
/// - No later write replaced a non-nil value of a field that a walk reads:
///   `resolved_default_constraint` and `resolved_constraint_of_distributive`
///   of a conditional type, `constraint_type` of a mapped type and
///   `resolved_type_arguments` of a type reference. These are last writer
///   wins in Go. `overwrite` clears the memo when a write changes one.
///
/// A direct-mapped table: a slot holds `(key << 1) | answer`, and 0 is empty.
pub(crate) struct ConstTypeVariableMemo {
    /// A power of two of slots.
    slots: Box<[u64]>,
    /// A hash shifted right by this amount is a slot index.
    shift: u32,
    /// Puts since the table last grew or was cleared (a put that evicts an
    /// entry counts too), plus the entries that the growth copied in. The
    /// table grows when this reaches its length.
    added: usize,
    /// Moves at each event that makes a walk in progress unsafe to store.
    pub(crate) mark: u64,
}

impl Default for ConstTypeVariableMemo {
    fn default() -> Self {
        Self::with_slots(64)
    }
}

impl ConstTypeVariableMemo {
    /// The table grows (4 times the slots) only while it has fewer slots
    /// than this: from 64 slots it reaches 2^16 slots (512 KiB per checker)
    /// at most, and then only evicts.
    const MOST_SLOTS: usize = 1 << 15;

    fn with_slots(len: usize) -> Self {
        Self {
            slots: vec![0; len].into_boxed_slice(),
            shift: 64 - len.trailing_zeros(),
            added: 0,
            mark: 0,
        }
    }

    /// The key of (`t`, `depth`): never 0, because `depth` is 0 to 4.
    #[inline]
    fn key(t: TypeId, depth: i32) -> u64 {
        (u64::from(t.0) << 3) | (depth as u64 + 1)
    }

    #[inline]
    fn slot(&self, key: u64) -> usize {
        (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> self.shift) as usize
    }

    #[inline]
    fn get(&self, key: u64) -> Option<bool> {
        let entry = self.slots[self.slot(key)];
        (entry >> 1 == key).then_some(entry & 1 != 0)
    }

    #[inline]
    fn put(&mut self, key: u64, answer: bool) {
        if self.added == self.slots.len() && self.slots.len() < Self::MOST_SLOTS {
            self.grow();
        }
        self.added += 1;
        let slot = self.slot(key);
        self.slots[slot] = (key << 1) | u64::from(answer);
    }

    #[cold]
    fn grow(&mut self) {
        let old = std::mem::replace(self, Self::with_slots(self.slots.len() * 4));
        self.mark = old.mark;
        for &entry in old.slots.iter().filter(|&&entry| entry != 0) {
            let slot = self.slot(entry >> 1);
            self.slots[slot] = entry;
            self.added += 1;
        }
    }

    /// Call before a last-writer-wins write of a field that the walk reads,
    /// with `changed`: the field holds a non-nil value that is not the new
    /// one. A re-entrant computation wrote it, and stored answers can come
    /// from it. The walks in progress do not store either.
    #[inline]
    pub(crate) fn overwrite(&mut self, changed: bool) {
        if changed {
            self.clear();
        }
    }

    #[cold]
    fn clear(&mut self) {
        self.slots.fill(0);
        self.added = 0;
        self.mark += 1;
    }
}
