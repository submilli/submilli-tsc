//! The reads of an evolving variable (one TypeScript types by its
//! assignments, [`value_decided`](super::covering)) that are of no part of
//! what a refused shape was assigned to it elsewhere (INT-116, D-1492): the
//! covering walk marks a declaration by all it is given, and a read is of
//! what reaches it alone.
//!
//! The check's own type of the read tells it where that type holds no
//! `any`. A read of an `any` tells nothing (the `any` an error made absorbs
//! what else reaches it), so its assignments are looked for back over the
//! flow graph, the walks of one variable sharing their answers
//! ([`FlowWalks`]).
//!
//! What it does not own: which reads a mark reaches, and what they cover
//! ([`covering`](super::covering)).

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

use crate::ast::Ast;
use crate::ast::{
    get_assignment_target, is_function_expression_or_arrow_function,
    is_object_literal_or_class_expression_method_or_accessor, skip_parentheses,
};
use crate::flow_walks::{At, FlowWalks, Visit};
use crate::prelude::{Checker, FlowFlags, Node, SyntaxKind, TypeFlags, TypeId};
use rustc_hash::{FxHashMap, FxHashSet};

use super::built_types::holds_refused_shape;
use super::covering::{branches, evolving_declaration, holds_any};

/// The flow nodes and the values that the walks of one program ask at most:
/// each variable's may pass the whole graph, and each name of a pattern asks
/// the whole of its source. A read past them is taken to be of all that its
/// variable is given.
const STEPS: usize = 1_000_000;

/// The evolving reads the covering walk met.
#[derive(Default)]
pub(super) struct EvolvingReads(Vec<(Node, Node)>);

impl EvolvingReads {
    /// Notes `node`, where it reads an evolving variable.
    pub(super) fn note(&mut self, ast: &Ast, checker: &Checker<'_>, node: Node) {
        self.0.extend(
            evolving_declaration(ast, checker, node).map(|declaration| (node, declaration)),
        );
    }

    /// The reads where nothing that reaches them is of a shape refused for
    /// itself: before the assignment of one (`undefined`), past another over
    /// it, or in a function TypeScript does not follow the assignments into
    /// (`unknown`, row `evolving-variable-fallback`; a closure made past the
    /// last of them is followed). They are asked in the source's order, for
    /// one may be of what another variable's before it was found of.
    pub(super) fn unreached(mut self, ast: &Ast, checker: &mut Checker<'_>) -> FxHashSet<Node> {
        self.0.sort_by_key(|(node, _)| node.pos(ast));
        let mut asked = Asked {
            // (The visits ask the checker no flow query.)
            walks: FlowWalks::new(0),
            known: Known {
                steps: STEPS,
                told: FxHashMap::default(),
                unreached: FxHashSet::default(),
            },
        };
        for read in self.0 {
            if !asked.is_reached(ast, checker, read) {
                asked.known.unreached.insert(read.0);
            }
        }
        asked.known.unreached
    }
}

/// What [`EvolvingReads::unreached`] knows of the reads it asked.
struct Asked {
    /// The flow walks back from them, by the variable.
    walks: FlowWalks<Node>,
    known: Known,
}

/// What the visits of those walks share.
struct Known {
    /// The flow nodes and values they may still ask.
    steps: usize,
    /// What each type asked tells ([`holds_refused_part`]).
    told: FxHashMap<TypeId, Option<bool>>,
    /// The reads that nothing refused for itself reaches.
    unreached: FxHashSet<Node>,
}

impl Known {
    /// Counts a step, unless none is left.
    fn step(&mut self) -> Option<()> {
        self.steps = self.steps.checked_sub(1)?;
        Some(())
    }

    /// [`holds_refused_part`], asked once per type.
    fn told(&mut self, checker: &mut Checker<'_>, ty: TypeId) -> Option<bool> {
        *self
            .told
            .entry(ty)
            .or_insert_with(|| holds_refused_part(checker, ty))
    }
}

impl Asked {
    /// Whether the read `node` of the evolving variable `declaration` may be
    /// of a part refused for itself.
    fn is_reached(
        &mut self,
        ast: &Ast,
        checker: &mut Checker<'_>,
        (node, declaration): (Node, Node),
    ) -> bool {
        let Some(ty) = type_of(checker, node) else {
            return true;
        };
        if let Some(told) = self.known.told(checker, ty) {
            return told;
        }
        // (A `for…of` head's name is recorded as a read of what it was given
        // before the loop.)
        let assignment = get_assignment_target(ast, node);
        if assignment.is_some()
            && assignment.kind(ast) == SyntaxKind::ForOfStatement
            && let Some(source) = source_of(ast, assignment)
        {
            return given((ast, checker), &mut self.known, declaration, source) == Visit::Found;
        }
        let start = followed_from(ast, checker, node, declaration).flow_node(ast);
        let known = &mut self.known;
        start.is_nil()
            || self
                .walks
                .reaches(ast, start, Some(declaration), &mut |_, at| {
                    visit((ast, checker), known, declaration, at)
                })
    }
}

fn type_of(checker: &Checker<'_>, node: Node) -> Option<TypeId> {
    checker.typed_facts().expression(node).map(|facts| facts.ty)
}

/// Whether a part of `ty` is refused for itself, where `ty` tells: one that
/// holds an `any` and no such part tells nothing, for the `any` absorbs what
/// it is joined with.
fn holds_refused_part(checker: &mut Checker<'_>, ty: TypeId) -> Option<bool> {
    if holds_refused_shape(checker, ty) != Some(false) {
        return Some(true);
    }
    (holds_any(checker, ty) == Some(false)).then_some(false)
}

/// Where the check follows the read `node` of the variable `declaration`
/// back from (`checkIdentifier`'s flow container): past the last assignment
/// of the variable, the outermost of the closures and methods around it that
/// the variable is declared outside of; else the read, whose own closure's
/// assignments alone it follows.
fn followed_from(ast: &Ast, checker: &mut Checker<'_>, node: Node, declaration: Node) -> Node {
    let Some((Some(symbol), declared)) = checker
        .typed_facts()
        .expression(node)
        .map(|facts| (facts.symbol, facts.declared))
    else {
        return node;
    };
    let symbol = checker.get_export_symbol_of_value_symbol_if_exported(symbol);
    let past = checker.is_constant_variable(symbol) && declared != Some(checker.auto_array_type)
        || checker.is_parameter_or_mutable_local_variable(symbol)
            && checker.is_past_last_assignment(symbol, node);
    let mut from = node;
    if past {
        let declared_in = checker.get_control_flow_container(declaration);
        let mut container = checker.get_control_flow_container(node);
        while container != declared_in
            && (is_function_expression_or_arrow_function(ast, container)
                || is_object_literal_or_class_expression_method_or_accessor(ast, container))
        {
            from = container;
            container = checker.get_control_flow_container(container);
        }
    }
    from
}

/// What the walk back from a read of `declaration` does at a node: it ends
/// at an assignment of the variable, found where what it gives may be of a
/// part refused for itself.
fn visit(
    (ast, checker): (&Ast, &mut Checker<'_>),
    known: &mut Known,
    declaration: Node,
    at: At<'_>,
) -> Visit {
    if known.step().is_none() {
        return Visit::Found;
    }
    let target = at.data.node;
    if at.data.flags.intersects(FlowFlags::ARRAY_MUTATION) && target.is_some() {
        // (An evolving array holds what it is given, and what it was before.)
        let (array, values) = array_operation(ast, target);
        let is_given = array.is_some_and(|array| {
            evolving_declaration(ast, checker, skip_parentheses(ast, array)) == Some(declaration)
        }) && values
            .into_iter()
            .any(|value| given((ast, checker), known, declaration, value) == Visit::Found);
        return if is_given { Visit::Found } else { Visit::Past };
    }
    if !at.data.flags.intersects(FlowFlags::ASSIGNMENT) || target.is_nil() {
        return Visit::Past;
    }
    if target == declaration {
        // (`null`, `undefined` or `[]`.)
        return Visit::Stop;
    }
    let target = skip_parentheses(ast, target);
    if target.kind(ast) != SyntaxKind::Identifier
        || evolving_declaration(ast, checker, target) != Some(declaration)
    {
        return Visit::Past;
    }
    let assignment = get_assignment_target(ast, target);
    if assignment.is_nil() {
        return Visit::Found;
    }
    // (A `for…in` head's is a string, an update's a number.)
    let Some(source) = source_of(ast, assignment) else {
        return Visit::Stop;
    };
    // (A name in a pattern is of what the literal writes for it alone.)
    let source = if assignment.kind(ast) == SyntaxKind::BinaryExpression {
        super::value_sources::taken_of_assignment(ast, checker, assignment, target)
    } else {
        source
    };
    let given = given((ast, checker), known, declaration, source);
    if assignment.kind(ast) != SyntaxKind::BinaryExpression {
        return given;
    }
    // (A logical assignment's variable keeps what it was given before too.)
    match assignment.operator_token(ast).kind(ast) {
        SyntaxKind::EqualsToken => given,
        SyntaxKind::AmpersandAmpersandEqualsToken
        | SyntaxKind::BarBarEqualsToken
        | SyntaxKind::QuestionQuestionEqualsToken
            if given != Visit::Found =>
        {
            Visit::Past
        }
        SyntaxKind::AmpersandAmpersandEqualsToken
        | SyntaxKind::BarBarEqualsToken
        | SyntaxKind::QuestionQuestionEqualsToken => Visit::Found,
        // (An arithmetic one's is a number, a bigint or a string.)
        _ => Visit::Stop,
    }
}

/// The array that the operation `node` of the flow graph (a `push` or an
/// `unshift`, an element's assignment) changes, and the values it gives it.
fn array_operation(ast: &Ast, node: Node) -> (Option<Node>, Vec<Node>) {
    match node.kind(ast) {
        SyntaxKind::CallExpression => (
            Some(node.expression(ast).expression(ast)),
            node.arguments(ast).iter().collect(),
        ),
        SyntaxKind::BinaryExpression => {
            (Some(node.left(ast).expression(ast)), vec![node.right(ast)])
        }
        _ => (None, Vec::new()),
    }
}

/// The value that the pattern, the `for…of` head or the assignment
/// `assignment` gives its targets or takes apart for them, if it is one's.
fn source_of(ast: &Ast, assignment: Node) -> Option<Node> {
    match assignment.kind(ast) {
        SyntaxKind::BinaryExpression => Some(assignment.right(ast)),
        SyntaxKind::ForOfStatement => Some(assignment.expression(ast)),
        _ => None,
    }
}

/// What the walk of `declaration` does where it is given `value`: a value
/// whose type tells ([`holds_refused_part`]) is asked by it, another by its
/// branches, for the `any` of one absorbs the other's part. Of these, the
/// variable's own value is what it was given before; another evolving
/// variable's, as its read was found ([`Known::unreached`]); an `any`, the error's
/// that made it.
fn given(
    (ast, checker): (&Ast, &mut Checker<'_>),
    known: &mut Known,
    declaration: Node,
    value: Node,
) -> Visit {
    let mut before = false;
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        if known.step().is_none() {
            return Visit::Found;
        }
        let Some(ty) = type_of(checker, skip_parentheses(ast, value)) else {
            return Visit::Found;
        };
        match known.told(checker, ty) {
            Some(true) => return Visit::Found,
            Some(false) => continue,
            None => {}
        }
        let of = match value.kind(ast) {
            // (Of an object literal, its members' values.)
            SyntaxKind::ObjectLiteralExpression => value
                .properties(ast)
                .iter()
                .filter(|property| property.kind(ast) == SyntaxKind::PropertyAssignment)
                .map(|property| property.initializer(ast))
                .collect(),
            _ => branches(ast, checker, value),
        };
        if !of.is_empty() {
            pending.extend(of);
            continue;
        }
        let read = evolving_declaration(ast, checker, value);
        if read == Some(declaration) {
            before = true;
        } else if read.is_some() {
            if !known.unreached.contains(&value) {
                return Visit::Found;
            }
        } else if !checker.ty(ty).flags.intersects(TypeFlags::ANY) {
            // (An `any` deeper in it may be its own, a `Map`'s.)
            return Visit::Found;
        }
    }
    if before { Visit::Past } else { Visit::Stop }
}
