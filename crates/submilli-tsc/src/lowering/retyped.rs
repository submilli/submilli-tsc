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
//! A check may find further such reads, so a program is checked at most
//! [`MAX_CHECKS`] times; the last answers the reads it finds by the rule
//! alone (its error, or a planned refusal). A program with no such read is
//! checked once.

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

use super::script::Lowerer;
use super::stored_reads::{is_storing_operator, skip_outer};
use crate::checker::ToldValues;
use crate::diagnostic::{Code, Diagnostic, Help, Related, Stc};
use crate::prelude::{ContextFlags, Node, SyntaxKind};
use crate::typescripts_errors::TypeScriptsErrors;

/// The checks of one program, at most: the first, and one for each round of
/// reads found where TypeScript infers a type from them. One more is enough
/// where the types the second check infers reach no further such read.
const MAX_CHECKS: usize = 4;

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
    /// The function the read is in, but for one of the top level.
    pub(super) function: Option<Span>,
    /// The read as a message names it.
    pub(super) quoted: String,
    /// The rule's error at the read, for a use at `T` of the read itself.
    pub(super) error: Diagnostic,
}

/// The reads a lowering finds that the next check types with `undefined`.
#[derive(Clone, Debug, Default)]
pub(crate) struct UndefinedReads {
    /// Those by which TypeScript infers a type.
    pub(super) typing: Vec<UndefinedRead>,
    /// The reads of the operands before one of them (the `G` of `id(G ??
    /// H)`), without whose `undefined` TypeScript takes the operator to give
    /// nothing of the read, or that operator
    /// ([`Lowerer::note_operands_before`]).
    operands: Vec<Node>,
}

impl UndefinedReads {
    /// Whether the program needs no other check.
    pub(super) fn is_empty(&self) -> bool {
        self.typing.is_empty()
    }

    /// Leaves out the reads in a function that holds one of `errors`, and
    /// those of the top level: whether it left some out, and not all.
    fn leave_out_functions_of(&mut self, errors: &[Diagnostic]) -> bool {
        let before = self.typing.len();
        // (By file and start, each with the end: a function holds an error
        // where the first that starts in it ends in it too.)
        let place_of = |span: &Span| (span.file, span.start);
        let mut errors: Vec<Span> = errors.iter().map(|error| error.span).collect();
        errors.sort_by_key(place_of);
        self.typing.retain(|read| {
            read.function.is_some_and(|function| {
                let first = errors.partition_point(|error| place_of(error) < place_of(&function));
                errors
                    .get(first)
                    .is_none_or(|error| error.file != function.file || function.end <= error.start)
            })
        });
        !self.typing.is_empty() && self.typing.len() < before
    }
}

/// The reads of a program that compiles by which TypeScript infers a type
/// through what holds them, where a missing value throws, or is read at `T`
/// in silence, as the program stands. Another check is tried with each typed
/// `T | undefined` ([`Trial`]).
#[derive(Clone, Debug, Default)]
pub(crate) struct TriedReads {
    /// Those a function's own local holds (`const v = G; id(v)`, I-1555).
    pub(super) held: UndefinedReads,
    /// Those stored where TypeScript types the place by its stores: in an
    /// array declared empty, or a member of an array in a variable of no type
    /// (`a.push(G); a[0] + 1`, I-1558).
    pub(super) stored: UndefinedReads,
}

impl TriedReads {
    pub(crate) fn is_empty(&self) -> bool {
        self.held.is_empty() && self.stored.is_empty()
    }
}

/// The checks tried of a program that compiles, with the reads that locals and
/// arrays hold ([`TriedReads`]) typed with `undefined`: the program is the one
/// of the first that gives no error. Where one gives an error, the reads of its
/// function stay as they were (a missing value throws where the local is read),
/// but where TypeScript finds a use at `T` of what an array declared empty holds:
/// that is the rule's error. One that changes what a package declares is not taken:
/// the declaration is TypeScript's.
///
/// Three at most: with every read; with those of arrays alone; and without those
/// that gave the errors, by function. Each may be followed by checks of its own,
/// as the first is ([`MAX_CHECKS`]).
pub(crate) struct Trial {
    tried: TriedReads,
    stage: Stage,
}

/// Which reads a trial is of.
enum Stage {
    All,
    /// Those of arrays, after a check of all that gave these errors.
    Stored(Vec<Diagnostic>),
    WithoutErrors,
}

/// What a tried check says of the program.
pub(crate) enum Verdict {
    /// The program is as the check has it.
    Taken,
    /// The program is refused, with these errors of the check.
    Refused(Vec<Diagnostic>),
    /// Another check is to be tried of the program as this one has it.
    TakenAndNext(Trial),
    /// Another check is to be tried of the program as it was.
    Next(Trial),
    /// The program stays as it was.
    AsItWas,
}

impl Trial {
    /// The first trial of the reads `tried`, which are some.
    pub(crate) fn new(tried: TriedReads) -> Self {
        let stage = if tried.held.is_empty() {
            Stage::Stored(Vec::new())
        } else {
            Stage::All
        };
        Self { tried, stage }
    }

    /// The checks of the program with this trial's reads, those before it
    /// being `retyping`.
    pub(crate) fn retyping(&self, retyping: &Retyping) -> Retyping {
        let mut tried = retyping.clone();
        if !matches!(self.stage, Stage::Stored(_)) {
            tried.add(self.tried.held.clone());
        }
        tried.add(self.tried.stored.clone());
        tried
    }

    /// What follows from the check of this trial's reads, with the
    /// diagnostics `reported`. `is_as_declared` is whether a package declares
    /// what it did.
    pub(crate) fn verdict(self, reported: Vec<Diagnostic>, is_as_declared: bool) -> Verdict {
        let Self { mut tried, stage } = self;
        let mut errors = reported;
        errors.retain(Diagnostic::is_error);
        match stage {
            Stage::All if errors.is_empty() && is_as_declared => Verdict::Taken,
            Stage::All if !tried.stored.is_empty() => {
                let stage = Stage::Stored(errors);
                Verdict::Next(Self { tried, stage })
            }
            Stage::All => match tried.held.leave_out_functions_of(&errors) {
                true => Verdict::Next(Self::without_errors(tried)),
                false => Verdict::AsItWas,
            },
            Stage::Stored(mut of_all) => {
                // (An element that is tested and read again is an error of the
                // profile only: TypeScript narrows it. The program stays as it
                // was.)
                if errors.iter().any(is_use_at_type) {
                    errors.retain(is_use_at_type);
                    return Verdict::Refused(errors);
                }
                let own: FxHashSet<(Span, Code)> = errors
                    .iter()
                    .map(|error| (error.span, error.code))
                    .collect();
                let is_taken = errors.is_empty() && is_as_declared;
                if errors.is_empty() && !is_as_declared {
                    // (Which of them a package's inferred declaration names is not
                    // looked for.)
                    tried.stored = UndefinedReads::default();
                } else {
                    tried.stored.leave_out_functions_of(&errors);
                }
                of_all.retain(|error| !own.contains(&(error.span, error.code)));
                let is_next = !tried.held.is_empty()
                    && (!is_taken || !of_all.is_empty())
                    && (of_all.is_empty() || tried.held.leave_out_functions_of(&of_all));
                match (is_taken, is_next) {
                    (true, true) => Verdict::TakenAndNext(Self::without_errors(tried)),
                    (false, true) => Verdict::Next(Self::without_errors(tried)),
                    (true, false) => Verdict::Taken,
                    (false, false) => Verdict::AsItWas,
                }
            }
            Stage::WithoutErrors if errors.is_empty() && is_as_declared => Verdict::Taken,
            Stage::WithoutErrors => Verdict::AsItWas,
        }
    }

    /// The last trial, of the reads `tried`.
    fn without_errors(tried: TriedReads) -> Self {
        let stage = Stage::WithoutErrors;
        Self { tried, stage }
    }
}

/// Whether `error` is the rule's, of a use at `T`.
fn is_use_at_type(error: &Diagnostic) -> bool {
    error.code == Code::Stc(Stc::StoredMissingRead)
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
        let typing = self.reads.typing.iter().map(|read| read.node);
        typing.chain(self.reads.operands.iter().copied()).collect()
    }

    /// Whether the check that ended may be followed by another.
    pub(crate) fn check_again(&self) -> CheckAgain {
        if self.checks < MAX_CHECKS {
            CheckAgain::Allowed
        } else {
            CheckAgain::Spent
        }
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
        self.reads.typing.extend(reads.typing);
        self.reads.operands.extend(reads.operands);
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
    /// not give), which no check types so, the operator itself is. Each left
    /// operand is walked once, whatever reads come after it.
    pub(super) fn note_operands_before(&mut self, reads: &mut UndefinedReads) {
        let ast = self.ast;
        let mut walked: FxHashSet<Node> = FxHashSet::default();
        for read in &reads.typing {
            let mut node = read.node;
            loop {
                let (child, parent) = super::stored_reads::outside_parentheses(ast, node);
                if !self.is_carried(child, parent) {
                    break;
                }
                if parent.kind(ast) == SyntaxKind::BinaryExpression
                    && matches!(
                        parent.operator_token(ast).kind(ast),
                        SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken
                    )
                    && walked.insert(parent)
                    && !self.note_missing_operand(parent.left(ast), &mut reads.operands)
                {
                    reads.operands.push(parent);
                }
                node = parent;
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
mod tests {
    use super::{CheckAgain, MAX_CHECKS, Retyping, UndefinedReads};

    /// A program is checked [`MAX_CHECKS`] times at most, whatever reads the
    /// last finds.
    #[test]
    fn a_program_is_checked_a_bounded_number_of_times() {
        let mut retyping = Retyping::default();
        let mut checks = 0;
        loop {
            retyping.keep_first_errors(&mut Vec::new());
            checks += 1;
            if retyping.check_again() == CheckAgain::Spent {
                break;
            }
            retyping.add(UndefinedReads::default());
        }
        assert_eq!(checks, MAX_CHECKS);
    }
}
