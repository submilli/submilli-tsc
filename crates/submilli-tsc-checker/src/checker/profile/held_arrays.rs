//! Row `no-evolving-any` (the operator's O-05 and O-177; PRF-015, D-881,
//! D-883, D-884, D-885): which arrays declared empty keep TypeScript's evolving
//! type, and which are held (`unknown[]`).
//!
//! TypeScript types an array declared empty (`const xs = []`, `let xs =
//! []`, of no annotation: `autoArrayType`) at each read by the writes its
//! declaring function's flow walk sees, and nothing else. The analysis is
//! fail-safe (D-884, as INT-049's D-339): an array keeps that type only
//! where every reference is on a closed list, and anything else holds it.
//! It is **not held** only if all of:
//!
//! 1. Every reference is in its declaring flow container: one in another
//!    function-like node (a closure, a nested function, an immediately
//!    invoked function of any kind), in a class or an enum, a property
//!    declaration or a module block, or an export specifier's local
//!    (`export { xs }`, which a module that imports it reads and writes),
//!    holds it; so does one before the declaration.
//! 2. Every write is a seen write on a statement's own spine (D-883): an
//!    expression statement that is itself `xs.push(…)`, `xs.unshift(…)`,
//!    `xs[k] = v` or `xs = v`, whose operands do not reference the array.
//!    Any other write holds it: an assignment of the array (of any
//!    operator, a destructuring's or a loop head's target, `++`, `--`,
//!    `delete`), of one of its elements or members, and every other
//!    position the pin types as the evolving marker `any[]` (a `push` or
//!    `unshift` receiver under any call, an element assignment's receiver,
//!    `isEvolvingArrayOperationTarget`; through parentheses, an
//!    assignment's target or a comma's right operand, `getReferenceRoot`;
//!    through `!` too, which the binder's `ArrayMutation` matches).
//! 3. Every other reference is an own read on the list, or a use after
//!    every write. An own read is `xs.length`, an element read `xs[k]`
//!    whose key does not reference the array (and that is not called or a
//!    tag, through parentheses, `!` or a cast: it runs with the array as
//!    `this`), or a call `xs.m(…)` of `m` among `join`, `slice`, `at`,
//!    `includes`, `indexOf`, `lastIndexOf`, `toString` whose arguments do
//!    not reference the array; the access of `length` or of an element
//!    only as a read (no target), the receiver the access's own
//!    expression. Any other use (an escape, a spread, a `for…of`, a test,
//!    another member's call, an own read whose operands reference the
//!    array) is safe only after every write: it starts after every
//!    write's statement ends, and no loop around it in its container
//!    contains a write, but a loop whose body holds a block-scoped
//!    declaration (a new array each round; a `var`'s or a loop head's
//!    declaration is the same array the next round). A use in a `try`
//!    block whose `finally` writes precedes that write in source order, so
//!    it is held by the order.
//!
//! After the last write no write follows a use, so the value it hands on
//! has the array's final type, and a write through it is checked against
//! that type. A form left off the lists is an over-approximation:
//! `unknown[]` where TypeScript's type would be sound, the program gets a
//! type error (stated in the row).
//!
//! A variable TypeScript types by its assignments (`let x;`, `let x =
//! null`: `autoType`) is an evolving array from an assignment of `[]`,
//! held by the same criterion.
//!
//! Such an array is the operator's `unknown[]` (O-05), declared so
//! (`hook_held_evolving_array`) or, of a variable typed by its
//! assignments, assigned so (`hook_held_evolving_assignment`). The
//! analysis reads the syntax and the binder's scopes alone (a reference
//! resolves to the innermost scope that declares its name as a value, as
//! `resolveName` finds a local), in one walk of each source file, kept for
//! the program's check.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

/// The members of an array whose call the flow walk sees as its write
/// (`isPushOrUnshiftIdentifier`).
const WRITING_MEMBERS: [&str; 2] = ["push", "unshift"];

/// The members of an array whose call is an own read (D-884).
const READING_MEMBERS: [&str; 7] = [
    "join",
    "slice",
    "at",
    "includes",
    "indexOf",
    "lastIndexOf",
    "toString",
];

/// What the walk knows of a node from its ancestors.
#[derive(Clone, Copy)]
struct Context {
    /// The node's flow container.
    container: Node,
    /// The depth of the loop stack where the container starts.
    loops_base: usize,
    /// Whether the node is written: an assignment's target (through
    /// parentheses, `!`, a cast and a destructuring's parts), the operand
    /// of `++`, `--` or `delete`, a `for…in` or `for…of` head.
    written: bool,
    /// Whether the node's parent is written.
    parent_written: bool,
    /// Of a node in a `case`'s test, the position of the case block: the
    /// tests run before the clauses' bodies, a `default`'s written above
    /// them too (the one place a statement written later runs earlier).
    case_test: Option<i32>,
}

/// An own read (clause 3).
enum OwnRead {
    /// `xs.length`.
    Plain,
    /// An element read or a reading member's call, whose operands (the
    /// span) must hold no reference to the array.
    Operands(i32, i32),
}

/// A use that is safe only after every write (clause 3).
#[derive(Clone, Copy)]
struct Use {
    pos: i32,
    /// The span of the outermost loop around the use in its container that
    /// does not make a new array each round.
    loop_: Option<(i32, i32)>,
}

/// An array declared empty, and what its references showed.
struct Candidate {
    declaration: Node,
    /// The declaration's flow container, once the walk meets it.
    container: Option<Node>,
    /// The loops around the declaration in its container whose rounds each
    /// make a new array.
    loop_depth: usize,
    held: bool,
    /// The positions of its references in its container.
    references: Vec<i32>,
    /// The spans of its seen writes' statements.
    writes: Vec<(i32, i32)>,
    /// Its own reads of operands: the operands' span, which must hold no
    /// reference to it, and the use the read is otherwise.
    reads: Vec<(i32, i32, Use)>,
    /// Its other uses.
    uses: Vec<Use>,
}

impl Candidate {
    const fn new(declaration: Node) -> Candidate {
        Candidate {
            declaration,
            container: None,
            loop_depth: 0,
            held: false,
            references: Vec::new(),
            writes: Vec::new(),
            reads: Vec::new(),
            uses: Vec::new(),
        }
    }

    fn is_held(mut self) -> bool {
        if self.held {
            return true;
        }
        self.references.sort_unstable();
        let references = &self.references;
        let count_in = |from: i32, to: i32| {
            let first = references.partition_point(|&at| at < from);
            let last = references.partition_point(|&at| at < to);
            last.saturating_sub(first)
        };
        // (Clause 2: a write's operands reference the array; the receiver
        // is the statement's one reference.)
        if self
            .writes
            .iter()
            .any(|&(from, to)| count_in(from, to) != 1)
        {
            return true;
        }
        // (Clause 3: an own read whose operands reference the array is a
        // use.)
        for &(from, to, used) in &self.reads {
            if count_in(from, to) > 0 {
                self.uses.push(used);
            }
        }
        let Some(last) = self.writes.iter().map(|&(_, end)| end).max() else {
            return false;
        };
        let mut starts: Vec<i32> = self.writes.iter().map(|&(start, _)| start).collect();
        starts.sort_unstable();
        self.uses.iter().any(|used| {
            used.pos < last
                || used.loop_.is_some_and(|(from, to)| {
                    let first = starts.partition_point(|&start| start < from);
                    starts.get(first).is_some_and(|&start| start < to)
                })
        })
    }
}

/// A step of the walk.
enum Step {
    Enter(Node, Context),
    /// A node left: the names its scope bound, and whether it was a loop.
    Leave {
        bound: Vec<Name>,
        loop_: bool,
    },
}

/// The declarations of `root` that declare an array empty (or a variable
/// typed by its assignments) and that the criterion holds (the module
/// documentation).
pub(super) fn held_arrays(ast: &Ast, symbols: &SymbolArena<'_>, root: Node) -> FxHashSet<Node> {
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut by_symbol: FxHashMap<SymbolId, usize> = FxHashMap::default();
    let mut names: FxHashSet<Name> = FxHashSet::default();
    // (First the declarations, whose names the scopes are then asked for.)
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        if is_evolving_declaration(ast, node) {
            let symbol = node.symbol(ast);
            if symbol.is_some() {
                names.insert(node.name(ast).text_name(ast));
                let mut candidate = Candidate::new(node);
                // (A variable of two such declarations, `var xs = []; var xs
                // = [];`: both held.)
                if let Some(&other) = by_symbol.get(&symbol)
                    && let Some(other) = candidates.get_mut(other)
                {
                    other.held = true;
                    candidate.held = true;
                }
                by_symbol.insert(symbol, candidates.len());
                candidates.push(candidate);
            }
        }
    }
    if candidates.is_empty() {
        return FxHashSet::default();
    }
    // The bindings in scope of each candidate's name, innermost last, and
    // the loops around the node walked, outermost first.
    let mut bindings: FxHashMap<Name, Vec<SymbolId>> = FxHashMap::default();
    let mut loops: Vec<Node> = Vec::new();
    // (A function's locals declared in its body, bound when the walk
    // enters the body: a parameter's reference resolves past them.)
    let mut body_bindings: FxHashMap<Node, Vec<(Name, SymbolId)>> = FxHashMap::default();
    let mut steps = vec![Step::Enter(
        root,
        Context {
            container: root,
            loops_base: 0,
            written: false,
            parent_written: false,
            case_test: None,
        },
    )];
    while let Some(step) = steps.pop() {
        let (node, context) = match step {
            Step::Enter(node, context) => (node, context),
            Step::Leave { bound, loop_ } => {
                for name in bound {
                    if let Some(stack) = bindings.get_mut(&name) {
                        stack.pop();
                    }
                }
                if loop_ {
                    loops.pop();
                }
                continue;
            }
        };
        let locals = node.locals(ast);
        let mut bound = Vec::new();
        // (A function or class expression's own name binds its expression
        // inside it, outside its locals: `resolveName`'s case of the
        // expression after its locals.)
        if matches!(
            node.kind(ast),
            SyntaxKind::FunctionExpression | SyntaxKind::ClassExpression
        ) && let own = node.name(ast)
            && own.is_some()
        {
            let name = own.text_name(ast);
            if names.contains(&name) {
                bindings.entry(name).or_default().push(node.symbol(ast));
                bound.push(name);
            }
        }
        // (A function's local declared in its body is no binding of its
        // parameters' references, which resolve past it:
        // `useOuterVariableScopeInParameter`, of no scope change at the
        // newest language level.)
        let body = Some(node.body(ast))
            .filter(|body| is_function_like_kind(node.kind(ast)) && body.is_some());
        // (A value binds the name; a type does not, nor an alias, which
        // `getSymbol` takes past where its target has no value: an alias in
        // an inner scope, an `import =`, holds the array, fail-safe.)
        if locals.is_some() {
            for (name, symbol) in symbols.iter(locals) {
                if names.contains(&name) && symbols.sym(symbol).flags.intersects(SymbolFlags::VALUE)
                {
                    let declaration = symbols.sym(symbol).value_declaration;
                    if let Some(body) = body
                        && declaration.is_some()
                        && declaration.pos(ast) >= body.pos(ast)
                        && declaration.end(ast) <= body.end(ast)
                    {
                        body_bindings.entry(body).or_default().push((name, symbol));
                    } else {
                        bindings.entry(name).or_default().push(symbol);
                        bound.push(name);
                    }
                }
            }
        }
        if let Some(deferred) = body_bindings.remove(&node) {
            for (name, symbol) in deferred {
                bindings.entry(name).or_default().push(symbol);
                bound.push(name);
            }
        }
        if node.kind(ast) == SyntaxKind::Identifier
            && names.contains(&node.text_name(ast))
            && !is_name(ast, node.parent(ast), node)
            && let Some(&index) = bindings
                .get(&node.text_name(ast))
                .and_then(|stack| stack.last())
                .and_then(|symbol| by_symbol.get(symbol))
            && let Some(candidate) = candidates.get_mut(index)
        {
            let depth = loops.len().saturating_sub(context.loops_base);
            let loop_ = (depth > candidate.loop_depth)
                .then(|| {
                    loops
                        .get(context.loops_base.saturating_add(candidate.loop_depth))
                        .map(|around| (around.pos(ast), around.end(ast)))
                })
                .flatten();
            note_reference(ast, candidate, node, context, loop_);
        }
        if let Some(&index) = by_symbol.get(&node.symbol(ast))
            && let Some(candidate) = candidates.get_mut(index)
            && candidate.declaration == node
        {
            candidate.container = Some(context.container);
            candidate.loop_depth = fresh_loop_depth(
                ast,
                node,
                loops.get(context.loops_base..).unwrap_or_default(),
            );
        }
        let loop_ = is_iteration_statement(ast, node, false);
        steps.push(Step::Leave { bound, loop_ });
        if loop_ {
            loops.push(node);
        }
        let mut children = Vec::new();
        node.for_each_child(ast, |child| {
            children.push(child);
            false
        });
        for child in children.into_iter().rev() {
            // (A type holds no reference to a value that runs; an
            // expression with type arguments holds one, as a class's base or
            // an instantiation expression, `(f)<T>`, does.)
            if is_type_node(ast, child)
                && child.kind(ast) != SyntaxKind::ExpressionWithTypeArguments
            {
                continue;
            }
            let child_context = if is_flow_container(ast, child) {
                Context {
                    container: child,
                    loops_base: loops.len(),
                    written: false,
                    parent_written: false,
                    case_test: None,
                }
            } else {
                Context {
                    container: context.container,
                    loops_base: context.loops_base,
                    written: is_written(ast, node, context.written, child),
                    parent_written: context.written,
                    case_test: if node.kind(ast) == SyntaxKind::CaseClause
                        && node.expression(ast) == child
                    {
                        Some(node.parent(ast).pos(ast))
                    } else {
                        context.case_test
                    },
                }
            };
            steps.push(Step::Enter(child, child_context));
        }
    }
    candidates
        .into_iter()
        .filter_map(|candidate| {
            let declaration = candidate.declaration;
            candidate.is_held().then_some(declaration)
        })
        .collect()
}

/// The number of the loops `loops` around `declaration` (outermost first,
/// in its container) whose rounds each make a new array: of a block-scoped
/// declaration, each loop whose body holds it (a loop head's declaration is
/// copied to the next round, the same array); of a `var`, none.
fn fresh_loop_depth(ast: &Ast, declaration: Node, loops: &[Node]) -> usize {
    if !get_combined_node_flags(ast, declaration).intersects(NodeFlags::BLOCK_SCOPED) {
        return 0;
    }
    let in_body = |around: &Node| {
        let body = around.statement(ast);
        body.is_some()
            && declaration.pos(ast) >= body.pos(ast)
            && declaration.end(ast) <= body.end(ast)
    };
    match loops.last() {
        Some(innermost) if !in_body(innermost) => loops.len().saturating_sub(1),
        _ => loops.len(),
    }
}

/// Notes `reference`, in `context`, to `candidate`, inside the loop span
/// `loop_` (the outermost one around it in its container that does not
/// make a new array each round), if any.
fn note_reference(
    ast: &Ast,
    candidate: &mut Candidate,
    reference: Node,
    context: Context,
    loop_: Option<(i32, i32)>,
) {
    // (Clause 1: another container, or before the declaration, where the
    // walk has not met it yet.)
    if candidate.container != Some(context.container) {
        candidate.held = true;
        return;
    }
    let pos = reference.pos(ast);
    candidate.references.push(pos);
    let used = Use {
        pos: context.case_test.unwrap_or(pos),
        loop_,
    };
    if let Some(statement) = seen_write_statement(ast, reference) {
        candidate
            .writes
            .push((statement.pos(ast), statement.end(ast)));
    } else if context.written
        || is_marker(ast, reference)
        || context.parent_written && is_access_of(ast, reference.parent(ast), reference)
        || reference.parent(ast).kind(ast) == SyntaxKind::ExportSpecifier
    {
        candidate.held = true;
    } else if let Some(read) = own_read(ast, reference) {
        if let OwnRead::Operands(from, to) = read {
            candidate.reads.push((from, to, used));
        }
    } else {
        candidate.uses.push(used);
    }
}

/// The statement of the seen write whose receiver is `reference` (clause
/// 2): an expression statement that is itself `xs.push(…)`,
/// `xs.unshift(…)`, `xs[k] = v` or `xs = v`, of no optional chain.
fn seen_write_statement(ast: &Ast, reference: Node) -> Option<Node> {
    let parent = reference.parent(ast);
    let written = match parent.kind(ast) {
        SyntaxKind::PropertyAccessExpression
            if parent.expression(ast) == reference && parent.question_dot_token(ast).is_nil() =>
        {
            let call = parent.parent(ast);
            (WRITING_MEMBERS.contains(&parent.name(ast).text(ast))
                && call.kind(ast) == SyntaxKind::CallExpression
                && call.expression(ast) == parent
                && call.question_dot_token(ast).is_nil())
            .then_some(call)
        }
        SyntaxKind::ElementAccessExpression
            if parent.expression(ast) == reference && parent.question_dot_token(ast).is_nil() =>
        {
            let assignment = parent.parent(ast);
            is_plain_assignment_of(ast, assignment, parent).then_some(assignment)
        }
        SyntaxKind::BinaryExpression => {
            is_plain_assignment_of(ast, parent, reference).then_some(parent)
        }
        _ => None,
    }?;
    let statement = written.parent(ast);
    (statement.kind(ast) == SyntaxKind::ExpressionStatement && statement.expression(ast) == written)
        .then_some(statement)
}

/// Whether `node` is an `=` assignment to `target`.
fn is_plain_assignment_of(ast: &Ast, node: Node, target: Node) -> bool {
    node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && node.left(ast) == target
}

/// Whether the pin types `reference` as the evolving marker `any[]`, or
/// its flow walk takes a write through it, other than at a seen write: a
/// `push` or `unshift` receiver under any call, an element assignment's
/// receiver (`isEvolvingArrayOperationTarget`), through parentheses, an
/// assignment's target, a comma's right operand (`getReferenceRoot`) and
/// `!` (the binder's `ArrayMutation` of `isNarrowableReference`, matched
/// by `isMatchingReference`: `xs!.push(1)` is a write the walk sees).
fn is_marker(ast: &Ast, reference: Node) -> bool {
    let mut root = reference;
    loop {
        let parent = root.parent(ast);
        let passes = match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => true,
            SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                SyntaxKind::EqualsToken => parent.left(ast) == root,
                SyntaxKind::CommaToken => parent.right(ast) == root,
                _ => false,
            },
            _ => false,
        };
        if !passes {
            break;
        }
        root = parent;
    }
    let access = root.parent(ast);
    match access.kind(ast) {
        SyntaxKind::PropertyAccessExpression if access.expression(ast) == root => {
            WRITING_MEMBERS.contains(&access.name(ast).text(ast))
                && access.parent(ast).kind(ast) == SyntaxKind::CallExpression
        }
        SyntaxKind::ElementAccessExpression if access.expression(ast) == root => {
            is_plain_assignment_of(ast, access.parent(ast), access)
        }
        _ => false,
    }
}

/// Whether `access` is a member or an element access of `receiver`.
fn is_access_of(ast: &Ast, access: Node, receiver: Node) -> bool {
    matches!(
        access.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    ) && access.expression(ast) == receiver
}

/// The own read whose receiver is `reference` (clause 3), if it is one; of
/// an access no assignment writes (`note_reference` holds the array at a
/// written one).
fn own_read(ast: &Ast, reference: Node) -> Option<OwnRead> {
    let access = reference.parent(ast);
    let user = access.parent(ast);
    match access.kind(ast) {
        SyntaxKind::ElementAccessExpression if access.expression(ast) == reference => {
            // (An element called or a tag runs with the array as `this`,
            // through the outer expressions JavaScript keeps the reference
            // through and TypeScript skips, `skipOuterExpressions`.)
            let mut callee = access;
            let mut user = user;
            while matches!(
                user.kind(ast),
                SyntaxKind::ParenthesizedExpression
                    | SyntaxKind::NonNullExpression
                    | SyntaxKind::AsExpression
                    | SyntaxKind::SatisfiesExpression
                    | SyntaxKind::TypeAssertionExpression
                    | SyntaxKind::ExpressionWithTypeArguments
            ) {
                callee = user;
                user = user.parent(ast);
            }
            let called = match user.kind(ast) {
                SyntaxKind::CallExpression => user.expression(ast) == callee,
                SyntaxKind::TaggedTemplateExpression => user.tag(ast) == callee,
                _ => false,
            };
            let key = access.argument_expression(ast);
            (!called).then_some(OwnRead::Operands(key.pos(ast), access.end(ast)))
        }
        // (A private name is no array's member, nor is `length` callable:
        // type errors either way.)
        SyntaxKind::PropertyAccessExpression if access.expression(ast) == reference => {
            let name = access.name(ast).text(ast);
            if name == "length" {
                return Some(OwnRead::Plain);
            }
            (READING_MEMBERS.contains(&name)
                && user.kind(ast) == SyntaxKind::CallExpression
                && user.expression(ast) == access)
                .then_some(OwnRead::Operands(access.end(ast), user.end(ast)))
        }
        _ => None,
    }
}

/// Whether `child`, a child of `parent` (written where `parent_written`),
/// is written: an assignment's target (`getAssignmentTargetKind`, through
/// parentheses, `!`, a cast, an array or object literal's element, a
/// spread, a property's value), the operand of `++`, `--` or `delete`, a
/// `for…in` or `for…of` head.
fn is_written(ast: &Ast, parent: Node, parent_written: bool, child: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::BinaryExpression => {
            is_assignment_operator(parent.operator_token(ast).kind(ast))
                && parent.left(ast) == child
        }
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => matches!(
            parent.operator(ast),
            SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
        ),
        SyntaxKind::DeleteExpression => true,
        SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement => parent.initializer(ast) == child,
        SyntaxKind::ParenthesizedExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::AsExpression
        | SyntaxKind::SatisfiesExpression
        | SyntaxKind::TypeAssertionExpression
        | SyntaxKind::ArrayLiteralExpression
        | SyntaxKind::ObjectLiteralExpression
        | SyntaxKind::SpreadElement
        | SyntaxKind::SpreadAssignment => parent_written,
        SyntaxKind::PropertyAssignment => parent_written && parent.initializer(ast) == child,
        SyntaxKind::ShorthandPropertyAssignment => parent_written && parent.name(ast) == child,
        _ => false,
    }
}

/// Whether `node` starts a flow container of its own for this analysis: a
/// function-like node (any immediately invoked one too), a class, an enum,
/// a property declaration, a module block or a source file.
fn is_flow_container(ast: &Ast, node: Node) -> bool {
    let kind = node.kind(ast);
    is_function_like_kind(kind)
        || matches!(
            kind,
            SyntaxKind::ClassDeclaration
                | SyntaxKind::ClassExpression
                | SyntaxKind::ClassStaticBlockDeclaration
                | SyntaxKind::EnumDeclaration
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::ModuleBlock
                | SyntaxKind::SourceFile
        )
}

/// Whether the identifier `child` of `parent` is a name, no reference to a
/// value of the scope: of a member, a declaration, a label, an import or a
/// re-export (`export { xs } from "./m"`, a type-only export, an exported
/// name `export { a as xs }`), `new.target`'s. (A name not listed is taken
/// as a reference: held, never missed.)
pub(super) fn is_name(ast: &Ast, parent: Node, child: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::MetaProperty => true,
        SyntaxKind::ExportSpecifier => {
            parent.property_name(ast).is_some() && parent.name(ast) == child
                || parent.is_type_only(ast)
                || {
                    let declaration = parent.parent(ast).parent(ast);
                    declaration.is_type_only(ast) || declaration.module_specifier(ast).is_some()
                }
        }
        SyntaxKind::BindingElement | SyntaxKind::ImportSpecifier => {
            parent.name(ast) == child || parent.property_name(ast) == child
        }
        SyntaxKind::LabeledStatement
        | SyntaxKind::BreakStatement
        | SyntaxKind::ContinueStatement => parent.label(ast) == child,
        SyntaxKind::QualifiedName => parent.right(ast) == child,
        SyntaxKind::PropertyAccessExpression
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor
        | SyntaxKind::PropertySignature
        | SyntaxKind::MethodSignature
        | SyntaxKind::EnumMember
        | SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::FunctionDeclaration
        | SyntaxKind::ClassDeclaration
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ClassExpression
        | SyntaxKind::TypeAliasDeclaration
        | SyntaxKind::InterfaceDeclaration
        | SyntaxKind::TypeParameter
        | SyntaxKind::EnumDeclaration
        | SyntaxKind::ModuleDeclaration
        | SyntaxKind::ImportClause
        | SyntaxKind::NamespaceImport
        | SyntaxKind::ImportEqualsDeclaration => parent.name(ast) == child,
        _ => false,
    }
}

/// Whether `node` declares, with no annotation, a variable of an identifier
/// initialized by an empty array literal, `null` or `undefined`, or not at
/// all (the declarations TypeScript gives `autoArrayType` or `autoType`,
/// whose assignment of `[]` makes an evolving array too; and more: those it
/// does not, of a `const` of no array or exported, are never asked about).
fn is_evolving_declaration(ast: &Ast, node: Node) -> bool {
    if node.kind(ast) != SyntaxKind::VariableDeclaration
        || node.name(ast).kind(ast) != SyntaxKind::Identifier
        || node.type_(ast).is_some()
    {
        return false;
    }
    let initializer = node.initializer(ast);
    initializer.is_nil()
        || is_empty_array_literal(ast, initializer)
        || is_null_or_undefined_expression(ast, initializer)
}

/// Whether `node`, through parentheses, is `null` or `undefined`
/// (`isNullOrUndefined`).
pub(super) fn is_null_or_undefined_expression(ast: &Ast, node: Node) -> bool {
    let node = skip_parentheses(ast, node);
    node.kind(ast) == SyntaxKind::NullKeyword
        || node.kind(ast) == SyntaxKind::Identifier && node.text(ast) == "undefined"
}
