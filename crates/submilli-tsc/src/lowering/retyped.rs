//! A program checked again at the types of row `missing-read-storage`
//! (O-137; INT-147, D-1238).
//!
//! The rule (`stored_reads`) decides a read that may hold a stored missing
//! value where it is used. Where TypeScript infers the type of what uses it
//! from the read (`id(G)`, `[...[G]]`, `() => c`, a local TypeScript types
//! `never`), the use has no type of its own to decide by, and every later
//! use of the value follows the inferred one. So the lowering stops there
//! and gives the reads back ([`UndefinedRead`]); the program is checked
//! again by a new checker that types each `T | undefined` (the checker's
//! `hook_undefined_read`), and is lowered from that check, in which
//! TypeScript inferred every such type at the row's.
//!
//! TypeScript's own errors are the first check's, which types every read as
//! TypeScript does: each is reported as it is there, whatever a later check
//! makes of it ([`Retyping::keep_first_errors`]). An error of the profile's own
//! relations is the last check's. An error of a later check
//! that the first has not is a use at `T` of a value TypeScript inferred from
//! such a read (`id(G) + 1`): the rule's error, STC0041
//! ([`Retyping::name_errors`]).
//!
//! A check may find further such reads, so a program is checked again for
//! each round of them: [`CHECKS_OF_ANY_PROGRAM`] times whatever a check takes, and
//! further while the checks together take no more than one may (`Counter::ProgramWork`,
//! D-2114). The last answers the reads it finds by the rule alone (its error, or a
//! planned refusal). A program with no such read is checked once.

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
use submilli_front_end::Span;
use submilli_tsc_core::budget::{Budget, Counter, Spent};

use super::script::Lowerer;
use super::stored_reads::{is_storing_operator, skip_outer};
use crate::checker::ToldValues;
use crate::diagnostic::{Code, Diagnostic, Help, Related, Stc};
use crate::prelude::{ContextFlags, Node, SyntaxKind};
use crate::typescripts_errors::TypeScriptsErrors;

/// The checks that every program may have: the first, and one for each round of
/// reads found where TypeScript infers a type from them. One more is enough
/// where the types the second check infers reach no further such read; a chain of
/// locals, each typed by the one before it, takes one for each.
const CHECKS_OF_ANY_PROGRAM: usize = 4;

/// How many times the work that one check may take all the checks of a program
/// take before the last trial begins.
const ALLOWANCES_BEFORE_A_TRIAL: u64 = 4;

/// The checks of one program that are given what the one before told of the values
/// of `Object.assign` (`Checker::values_for_another_check`), at most: the
/// first tells what may be otherwise than it guessed, and each other leaves out
/// what its types show to be wrong.
const MAX_TELLINGS: usize = 4;

/// The locals TypeScript types by one another's initializers that are
/// followed to the read that types the first, at most: longer chains are the
/// rule's error, as a read at `T` is.
const MAX_TYPING_LOCALS: usize = 16;

/// The reads an error of a later check names, at most, and those before it
/// that are looked at for them.
const MAX_NAMED_READS: usize = 3;
const MAX_READS_LOOKED_AT: usize = 64;

/// A read the next check types with `undefined`.
#[derive(Clone, Debug)]
pub(crate) struct UndefinedRead {
    pub(super) node: Node,
    /// The read as a message names it.
    pub(super) quoted: String,
    /// The rule's error at the read, for a use at `T` of the read itself.
    pub(super) error: Diagnostic,
    /// The innermost operator that gives the read past its left operand
    /// ([`OperandsBefore`]).
    pub(super) operator: Option<Node>,
}

/// The operands before the right one of a `??` or a `||` that gives a stored
/// read (the `G` of `id(G ?? H)`), without whose `undefined` TypeScript takes
/// the operator to give nothing of the read
/// ([`Lowerer::note_operands_before`]).
#[derive(Clone, Debug, Default)]
pub(super) struct OperandsBefore {
    /// Their reads, or the operator itself.
    reads: Vec<Node>,
    /// The next such operator outwards.
    outer: Option<Node>,
}

/// The reads a lowering finds that the next check types with `undefined`.
#[derive(Clone, Debug, Default)]
pub(crate) struct UndefinedReads {
    /// Those by which TypeScript infers a type.
    pub(super) typing: Vec<UndefinedRead>,
    /// The operators that give one of them past a left operand.
    pub(super) operators: FxHashMap<Node, OperandsBefore>,
}

impl UndefinedReads {
    /// Whether the program needs no other check.
    pub(super) fn is_empty(&self) -> bool {
        self.typing.is_empty()
    }

    /// Adds the reads `others`, each with its operands.
    pub(super) fn extend(&mut self, others: UndefinedReads) {
        self.typing.extend(others.typing);
        for (operator, before) in others.operators {
            let known = self.operators.entry(operator).or_default();
            known.reads.extend(before.reads);
            known.outer = known.outer.or(before.outer);
        }
    }

    /// The reads and the operands before them: what a check types with
    /// `undefined`. Each operator is gone through once.
    fn nodes(&self) -> FxHashSet<Node> {
        let mut nodes: FxHashSet<Node> = self.typing.iter().map(|read| read.node).collect();
        let mut walked: FxHashSet<Node> = FxHashSet::default();
        for read in &self.typing {
            let mut next = read.operator;
            while let Some(operator) = next.filter(|operator| walked.insert(*operator)) {
                let before = self.operators.get(&operator);
                nodes.extend(before.into_iter().flat_map(|before| &before.reads));
                next = before.and_then(|before| before.outer);
            }
        }
        nodes
    }
}

/// Whether the program may be checked again for the reads a lowering finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckAgain {
    Allowed,
    /// The lowering decides every read itself.
    Spent,
}

/// What the checks of a program so far found.
#[derive(Clone, Default)]
pub(crate) struct Retyping {
    reads: UndefinedReads,
    checks: usize,
    /// The work of the checks that ended, those before a trial's among them.
    work: u64,
    /// Whether these are the checks of a trial (`trials`).
    is_trial: bool,
    /// TypeScript's diagnostics of the first check, which types every read
    /// as the pin does, and the place and code of each.
    first: Vec<Diagnostic>,
    first_places: FxHashSet<(Span, Code)>,
    /// What TypeScript's own check found, for the next check to tell which are
    /// none of its errors.
    asked: Option<Rc<TypeScriptsErrors>>,
    /// What the checks told of the values of `Object.assign`.
    pub(crate) told_values: ValueTellings,
}

/// What the checks of one program told of the values of `Object.assign`, for the
/// next.
#[derive(Clone, Default)]
pub(crate) struct ValueTellings {
    told: Option<ToldValues>,
    /// How many of the checks told something else than the one before.
    tellings: usize,
}

impl ValueTellings {
    /// What the check that begins is given.
    pub(crate) fn told(&self) -> Option<ToldValues> {
        self.told.clone()
    }

    /// The next check is given `told`; past [`MAX_TELLINGS`] nothing, so that it
    /// guesses as the first did and is followed by no other.
    pub(crate) fn tell(&mut self, told: ToldValues) {
        self.tellings = self.tellings.saturating_add(1);
        self.told = Some(if self.tellings <= MAX_TELLINGS {
            told
        } else {
            ToldValues::default()
        });
    }
}

impl Retyping {
    /// The reads the check that begins types with `undefined`.
    pub(crate) fn reads(&self) -> FxHashSet<Node> {
        self.reads.nodes()
    }

    /// Whether the check that ends, whose work `budget` holds, may be followed by
    /// another.
    pub(crate) fn check_again(&self, budget: &Budget) -> CheckAgain {
        if self.checks < CHECKS_OF_ANY_PROGRAM || self.work < budget.remaining(Counter::ProgramWork)
        {
            CheckAgain::Allowed
        } else {
            CheckAgain::Spent
        }
    }

    /// Gives the next check of the program the allowances `loaded`, and counts
    /// what the one that ended took of them.
    pub(crate) fn begin_check(&mut self, budget: &Budget, loaded: &Spent) {
        let spent = budget.spent(Counter::ProgramWork);
        budget.return_to(loaded);
        let taken = spent.saturating_sub(budget.spent(Counter::ProgramWork));
        self.work = self.work.saturating_add(taken);
    }

    /// Whether a trial may begin, with the allowances that `budget` holds.
    pub(crate) fn may_try(&self, budget: &Budget) -> bool {
        self.work / ALLOWANCES_BEFORE_A_TRIAL < budget.remaining(Counter::ProgramWork)
    }

    /// Counts the work of the checks of `trial`, which went on from these.
    pub(crate) fn count_trial(&mut self, trial: &Self) {
        self.work = trial.work;
    }

    /// A check ended with TypeScript's diagnostics `reported` (its own, each
    /// with its hints): those of the first check take the place of a later
    /// one's at the same place of the same code, and none of them is lost
    /// where the wider types of a later check leave it out (`let r = id(G);
    /// r = undefined`). An error of the profile's own relations at the type
    /// TypeScript gives a read (`const b: Map<string, number | undefined> = a` of
    /// an `a` that holds one) is lost where the read's own type satisfies them
    /// (I-1559).
    pub(crate) fn keep_first_errors(&mut self, reported: &mut Vec<Diagnostic>) {
        if self.checks == 0 {
            self.first.clone_from(reported);
            self.first_places = reported
                .iter()
                .map(|diagnostic| (diagnostic.span, diagnostic.code))
                .collect();
        } else {
            let later: FxHashSet<(Span, Code)> = reported
                .iter()
                .map(|diagnostic| (diagnostic.span, diagnostic.code))
                .collect();
            let mut first = self.first.clone();
            first.retain(|diagnostic| {
                diagnostic.rule.is_none() || later.contains(&(diagnostic.span, diagnostic.code))
            });
            reported.retain(|diagnostic| {
                !self
                    .first_places
                    .contains(&(diagnostic.span, diagnostic.code))
            });
            let added = std::mem::replace(reported, first);
            reported.extend(added);
        }
        self.checks = self.checks.saturating_add(1);
    }

    /// The next check adds those of `errors` that are none of its own.
    pub(crate) fn ask_beside(&mut self, errors: TypeScriptsErrors) {
        self.asked = Some(Rc::new(errors));
    }

    /// What the check that ended is asked for, once.
    pub(crate) fn take_asked(&mut self) -> Option<Rc<TypeScriptsErrors>> {
        self.asked.take()
    }

    /// The errors of the check that ended, `reported`, and those that it keeps
    /// of the first ([`Self::keep_first_errors`]), which it may not have.
    pub(crate) fn known_errors<'e>(&'e self, reported: &'e [Diagnostic]) -> Vec<&'e Diagnostic> {
        let kept = self.first.iter().filter(|error| error.rule.is_none());
        reported.iter().chain(kept).collect()
    }

    /// Adds `errors`, TypeScript's too, to those of the first check, each at
    /// its place.
    pub(crate) fn add_first_errors(&mut self, mut errors: Vec<Diagnostic>) {
        let place_of = |error: &Diagnostic| (error.span.file, error.span.start);
        self.first_places
            .extend(errors.iter().map(|error| (error.span, error.code)));
        errors.sort_by_key(place_of);
        let mut errors = errors.into_iter().peekable();
        for other in std::mem::take(&mut self.first) {
            while let Some(error) = errors.next_if(|error| place_of(error) < place_of(&other)) {
                self.first.push(error);
            }
            self.first.push(other);
        }
        self.first.extend(errors);
    }

    /// TypeScript's diagnostics of the first check, once it ended.
    pub(crate) fn first_errors(&self) -> &[Diagnostic] {
        &self.first
    }

    /// The next check types the reads `reads` with `undefined` too.
    pub(crate) fn add(&mut self, reads: UndefinedReads) {
        self.reads.extend(reads);
    }

    /// The checks that go on from these with `reads` typed so too, as a trial.
    pub(crate) fn trying(&self, reads: UndefinedReads) -> Self {
        let mut trial = Self {
            is_trial: true,
            ..self.clone()
        };
        trial.add(reads);
        trial
    }

    pub(crate) fn is_trial(&self) -> bool {
        self.is_trial
    }

    /// Makes each of TypeScript's errors in `diagnostics` that the first
    /// check has not the rule's: at one of the reads the rule's error there,
    /// elsewhere one that names the reads the type may come from and keeps
    /// TypeScript's message and hints.
    pub(crate) fn name_errors(&self, diagnostics: &mut Vec<Diagnostic>) {
        if self.reads.is_empty() {
            return;
        }
        let place_of = |span: &Span| (span.file, span.start, span.end);
        let mut reads: Vec<&UndefinedRead> = self.reads.typing.iter().collect();
        reads.sort_by_key(|read| place_of(&read.error.span));
        reads.dedup_by_key(|read| read.error.span);
        let names: FxHashSet<&str> = reads.iter().map(|read| read.quoted.as_str()).collect();
        let mut at_reads: FxHashSet<Span> = FxHashSet::default();
        diagnostics.retain_mut(|diagnostic| {
            if diagnostic.code.ts().is_none()
                || !diagnostic.is_error()
                || self
                    .first_places
                    .contains(&(diagnostic.span, diagnostic.code))
            {
                return true;
            }
            let place = place_of(&diagnostic.span);
            // (The reads up to the error's place, and those after it.)
            let after = reads.partition_point(|read| place_of(&read.error.span) <= place);
            let (before, after) = reads.split_at_checked(after).unwrap_or((&reads, &[]));
            if let Some(read) = before
                .last()
                .filter(|read| read.error.span == diagnostic.span)
            {
                // (Two errors of the check at one read are one use of it.)
                *diagnostic = read.error.clone();
                return at_reads.insert(diagnostic.span);
            }
            // (Which of them the type comes from is TypeScript's inference:
            // where they are of several names, the message says one of them.)
            let mut named: Vec<&UndefinedRead> = Vec::new();
            for read in before.iter().rev().chain(after).take(MAX_READS_LOOKED_AT) {
                if named.len() < MAX_NAMED_READS
                    && named.iter().all(|other| other.quoted != read.quoted)
                {
                    named.push(read);
                }
            }
            name_error(diagnostic, &named, names.len());
            true
        });
    }
}

/// Makes TypeScript's error `diagnostic`, at none of the reads itself, the
/// rule's, whose type comes from a read of one of `names` names, some of
/// them those of `reads`.
fn name_error(diagnostic: &mut Diagnostic, reads: &[&UndefinedRead], names: usize) {
    let quoted: Vec<&str> = reads.iter().map(|read| read.quoted.as_str()).collect();
    let (place, repair) = match quoted.as_slice() {
        [one] if names == 1 => ((*one).to_string(), format!("{one} where it is read")),
        some => {
            let more = match names.saturating_sub(some.len()) {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            (
                format!("one of {}{more}", some.join(", ")),
                "the read it comes from".to_string(),
            )
        }
    };
    diagnostic.message = format!(
        "{place} may hold the missing value of a read stored into it, and TypeScript infers the type here with its `undefined`: {}",
        diagnostic.message
    );
    diagnostic.code = Code::Stc(Stc::StoredMissingRead);
    diagnostic.rule = Stc::StoredMissingRead.row();
    diagnostic.help.push(Help::Note {
        text: format!(
            "check the value here, or {repair} (`?? …`, or `!== undefined` first), or store a value that is always there"
        ),
    });
    for read in reads {
        let read_here = Related {
            span: read.error.span,
            message: format!("{} is read here", read.quoted),
        };
        for related in std::iter::once(&read_here).chain(&read.error.related) {
            if !diagnostic.related.contains(related) {
                diagnostic.related.push(related.clone());
            }
        }
    }
}

impl<'a> Lowerer<'_, 'a> {
    /// Notes, for each read of `reads` that is the right operand of a `??` or
    /// a `||`, or in one, the stored reads of the left operand. TypeScript
    /// types `G ?? H` as `G` alone where the type of `G` has no `undefined`, so
    /// `H`'s would be lost where `G` is missing too: the next check types both
    /// with it. Where the left operand may be missing by any other value (an
    /// element's read, a local that holds a read, a text `JSON.stringify` does
    /// not give), which no check types so, the operator itself is. Each operator
    /// is walked once, whatever reads come after it: past one that is known, so
    /// are those outside it.
    pub(super) fn note_operands_before(&mut self, reads: &mut UndefinedReads) {
        let ast = self.ast;
        let UndefinedReads { typing, operators } = reads;
        for read in typing {
            let mut node = read.node;
            // (The operator within the one looked for.)
            let mut inner: Option<Node> = None;
            loop {
                let (child, parent) = super::stored_reads::outside_parentheses(ast, node);
                if !self.is_carried(child, parent) {
                    break;
                }
                node = parent;
                if parent.kind(ast) != SyntaxKind::BinaryExpression
                    || !matches!(
                        parent.operator_token(ast).kind(ast),
                        SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken
                    )
                {
                    continue;
                }
                match inner.replace(parent) {
                    Some(within) => operators.entry(within).or_default().outer = Some(parent),
                    None => read.operator = Some(parent),
                }
                if operators.contains_key(&parent) {
                    break;
                }
                let mut before = OperandsBefore::default();
                if !self.note_missing_operand(parent.left(ast), &mut before.reads) {
                    before.reads.push(parent);
                }
                operators.insert(parent, before);
            }
        }
    }

    /// Notes in `operands` the stored reads among the values the operand
    /// `operand` may be ([`Self::note_operands_before`]), and whether the next
    /// check types every value by which it may be missing.
    fn note_missing_operand(&mut self, operand: Node, operands: &mut Vec<Node>) -> bool {
        let ast = self.ast;
        let mut is_typed = true;
        let mut pending = vec![operand];
        while let Some(node) = pending.pop() {
            let node = super::expressions::skip_parentheses(ast, node);
            // (What a chain's last `?.` tests, whose missing value is the
            // chain's: a chain in turn, or a value.)
            let mut step = node;
            while crate::ast::is_optional_chain(ast, step) {
                let next = step.expression(ast);
                if step.question_dot_token(ast).is_some() {
                    pending.push(next);
                    break;
                }
                step = next;
            }
            match node.kind(ast) {
                SyntaxKind::ConditionalExpression => {
                    pending.extend([node.when_true(ast), node.when_false(ast)]);
                }
                SyntaxKind::SatisfiesExpression => pending.push(node.expression(ast)),
                SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                    SyntaxKind::CommaToken => pending.push(node.right(ast)),
                    SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::AmpersandAmpersandToken => {
                        pending.extend([node.left(ast), node.right(ast)]);
                    }
                    // (An assignment's value is of its right operand's type,
                    // whichever read it comes from.)
                    _ => is_typed &= !self.may_hold_missing_read(node),
                },
                _ if self.stored_reads.checked.contains(&node) => {
                    operands.push(node);
                }
                // (A chain's own read, whose `?.`s are noted above.)
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    is_typed &= !self.read_may_miss(node);
                }
                _ if crate::ast::is_optional_chain(ast, node) => {}
                // (A cast of one is checked at a type with no `undefined`.)
                _ => is_typed &= !self.may_hold_missing_read(node),
            }
        }
        is_typed
    }

    /// Whether TypeScript infers the type of what the value of the read
    /// `read` goes into from the read: an unannotated variable, parameter,
    /// property or pattern's default; a literal not held at a type of its
    /// place, or one that goes into such a place itself; an argument by
    /// which TypeScript infers a call's type arguments, or the parameters of
    /// a function called where it is written; a result of a function of no
    /// written result type; a class's property typed by its constructor; a
    /// constant's `as const`. Each step is one node up: as deep as the source
    /// nests.
    pub(super) fn is_typed_by_read(&mut self, read: Node) -> bool {
        let ast = self.ast;
        let mut node = read;
        loop {
            let (child, parent) = self.value_use(node);
            let literal = match parent.kind(ast) {
                SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration => {
                    // (A pattern takes the value apart: a use at `T`.)
                    return parent.initializer(ast) == child
                        && !parent.type_(ast).is_some()
                        && !crate::ast::is_binding_pattern(ast, parent.name(ast));
                }
                SyntaxKind::BindingElement => {
                    return parent.initializer(ast) == child
                        && !crate::ast::is_binding_pattern(ast, parent.name(ast));
                }
                SyntaxKind::ExportAssignment => return true,
                SyntaxKind::ReturnStatement => {
                    let function = crate::ast::get_containing_function(ast, parent);
                    return function.is_some() && !function.type_(ast).is_some();
                }
                SyntaxKind::ArrowFunction => {
                    return parent.body(ast) == child && !parent.type_(ast).is_some();
                }
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    return parent.expression(ast) != child && self.infers_type_arguments(parent);
                }
                SyntaxKind::TemplateSpan => {
                    let tagged = parent.parent(ast).parent(ast);
                    return tagged.kind(ast) == SyntaxKind::TaggedTemplateExpression
                        && self.infers_type_arguments(tagged);
                }
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                    if super::covering::is_const_assertion(ast, parent) =>
                {
                    node = parent;
                    continue;
                }
                SyntaxKind::BinaryExpression => {
                    return parent.right(ast) == child
                        && is_storing_operator(ast, parent)
                        && self.is_typed_by_its_stores(parent.left(ast));
                }
                // A shorthand member's default in a pattern, by which
                // TypeScript types what the pattern stores (I-730).
                SyntaxKind::ShorthandPropertyAssignment
                    if parent.object_assignment_initializer(ast) == child =>
                {
                    return true;
                }
                SyntaxKind::PropertyAssignment if parent.initializer(ast) == child => {
                    parent.parent(ast)
                }
                SyntaxKind::ShorthandPropertyAssignment | SyntaxKind::SpreadAssignment => {
                    parent.parent(ast)
                }
                SyntaxKind::ArrayLiteralExpression => parent,
                _ => return false,
            };
            // (A member of no contextual type is its value's, `[G]` at an
            // `unknown` parameter.)
            self.checker.begin_query();
            if self
                .checker
                .get_contextual_type(child, ContextFlags::NONE)
                .is_nil()
                || !self.literal_held_as_contextual(literal)
            {
                return true;
            }
            node = literal;
        }
    }

    /// The initializer by which TypeScript types the local of no written
    /// type that the read `read` is assigned to (`let r = G; r = G`), where
    /// it is.
    pub(super) fn local_typed_by_initializer(&mut self, read: Node) -> Option<Node> {
        let ast = self.ast;
        let (child, parent) = self.value_use(read);
        let (_, declaration, assigned) = self.stored_local(child, parent)?;
        let initializer = typing_initializer(ast, declaration)?;
        assigned.then_some(initializer)
    }

    /// The stored read by which TypeScript types a local of the initializer
    /// `initializer`, itself or through the locals it reads, and the store
    /// that reaches it. (Held by a local, it is decided where the local is
    /// read, so the local's own type has no `undefined`.)
    pub(super) fn read_typing_local(&mut self, initializer: Node) -> Option<(Node, Node)> {
        let ast = self.ast;
        let mut value = initializer;
        for _ in 0..MAX_TYPING_LOCALS {
            let (found, declarations) = self.missing_sources(value);
            if let Some(found) = found
                && let Some(store) = self.stored_reads.reached_by.get(&found)
            {
                return Some((found, *store));
            }
            let declaration = found
                .and_then(|found| self.local_declaration(found))
                .or_else(|| declarations.first().copied())?;
            value = typing_initializer(ast, declaration)?;
        }
        None
    }

    /// Whether the assignment's target `target` is a class's property of no
    /// written type and no initializer, which TypeScript types by the
    /// constructor's assignments.
    fn is_typed_by_its_stores(&mut self, target: Node) -> bool {
        let ast = self.ast;
        let target = skip_outer(ast, target);
        let Some(symbol) = self
            .checker
            .typed_facts()
            .expression(target)
            .and_then(|facts| facts.symbol)
        else {
            return false;
        };
        let declaration = self.checker.sym(symbol).value_declaration;
        !declaration.is_nil()
            && declaration.kind(ast) == SyntaxKind::PropertyDeclaration
            && !declaration.type_(ast).is_some()
            && !declaration.initializer(ast).is_some()
    }

    /// Whether TypeScript inferred the type arguments of the call `call`
    /// (or `new`, or tagged template), or the types of the parameters of the
    /// function it writes and calls, from its arguments. (An argument of a
    /// parameter that names none of them is one the next check reports.)
    fn infers_type_arguments(&mut self, call: Node) -> bool {
        let ast = self.ast;
        if call.kind(ast) == SyntaxKind::CallExpression {
            // `((x) => x)(G)`: TypeScript types `x` by its argument.
            let called = skip_outer(ast, call.expression(ast));
            if matches!(
                called.kind(ast),
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
            ) && called
                .parameters(ast)
                .iter()
                .any(|parameter| !parameter.type_(ast).is_some())
            {
                return true;
            }
        }
        if !call.type_arguments(ast).is_empty() {
            return false;
        }
        let Some(resolved) = self
            .checker
            .typed_facts()
            .expression(call)
            .and_then(|facts| facts.signature)
        else {
            return false;
        };
        let target = self.checker.sig(resolved).target;
        let declared = if target.is_nil() { resolved } else { target };
        !self.checker.sig(declared).type_parameters.is_empty()
    }
}

/// The initializer by which TypeScript types the variable that `declaration`
/// declares, where it has no written type.
fn typing_initializer(ast: &crate::ast::Ast, declaration: Node) -> Option<Node> {
    if declaration.kind(ast) != SyntaxKind::VariableDeclaration || declaration.type_(ast).is_some()
    {
        return None;
    }
    let initializer = declaration.initializer(ast);
    initializer.is_some().then_some(initializer)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
mod tests {
    use submilli_tsc_core::budget::{Budget, Counter, Limits};

    use super::{CHECKS_OF_ANY_PROGRAM, CheckAgain, Retyping};

    /// The checks of a program of which each takes `work` of the allowance 100, and
    /// whether a trial may begin after them.
    fn checks_of(work: u64) -> (usize, bool) {
        let limits = Limits::PRODUCT.with_counter(Counter::ProgramWork, 100);
        let budget = Budget::with_limits(limits);
        let loaded = budget.spent_so_far();
        let mut retyping = Retyping::default();
        let mut checks = 0;
        loop {
            budget.charge(Counter::ProgramWork, work).unwrap();
            retyping.keep_first_errors(&mut Vec::new());
            checks += 1;
            let again = retyping.check_again(&budget);
            retyping.begin_check(&budget, &loaded);
            if again == CheckAgain::Spent {
                return (checks, retyping.may_try(&budget));
            }
        }
    }

    /// A program is checked [`CHECKS_OF_ANY_PROGRAM`] times whatever a check takes,
    /// and further only while its checks take no more together than one may.
    #[test]
    fn a_program_is_checked_again_within_the_work_of_one_check() {
        assert_eq!(checks_of(100), (CHECKS_OF_ANY_PROGRAM, false));
        assert_eq!(checks_of(99), (CHECKS_OF_ANY_PROGRAM, true));
        assert_eq!(checks_of(26), (CHECKS_OF_ANY_PROGRAM, true));
        assert_eq!(checks_of(10), (10, true));
        assert_eq!(checks_of(1), (100, true));
    }
}
