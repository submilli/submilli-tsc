//! Row `stable-predicate-reference` (O-37) of a property path: a call of a
//! user's predicate (`isNum(o.v)`) or assertion (`assert(o.v !== null)`)
//! narrows the path by what it saw of it, and runs code of the program,
//! which may write the property through any alias before it returns. The
//! flow walk ends a path's narrowing at a call (row
//! `path-narrowing-across-calls`, O-136), and then applies the call's own
//! predicate, as TypeScript does. Here: whether such a call, or an aliased
//! condition with a call or a write after it (`const ok = typeof o.v ===
//! "number"; run(); if (ok) o.v`) or discriminant (`const kind = o.s.kind;
//! run(); if (kind === "a") o.s`), narrows a read, and the type the read has
//! without it.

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::Ast;
use crate::flow_walks::{At, FlowWalks, Visit, is_join};
use crate::prelude::{
    Checker, FlowFlags, FlowNode, FlowNodeId, FlowState, KeyBuilder, Node, PathReads, SignatureId,
    SignatureKind, SymbolId, SyntaxKind, TypeId, TypePredicateKind, call_node_antecedent,
    get_candidate_variable_declaration_initializer, skip_parentheses,
};
use crate::sources::Files;

/// The checker's flow queries the walks ask per program at most, each a
/// flow walk of its own, and only for a path whose way back meets a call of
/// a predicate that names it: past it such a call is taken as one that
/// narrows it, and a join as one that keeps a narrowing, the fail-safe
/// (`class_rules`' `FLOW_QUERY_BUDGET`; I-858).
const QUERIES: usize = 16_384;

/// The steps of a path whose walks share their answers, at most (the
/// checker's `PATH_STEPS`): a longer one's share none.
const KEY_STEPS: usize = 32;

/// The aliased conditions TypeScript inlines one in another, at most
/// (`inlineLevel`).
const ALIASES: usize = 5;

/// The flow nodes [`Predicates::without`] goes back over at most: past
/// them the read has its declared type.
const TESTS: usize = 1024;

/// A path that reads share walks by: the checker's flow key of the
/// reference (its root's symbol, its steps, its declared type).
pub(super) type PathKey = (u64, u64);

/// What a walk looks for: of a path, a node whose test names it in a
/// predicate's call, an aliased condition or a kept discriminant; one that
/// narrows it so; of a path and an alias's declaration, a call or a write
/// between the two.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Sought {
    Named(PathKey),
    Predicate(PathKey),
    EndAfter(PathKey, Node),
}

/// A name in a source of a `const` that holds a member of an object read
/// through a path, by which TypeScript narrows that path as by the member
/// itself (`getCandidateDiscriminantPropertyAccess`): `const kind =
/// o.s.kind`, `const { kind } = o.s`.
#[derive(Clone, Copy)]
struct Kept {
    name: Node,
    /// The variable's declaration, or the pattern's element.
    declaration: Node,
    /// The object, `o.s`.
    object: Node,
}

/// What of a source narrows a path by what it was before code ran.
#[derive(Default)]
struct Marks {
    /// Its calls of a signature with a type predicate that may run code of
    /// the program, by position.
    calls: Vec<Node>,
    /// Its names of kept discriminants, by position.
    kept: Vec<Kept>,
}

/// The marks of the caller's sources, and the walks from the reads to them.
pub(super) struct Predicates {
    marks: FxHashMap<Node, Marks>,
    walks: FlowWalks<Sought>,
}

/// A read of a path, as the walks see it.
struct Path {
    read: Node,
    declared: TypeId,
    reads: Rc<PathReads>,
    key: Option<PathKey>,
    /// Whether TypeScript inlines an aliased condition of the path
    /// (`isConstantReference`).
    constant: bool,
}

impl Predicates {
    pub(super) fn new() -> Self {
        Predicates {
            marks: FxHashMap::default(),
            walks: FlowWalks::new(QUERIES),
        }
    }

    /// Notes the call `call` of the source `root` where its signature has a
    /// type predicate and it may run code of the program: any but one of a
    /// function of the global scope that takes no function to call
    /// (`Array.isArray`).
    pub(super) fn note(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        files: &Files<'_>,
        root: Node,
        call: Node,
    ) {
        let Some(signature) = checker
            .typed_facts()
            .expression(call)
            .and_then(|facts| facts.signature)
        else {
            return;
        };
        if checker
            .get_type_predicate_of_signature_exported(signature)
            .is_nil()
        {
            return;
        }
        let declaration = checker.sig(signature).declaration;
        if declaration.is_some()
            && crate::getter_reads::is_of_global_scope(ast, files, declaration)
            && !takes_function(checker, signature)
        {
            return;
        }
        self.marks.entry(root).or_default().calls.push(call);
    }

    /// Notes the identifier `name` of the source `root` where it names a
    /// kept discriminant ([`Kept`]).
    pub(super) fn note_name(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        root: Node,
        name: Node,
    ) {
        let Some(symbol) = variable(checker, name) else {
            return;
        };
        let declaration = checker.sym(symbol).value_declaration;
        if let Some(object) = kept_object(ast, declaration)
            && checker.is_constant_variable(symbol)
        {
            self.marks.entry(root).or_default().kept.push(Kept {
                name,
                declaration,
                object,
            });
        }
    }

    /// Sorts what was noted, before the first read is asked about.
    pub(super) fn sort(&mut self, ast: &Ast) {
        for marks in self.marks.values_mut() {
            marks.calls.sort_unstable_by_key(|call| call.pos(ast));
            marks.kept.sort_unstable_by_key(|kept| kept.name.pos(ast));
        }
    }

    /// The type that the read `read` of the source `root`, of the type
    /// `declared` before its narrowing, has without the narrowing of a
    /// predicate's call, where one narrows it; `None` where none does, or
    /// `read` is no property path.
    pub(super) fn without(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        root: Node,
        read: Node,
        declared: TypeId,
    ) -> Option<TypeId> {
        let reads = checker.hook_path_reads(read, declared)?;
        let constant = checker.is_constant_reference(read);
        if !constant && !self.marks.contains_key(&root) {
            return None;
        }
        let path = Path {
            read,
            declared,
            reads,
            key: path_key(checker, ast, read, declared),
            constant,
        };
        // (Out of the map while the walks borrow it: a copy for each read
        // would cost the source's marks times its reads.)
        let marks = self.marks.remove(&root);
        let none = Marks::default();
        let without = self.without_marks(checker, ast, marks.as_ref().unwrap_or(&none), &path);
        if let Some(marks) = marks {
            self.marks.insert(root, marks);
        }
        without
    }

    /// [`Self::without`] of the path `path`, by the source's marks `marks`.
    fn without_marks(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        marks: &Marks,
        path: &Path,
    ) -> Option<TypeId> {
        let start = path.read.flow_node(ast);
        // First by the syntax alone: most paths meet no such call, and ask
        // the checker nothing.
        let named =
            self.walks
                .reaches(ast, start, path.key.map(Sought::Named), &mut |walks, at| {
                    if ends_before(checker, path, at.data) {
                        Visit::Stop
                    } else if names_unstably(walks, checker, ast, marks, path, at.data) {
                        Visit::Found
                    } else {
                        Visit::Past
                    }
                });
        if !named {
            return None;
        }
        let key = path.key.map(Sought::Predicate);
        let found = self.walks.reaches(ast, start, key, &mut |walks, at| {
            visit(walks, checker, ast, marks, path, at)
        });
        found.then(|| self.tested_after(checker, ast, marks, path, start))
    }

    /// The type the tests of the path `path` between a predicate's call and
    /// the read give its declared type, where they are in one run of the
    /// flow (`assert(o.v); if (typeof o.v === "string")`); else the
    /// declared type.
    fn tested_after(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        marks: &Marks,
        path: &Path,
        start: FlowNodeId,
    ) -> TypeId {
        let mut tests: Vec<(Node, bool)> = Vec::new();
        let mut flow = start;
        let mut met = false;
        for _ in 0..TESTS {
            if flow.is_nil() {
                break;
            }
            let data = flow.get_flow(ast);
            if data
                .flags
                .intersects(FlowFlags::CONDITION | FlowFlags::CALL)
            {
                if narrows_unstably(&mut self.walks, checker, ast, marks, path, flow, data) {
                    met = true;
                    break;
                }
                if data.flags.intersects(FlowFlags::CONDITION) {
                    tests.push((data.node, data.flags.intersects(FlowFlags::TRUE_CONDITION)));
                }
                flow = data.antecedent;
            } else if data
                .flags
                .intersects(FlowFlags::ASSIGNMENT | FlowFlags::ARRAY_MUTATION)
            {
                flow = data.antecedent;
            } else if let Some(next) = call_node_antecedent(data) {
                flow = next;
            } else {
                break;
            }
        }
        if !met {
            return path.declared;
        }
        let mut state = FlowState {
            reference: path.read,
            reference_kind: path.read.kind(ast),
            declared_type: path.declared,
            initial_type: path.declared,
            path: Some(Rc::clone(&path.reads)),
            ..FlowState::default()
        };
        tests
            .into_iter()
            .rev()
            .fold(path.declared, |ty, (test, holds)| {
                checker.narrow_type(&mut state, ty, test, holds)
            })
    }
}

/// Whether no narrowing before the node of `data` is a read's of `path`: an
/// assignment of the path or of a prefix, which gives its own type, or what
/// ends the narrowing of a path.
fn ends_before(checker: &mut Checker<'_>, path: &Path, data: &FlowNode) -> bool {
    data.flags.intersects(FlowFlags::ASSIGNMENT)
        && data.node.is_some()
        && (checker.is_matching_reference(path.read, data.node)
            || checker.contains_matching_reference(path.read, data.node))
        || checker
            .path_narrowing_ends_at(path.read, &path.reads, data)
            .is_some()
}

/// The walk from a read of `path` to a predicate's call that narrows it.
fn visit(
    walks: &mut FlowWalks<Sought>,
    checker: &mut Checker<'_>,
    ast: &Ast,
    marks: &Marks,
    path: &Path,
    at: At<'_>,
) -> Visit {
    if ends_before(checker, path, at.data) {
        return Visit::Stop;
    }
    if narrows_unstably(walks, checker, ast, marks, path, at.flow, at.data) {
        return Visit::Found;
    }
    // (A join that gives the declared type back: no narrowing before it is
    // the read's.)
    if !at.first && at.exact && is_join(at.data) && walks.take_query() {
        let ty = type_at(checker, path, at.flow);
        if ty == path.declared {
            return Visit::Stop;
        }
    }
    Visit::Past
}

/// Whether the node `flow` (of `data`) narrows the path `path` by a test
/// that [`names_unstably`] says of.
fn narrows_unstably(
    walks: &mut FlowWalks<Sought>,
    checker: &mut Checker<'_>,
    ast: &Ast,
    marks: &Marks,
    path: &Path,
    flow: FlowNodeId,
    data: &FlowNode,
) -> bool {
    if !names_unstably(walks, checker, ast, marks, path, data) {
        return false;
    }
    // (Of a test of another value beside the path's, the type is the same
    // before it.)
    if !walks.take_query() || !walks.take_query() {
        return true;
    }
    type_at(checker, path, flow) != type_at(checker, path, data.antecedent)
}

/// Whether the node of `data`, a test, an assertion's call or a `switch
/// (true)`'s clauses, tests the path `path` by a call of `calls`, or by an
/// aliased condition or a kept discriminant the path may have changed
/// after.
fn names_unstably(
    walks: &mut FlowWalks<Sought>,
    checker: &mut Checker<'_>,
    ast: &Ast,
    marks: &Marks,
    path: &Path,
    data: &FlowNode,
) -> bool {
    let from = data.antecedent;
    // (A `switch` over a kept discriminant narrows by its value.)
    if data.flags.intersects(FlowFlags::SWITCH_CLAUSE) {
        let switch = data.as_flow_switch_clause_data(ast).switch_statement;
        if kept_changes(
            walks,
            checker,
            ast,
            marks,
            path,
            switch.expression(ast),
            from,
        ) {
            return true;
        }
    }
    for tested in tests_of(ast, data) {
        if calls_of(checker, ast, marks, path, tested)
            || kept_changes(walks, checker, ast, marks, path, tested, from)
        {
            return true;
        }
        for declaration in aliases(checker, ast, path, tested) {
            let condition = declaration.initializer(ast);
            // (One that names the path by another alias alone is that one's:
            // it is declared before.)
            if calls_of(checker, ast, marks, path, condition)
                || kept_changes(walks, checker, ast, marks, path, condition, from)
                || names(checker, ast, marks, path, condition)
                    && changes_after(walks, checker, ast, path, declaration, from)
            {
                return true;
            }
        }
    }
    false
}

/// Whether `tested`, the test after the node `from`, names a kept
/// discriminant of the path `path` that the path may have changed after.
fn kept_changes(
    walks: &mut FlowWalks<Sought>,
    checker: &mut Checker<'_>,
    ast: &Ast,
    marks: &Marks,
    path: &Path,
    tested: Node,
    from: FlowNodeId,
) -> bool {
    kept_within(ast, marks, tested).iter().any(|kept| {
        checker.is_matching_reference(path.read, kept.object)
            && changes_after(walks, checker, ast, path, kept.declaration, from)
    })
}

/// The names of kept discriminants within the expression `node`.
fn kept_within<'m>(ast: &Ast, marks: &'m Marks, node: Node) -> &'m [Kept] {
    let (start, end) = (node.pos(ast), node.end(ast));
    let first = marks
        .kept
        .partition_point(|kept| kept.name.pos(ast) < start);
    let last = marks.kept.partition_point(|kept| kept.name.pos(ast) < end);
    marks.kept.get(first..last).unwrap_or_default()
}

/// The object whose member the variable or the pattern's element
/// `declaration` holds, where it is one TypeScript narrows by the variable
/// and is itself read through a path.
fn kept_object(ast: &Ast, declaration: Node) -> Option<Node> {
    if declaration.is_nil() {
        return None;
    }
    let object = match declaration.kind(ast) {
        SyntaxKind::VariableDeclaration => {
            let member = get_candidate_variable_declaration_initializer(ast, declaration);
            (member.is_some() && super::is_access(ast, member)).then(|| member.expression(ast))
        }
        SyntaxKind::BindingElement if declaration.initializer(ast).is_nil() => {
            let of = declaration.parent(ast).parent(ast);
            Some(get_candidate_variable_declaration_initializer(ast, of))
        }
        _ => None,
    }?;
    (object.is_some()
        && !matches!(
            object.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::ThisKeyword
        ))
    .then_some(object)
}

/// The conditions that the node of `data` tests: a condition's, a call's,
/// and the `case` expressions of a `switch (true)` that its clauses come
/// after or are (`narrowTypeBySwitchOnTrue`; a `switch` over another value
/// narrows by that value alone).
fn tests_of(ast: &Ast, data: &FlowNode) -> Vec<Node> {
    if data.flags.intersects(FlowFlags::SWITCH_CLAUSE) {
        let switch = data.as_flow_switch_clause_data(ast);
        let statement = switch.switch_statement;
        if skip_parentheses(ast, statement.expression(ast)).kind(ast) != SyntaxKind::TrueKeyword {
            return Vec::new();
        }
        let clauses = statement.case_block(ast).clauses(ast).nodes(ast);
        // (Past a `default` every other case failed.)
        let to_default = switch.clause_start == switch.clause_end
            || clauses
                .iter()
                .zip(0i32..)
                .filter(|(_, index)| (switch.clause_start..switch.clause_end).contains(index))
                .any(|(clause, _)| clause.kind(ast) == SyntaxKind::DefaultClause);
        return clauses
            .iter()
            .zip(0i32..)
            .filter(|(clause, index)| {
                clause.kind(ast) == SyntaxKind::CaseClause
                    && (to_default || *index < switch.clause_end)
            })
            .map(|(clause, _)| clause.expression(ast))
            .collect();
    }
    let tests = data
        .flags
        .intersects(FlowFlags::CONDITION | FlowFlags::CALL)
        && data.node.is_some();
    if tests { vec![data.node] } else { Vec::new() }
}

/// The checker's type of the path at the flow node `flow`.
fn type_at(checker: &mut Checker<'_>, path: &Path, flow: FlowNodeId) -> TypeId {
    checker.get_flow_type_of_reference_ex(path.read, path.declared, path.declared, Node::NIL, flow)
}

/// Whether one of `calls` within `tested` has a predicate that may narrow
/// the path: of an argument (or a receiver) that is the path or a member
/// of it, or one that asserts a condition that names it. (A kept
/// discriminant as the argument narrows nothing: `hasMatchingArgument`.)
fn calls_of(
    checker: &mut Checker<'_>,
    ast: &Ast,
    marks: &Marks,
    path: &Path,
    tested: Node,
) -> bool {
    let (start, end) = (tested.pos(ast), tested.end(ast));
    let calls = &marks.calls;
    let first = calls.partition_point(|call| call.pos(ast) < start);
    for &call in calls.iter().skip(first) {
        if call.pos(ast) >= end {
            break;
        }
        let Some(signature) = checker
            .typed_facts()
            .expression(call)
            .and_then(|facts| facts.signature)
        else {
            continue;
        };
        let predicate = checker.get_type_predicate_of_signature_exported(signature);
        if predicate.is_nil() {
            continue;
        }
        // (`asserts cond`: the condition's own tests, which may be an
        // aliased condition's.)
        let asserts_condition = checker.pred(predicate).kind
            == TypePredicateKind::ASSERTS_IDENTIFIER
            && checker.pred(predicate).t.is_nil();
        let mut argument = checker.get_type_predicate_argument(predicate, call);
        if asserts_condition {
            if argument.is_some()
                && (names(checker, ast, marks, path, argument)
                    || aliases(checker, ast, path, argument)
                        .into_iter()
                        .any(|alias| names(checker, ast, marks, path, alias.initializer(ast))))
            {
                return true;
            }
            continue;
        }
        // Down the argument's own path: as long as it is written.
        while argument.is_some() {
            argument = skip_parentheses(ast, argument);
            if checker.is_matching_reference(path.read, argument) {
                return true;
            }
            argument = match argument.kind(ast) {
                SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression => argument.expression(ast),
                _ => Node::NIL,
            };
        }
    }
    false
}

/// Whether the path, or a kept discriminant of it, is written in the
/// expression `node`.
fn names(checker: &mut Checker<'_>, ast: &Ast, marks: &Marks, path: &Path, node: Node) -> bool {
    if kept_within(ast, marks, node)
        .iter()
        .any(|kept| checker.is_matching_reference(path.read, kept.object))
    {
        return true;
    }
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if super::is_access(ast, node) && checker.is_matching_reference(path.read, node) {
            return true;
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    false
}

/// The declarations of the `const`s without a type annotation that the
/// test `tested` names as conditions, which TypeScript inlines there of a
/// path of constants (`isConstantReference`), and those their initializers
/// name.
fn aliases(checker: &mut Checker<'_>, ast: &Ast, path: &Path, tested: Node) -> Vec<Node> {
    let mut found = Vec::new();
    if !path.constant {
        return found;
    }
    let mut stack = vec![(tested, 0usize)];
    while let Some((node, level)) = stack.pop() {
        match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => stack.push((node.expression(ast), level)),
            SyntaxKind::PrefixUnaryExpression => stack.push((node.operand(ast), level)),
            SyntaxKind::BinaryExpression => {
                stack.push((node.left(ast), level));
                stack.push((node.right(ast), level));
            }
            SyntaxKind::Identifier if level < ALIASES => {
                let Some(symbol) = variable(checker, node) else {
                    continue;
                };
                let declaration = checker.sym(symbol).value_declaration;
                if declaration.is_some()
                    && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                    && declaration.type_(ast).is_nil()
                    && declaration.initializer(ast).is_some()
                    && checker.is_constant_variable(symbol)
                    && !found.contains(&declaration)
                {
                    found.push(declaration);
                    stack.push((declaration.initializer(ast), level.saturating_add(1)));
                }
            }
            _ => {}
        }
    }
    found
}

/// The variable the identifier `node` names.
fn variable(checker: &mut Checker<'_>, node: Node) -> Option<SymbolId> {
    let symbol = checker.get_resolved_symbol_or_nil(node);
    symbol.is_some().then_some(symbol)
}

/// Whether a call or a write that ends the path's narrowing lies on a way
/// from the declaration `declaration` of an aliased condition or a kept
/// discriminant to the test
/// whose antecedent is `from`, or the test is in a function the
/// declaration is not in, which runs later.
fn changes_after(
    walks: &mut FlowWalks<Sought>,
    checker: &mut Checker<'_>,
    ast: &Ast,
    path: &Path,
    declaration: Node,
    from: FlowNodeId,
) -> bool {
    let key = path.key.map(|key| Sought::EndAfter(key, declaration));
    walks.reaches(ast, from, key, &mut |_, at| {
        let data = at.data;
        if data.flags.intersects(FlowFlags::ASSIGNMENT) && data.node == declaration {
            return Visit::Stop;
        }
        if data.flags.intersects(FlowFlags::START) || ends_before(checker, path, data) {
            return Visit::Found;
        }
        Visit::Past
    })
}

/// The key of the path `read` ([`PathKey`]); `None` of one the checker
/// keys no flow by, or longer than [`KEY_STEPS`].
pub(super) fn path_key(
    checker: &mut Checker<'_>,
    ast: &Ast,
    read: Node,
    declared: TypeId,
) -> Option<PathKey> {
    let mut at = read;
    let mut steps = 0usize;
    while matches!(
        at.kind(ast),
        SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::ParenthesizedExpression
    ) {
        steps = steps.saturating_add(1);
        if steps > KEY_STEPS {
            return None;
        }
        at = at.expression(ast);
    }
    let mut builder = KeyBuilder::default();
    checker
        .write_flow_cache_key(&mut builder, read, declared, declared, Node::NIL)
        .then(|| {
            let key = builder.hash();
            (key.hi, key.lo)
        })
}

/// Whether a parameter of the signature `signature` is declared of a type
/// with a call signature, which its function may call. (As declared: of an
/// instance, `Array.isArray`'s `T` is the argument's type.)
fn takes_function(checker: &mut Checker<'_>, signature: SignatureId) -> bool {
    let target = checker.sig(signature).target;
    let signature = if target.is_some() { target } else { signature };
    let parameters = checker.sig(signature).parameters.to_vec();
    let mut pending: Vec<TypeId> = Vec::with_capacity(parameters.len());
    for parameter in parameters {
        pending.push(checker.get_type_of_symbol(parameter));
    }
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        let apparent = checker.get_apparent_type_exported(ty);
        if !checker
            .get_signatures_of_type_exported(apparent, SignatureKind::CALL)
            .is_empty()
        {
            return true;
        }
        pending.extend(super::parts(checker, apparent));
    }
    false
}
