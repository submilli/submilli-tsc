//! Row `case-test-assignment` (the operator's O-187, D-920): a variable a
//! `case`'s test assigns, or a property path (I-906), has its declared type
//! past the test's writes (PRF-026, D-971; PRF-035, D-1118).
//!
//! The binder binds a `case`'s test off the flow, from the switch's start,
//! and takes the flow back after it (`bindCaseOrDefaultClause`), so the
//! test's assignments narrow nothing anywhere: past the `switch`, in its
//! clauses and in its later tests a read keeps the narrowing of before
//! the `switch`, though a test that ran assigned the variable another
//! value. In `submilli` mode the binder keeps, by `switch`, a holder of
//! the writes its tests make (`SUBMILLI_CASE_WRITES`,
//! `Binder::note_case_test_write`; in a test's own functions too, and the
//! holders of the `switch`es in its tests), and makes a reset node of it
//! where the tests may have run, covering the writes of those that may
//! have: at the start of each clause's statements (the tests up to its
//! own; every test for a `default` before a `case`), of the tests after
//! one that wrote (the tests before them), and past the `switch` (every
//! test). The walk of a reference that such a covered write matches (the pin's
//! `isMatchingReference`, or `containsMatchingReference` for a property of
//! it) has the declared type there, as the pin's walk has at the
//! assignment of a prefix; any other passes it.
//!
//! The holders of one tree (a `switch` and those in its tests) are indexed
//! once, by the tree's root: each holder's writes and those of the holders
//! under it are one span of the tree's order, as are its first entries,
//! and by path the positions of its writes, sorted, so a reset node asks a
//! binary search for each prefix of a reference. A path (`PathId`) is a
//! variable or `this` and its accesses, each told by the name it reads or by
//! the unchanging variable that is its key, as `isMatchingReference` compares
//! two references: writes and references of one path match. The name that a
//! key which is no literal gives (`o[key]`) is asked of the checker, as the
//! pin asks it at an assignment, only for a reference of the same variable;
//! while a type is being inferred, which the key's own may ask for, only
//! where its declaration tells it (`key_is_told`), and again later if not.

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

/// A variable, or `this`, and its accesses (`o.a.s`), by its place in the
/// order the checker met them in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PathId(usize);

/// What a path goes on from a prefix of it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Access {
    /// The property of this name.
    Named(Name),
    /// The property whose key is this variable, which nothing assigns.
    KeyedBy(SymbolId),
}

/// What the checker says of an access.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    Access(Access),
    /// Its key names no property and is no unchanging variable: it matches
    /// no other.
    Never,
    /// To ask for its key's name here may make a cycle TypeScript has not.
    NotYet,
}

/// The writes of a tree through one variable.
#[derive(Debug, Default)]
struct Writes {
    /// By path, the positions of the writes of it, in order, each with its
    /// target.
    told: FxHashMap<PathId, Vec<(usize, Node)>>,
    /// Those with a key whose name is not asked yet, or not told.
    untold: Vec<(usize, Node)>,
}

/// SUBMILLI INTERVENTION (O-187): a holder's place in its tree: the
/// tree's root holder and the span of positions of its writes and of
/// those of the holders under it; Go: checker/checker.go:Checker
#[derive(Clone, Copy, Debug)]
struct Place {
    root: FlowNodeId,
    start: usize,
    end: usize,
}

/// SUBMILLI INTERVENTION (O-187): the holders of the writes of `case`
/// tests whose trees the checker indexed: by holder, its place and the
/// position past each of its entries (a write, or a holder with those
/// under it); by root and variable (none for `this`), the tree's writes
/// through it; the paths met, by variable and by prefix and access; empty in
/// `pin` mode; Go: checker/checker.go:Checker
#[derive(Debug, Default)]
pub(crate) struct CaseWrites {
    places: FxHashMap<FlowNodeId, Place>,
    entry_ends: FxHashMap<FlowNodeId, Vec<usize>>,
    writes: FxHashMap<(FlowNodeId, SymbolId), Writes>,
    variables: FxHashMap<SymbolId, PathId>,
    paths: FxHashMap<(PathId, Access), PathId>,
}

impl CaseWrites {
    /// The path of the variable `symbol` itself.
    fn path_of_variable(&mut self, symbol: SymbolId) -> PathId {
        let next = self.next_path();
        *self.variables.entry(symbol).or_insert(next)
    }

    /// The path that goes on from `prefix` by `access`.
    fn path_past(&mut self, prefix: PathId, access: Access) -> PathId {
        let next = self.next_path();
        *self.paths.entry((prefix, access)).or_insert(next)
    }

    fn next_path(&self) -> PathId {
        PathId(self.variables.len().saturating_add(self.paths.len()))
    }
}

impl Checker<'_> {
    /// SUBMILLI INTERVENTION (O-187): the write for which the reset node
    /// `data` of the binder (`SUBMILLI_CASE_WRITES` with `ASSIGNMENT`)
    /// gives `reference` its declared type: one of the tests it covers (the
    /// first entries of the `switch`'s holder, with the `switch`es in those
    /// tests) that matches it, or a prefix of it, as the pin matches an
    /// assignment (row `case-test-assignment`); `None` where there is
    /// none, and in `pin` mode, whose binder makes no such node; Go:
    /// checker/flow.go:getTypeAtFlowNode
    pub(crate) fn case_test_writes(&mut self, reference: Node, data: &FlowNode) -> Option<Node> {
        if self.compiler_options.submilli_scope().is_none() || is_synthetic_node(reference) {
            return None;
        }
        let (holder, covered) = CaseWritesCovered::of_reset(data)?;
        let (variable, accesses) = self.path_from(reference)?;
        let place = self.case_writes_place(holder);
        // (The span of the entries it covers.)
        let end = match covered {
            CaseWritesCovered::All => place.end,
            CaseWritesCovered::First(count) => match count.checked_sub(1) {
                None => place.start,
                Some(last) => usize::try_from(last)
                    .ok()
                    .and_then(|last| self.case_writes.entry_ends.get(&holder)?.get(last))
                    .copied()
                    .unwrap_or(place.end),
            },
        };
        let key = (place.root, variable);
        self.tell_writes(key);
        let first_of = |writes: &[(usize, Node)]| {
            let first = writes.partition_point(|&(position, _)| position < place.start);
            writes
                .get(first)
                .filter(|&&(position, _)| position < end)
                .map(|&(_, target)| target)
        };
        // (Each prefix of the reference, from the variable.)
        let mut path = self.case_writes.variables.get(&variable).copied();
        let mut accesses = accesses.into_iter().rev();
        while let Some(prefix) = path {
            let writes = self.case_writes.writes.get(&key)?;
            if let Some(target) = writes.told.get(&prefix).and_then(|of| first_of(of)) {
                return Some(target);
            }
            let Some(access) = accesses.next() else {
                break;
            };
            path = match self.access_of(access) {
                Told::Access(access) => self.case_writes.paths.get(&(prefix, access)).copied(),
                Told::Never | Told::NotYet => None,
            };
        }
        None
    }

    /// Finds the paths of the writes of `key` that are not told yet, and
    /// leaves out those that match no reference.
    fn tell_writes(&mut self, key: (FlowNodeId, SymbolId)) {
        let Some(writes) = self.case_writes.writes.get_mut(&key) else {
            return;
        };
        if writes.untold.is_empty() {
            return;
        }
        let mut untold = Vec::new();
        let mut told: Vec<(PathId, (usize, Node))> = Vec::new();
        for write in std::mem::take(&mut writes.untold) {
            match self.path_of(write.1) {
                Ok(path) => told.push((path, write)),
                Err(Told::NotYet) => untold.push(write),
                Err(_) => {}
            }
        }
        let Some(writes) = self.case_writes.writes.get_mut(&key) else {
            return;
        };
        let mut touched = FxHashSet::default();
        for (path, write) in told {
            writes.told.entry(path).or_default().push(write);
            touched.insert(path);
        }
        for path in touched {
            if let Some(of) = writes.told.get_mut(&path) {
                of.sort_unstable_by_key(|&(position, _)| position);
            }
        }
        writes.untold = untold;
    }

    /// The path of `target`, or what an access of it that has none is told.
    fn path_of(&mut self, target: Node) -> Result<PathId, Told> {
        let (variable, accesses) = self.path_from(target).ok_or(Told::Never)?;
        let mut path = self.case_writes.path_of_variable(variable);
        for access in accesses.into_iter().rev() {
            match self.access_of(access) {
                Told::Access(access) => path = self.case_writes.path_past(path, access),
                told => return Err(told),
            }
        }
        Ok(path)
    }

    /// The variable that `node` reads through, none for `this`, and its
    /// accesses, from the last, past parentheses and `!`; `None` of a call or
    /// another expression, and of a name of no variable.
    fn path_from(&mut self, node: Node) -> Option<(SymbolId, Vec<Node>)> {
        let ast = self.ast;
        let mut accesses = Vec::new();
        let mut at = node;
        loop {
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression => {}
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    accesses.push(at);
                }
                _ => break,
            }
            at = at.expression(ast);
        }
        match at.kind(ast) {
            SyntaxKind::Identifier => {
                let variable = self.get_resolved_symbol(at);
                (variable.is_some() && variable != self.unknown_symbol)
                    .then_some((variable, accesses))
            }
            SyntaxKind::ThisKeyword => Some((SymbolId::NIL, accesses)),
            _ => None,
        }
    }

    /// What `access`, a property or an element access, reads, as
    /// `isMatchingReference` compares it.
    fn access_of(&mut self, access: Node) -> Told {
        let ast = self.ast;
        if access.kind(ast) == SyntaxKind::ElementAccessExpression
            && !self.key_is_told(access.argument_expression(ast))
        {
            return Told::NotYet;
        }
        let (name, is_told) = self.get_accessed_property_name(access);
        if is_told {
            return Told::Access(Access::Named(name));
        }
        let key = access.argument_expression(ast);
        if key.kind(ast) != SyntaxKind::Identifier {
            return Told::Never;
        }
        let symbol = self.get_resolved_symbol(key);
        if self.is_constant_variable(symbol)
            || self.is_parameter_or_mutable_local_variable(symbol)
                && !self.is_symbol_assigned(symbol)
        {
            Told::Access(Access::KeyedBy(symbol))
        } else {
            Told::Never
        }
    }

    /// Whether the name that `key` gives may be asked for here: the pin asks
    /// a constant's for its written type and that of its first value
    /// (`tryGetNameFromEntityNameExpression`), but not at a `case`'s test, so
    /// while a type is being resolved only a literal's is asked, where no
    /// type written with it asks for an expression's, and one known already.
    fn key_is_told(&mut self, key: Node) -> bool {
        let ast = self.ast;
        if self.type_resolutions.is_empty() || !is_entity_name_expression(ast, key) {
            return true;
        }
        let symbol = self.resolve_entity_name(key, SymbolFlags::VALUE, true, false, Node::NIL);
        if symbol.is_nil()
            || !(self.is_constant_variable(symbol)
                || self.sym(symbol).flags.intersects(SymbolFlags::ENUM_MEMBER))
        {
            return true;
        }
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() || !has_only_expression_initializer(ast, declaration) {
            return true;
        }
        if declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && !self.written_is_told(declaration.type_(ast))
        {
            return false;
        }
        let mut value = declaration.initializer(ast);
        while value.is_some() {
            if value.kind(ast) == SyntaxKind::SatisfiesExpression {
                if !self.written_is_told(value.type_(ast)) {
                    return false;
                }
            } else if value.kind(ast) != SyntaxKind::ParenthesizedExpression
                && !is_const_assertion(ast, value)
            {
                break;
            }
            value = value.expression(ast);
        }
        value.is_nil()
            || is_string_or_numeric_literal_like(ast, value)
            || declaration.kind(ast) == SyntaxKind::VariableDeclaration
                && declaration.type_(ast).is_nil()
                && self
                    .value_symbol_links
                    .try_get_without_id(symbol)
                    .is_some_and(|links| links.resolved_type.is_some())
    }

    /// Whether the type node `written`, if any, asks for no expression's
    /// type.
    fn written_is_told(&mut self, written: Node) -> bool {
        written.is_nil()
            || self.ask_written(|checker, names| checker.asks_no_expression(written, names))
    }

    /// SUBMILLI INTERVENTION (O-187): the place of `holder` in its tree,
    /// whose root's tree is indexed the first time one of its holders is
    /// asked (a holder that holds no write is in no tree: its span is
    /// empty); Go: checker/flow.go:getTypeAtFlowNode
    fn case_writes_place(&mut self, holder: FlowNodeId) -> Place {
        if let Some(&place) = self.case_writes.places.get(&holder) {
            return place;
        }
        let ast = self.ast;
        // (The root: a holder's antecedent is the holder of the `switch`
        // whose test holds it, made before it; a holder of an indexed tree
        // gives its root.)
        let mut at = holder;
        let root = loop {
            if let Some(place) = self.case_writes.places.get(&at) {
                break place.root;
            }
            let parent = at.get_flow(ast).antecedent;
            if parent.is_nil() {
                self.index_case_writes(at);
                break at;
            }
            at = parent;
        };
        *self.case_writes.places.entry(holder).or_insert(Place {
            root,
            start: 0,
            end: 0,
        })
    }

    /// SUBMILLI INTERVENTION (O-187): indexes the tree of holders under
    /// `root` (an explicit stack: a source nests as deep as the parser
    /// allows), each write once; Go: checker/flow.go:getTypeAtFlowNode
    fn index_case_writes(&mut self, root: FlowNodeId) {
        let ast = self.ast;
        let mut position = 0usize;
        // (Each holder, the next of its entries, its span's start and the
        // ends of its entries so far.)
        let mut stack: Vec<(FlowNodeId, usize, usize, Vec<usize>)> = vec![(root, 0, 0, Vec::new())];
        while let Some(top) = stack.last_mut() {
            let (holder, next, start) = (top.0, top.1, top.2);
            let entry = holder.get_flow(ast).antecedents.get(next).copied();
            top.1 = next.saturating_add(1);
            let Some(entry) = entry else {
                let Some((_, _, _, ends)) = stack.pop() else {
                    break;
                };
                self.case_writes.places.insert(
                    holder,
                    Place {
                        root,
                        start,
                        end: position,
                    },
                );
                self.case_writes.entry_ends.insert(holder, ends);
                // (The entry of its own holder ends with it.)
                if let Some(parent) = stack.last_mut() {
                    parent.3.push(position);
                }
                continue;
            };
            let data = entry.get_flow(ast);
            if !data.flags.intersects(FlowFlags::ASSIGNMENT) {
                stack.push((entry, 0, position, Vec::new()));
                continue;
            }
            let target = data.node;
            if let Some((variable, _)) = self.path_from(target) {
                self.case_writes
                    .writes
                    .entry((root, variable))
                    .or_default()
                    .untold
                    .push((position, target));
            }
            position = position.saturating_add(1);
            if let Some(top) = stack.last_mut() {
                top.3.push(position);
            }
        }
    }
}
