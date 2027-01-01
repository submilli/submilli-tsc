//! Row `computed-key-over-member` (the operator's O-993; PRF-397, D-2040), a
//! rule of the layer after the check (D-231), which only adds its errors
//! (STC0677) in `submilli` mode: a member of a computed name of no literal
//! type, written over one that the object literal has by then.
//!
//! TypeScript types `{ ...s, [field]: value }` with the members of `s` as
//! they were and an index signature of `value`'s type beside them, though
//! the write may be of any of them: of an `s: { name?: string }` and a
//! `field: string`, a `value: number` leaves a number at `name: string`.
//! Each such write is an error where a member written before it, by a spread
//! or by the literal itself, has a type that the value is not of. Not one:
//!
//! - a member that the key cannot name ([`names`]): of a literal type, a
//!   template's, a number's, or of a text whose start or end is written; nor
//!   one that a test of the key leaves out there (`if (k === "id") return;`,
//!   [`Rules::is_ruled_out`]);
//! - a member that the literal surely writes again after it
//!   ([`writes`]), a spread that it copies being a part of it where it is a
//!   literal too (`...(c ? { [k]: v } : {})`);
//! - one whose type, in the place that the literal goes to, takes the value
//!   ([`places`]): `const r: Record<string, unknown> = { id: 1, [k]: v }`.
//!
//! What it does not own: a key of a union of literal types (`"a" | "b"`, row
//! `computed-key-of-a-union`), a member of a generic value that its bound
//! types wider, or does not list (row `generic-member-overwrite`), a spread of a value with an index signature
//! over a member (row `record-spread-over-member`), a member that follows
//! the computed name and may not be there (row
//! `computed-key-under-optional`), and `Object.assign` (`copy_rules`).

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

mod names;
mod places;
mod reports;
mod runs;
mod writes;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, skip_parentheses};
use crate::copy_rules::type_as_given_to;
use crate::diagnostic::Diagnostic;
use crate::flow_walks::{is_settled, left_by_the_walk};
use crate::prelude::{Checker, Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
use crate::span_sets::Inners;
use crate::type_parts::{recorded_type, union_members};
use names::KindsOfTypes;
use places::Place;
use runs::Run;
use writes::{Key, Member, Step, Writes};

/// The work that the rule does for a program before it keeps TypeScript's
/// answer: a literal of many members and many computed names asks one of each
/// other.
const MOST_WORK: usize = 40_000_000;
/// The work that it does for a literal, so that one of them does not take what
/// the others need.
const MOST_WORK_OF_A_LITERAL: usize = 4_000_000;
/// The work of relating a value's type to a member's.
const RELATION: usize = 100;
/// The work of typing a value again, for each character it is written with.
const TYPING: usize = 20;

/// The STC0677 errors of the caller's sources, in the caller's order and by
/// position in each; none at a member the pin reports an error within
/// (`pin_errors`).
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    let mut rules = Rules {
        checker,
        ast,
        taken: FxHashMap::default(),
        given: FxHashMap::default(),
        types: KindsOfTypes::default(),
        left: MOST_WORK,
        left_of_the_literal: 0,
    };
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found = Vec::new();
        // The literals that a spread of another copies: a part of it.
        let mut copied = FxHashSet::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if node.kind(ast) == SyntaxKind::ObjectLiteralExpression && !copied.contains(&node) {
                rules.literal(node, &mut copied, &mut found);
            }
        }
        let mut placed = Vec::new();
        for finding in found {
            let property = finding.name.parent(ast);
            let start = get_token_pos_of_node(ast, property, root, false);
            if !pin_errors.any_within(files.span(root, start, property.end(ast))?) {
                let start = get_token_pos_of_node(ast, finding.name, root, false);
                let span = files.span(root, start, finding.name.end(ast))?;
                placed.push((span, finding));
            }
        }
        placed.sort_by_key(|(span, _)| *span);
        for (span, finding) in placed {
            diagnostics.push(rules.diagnostic(files, root, span, &finding)?);
        }
    }
    Ok(diagnostics)
}

/// A computed name that may write a member its value is not of.
struct Finding {
    /// The computed name.
    name: Node,
    /// The value's type.
    value: TypeId,
    /// Whether the key is a number.
    is_a_number: bool,
    member: Member,
    /// The member as the literal's type has it.
    declared: SymbolId,
    /// The type that it is read at, which the value is not of.
    expected: TypeId,
}

/// A member that a value is not of.
#[derive(Clone, Copy)]
struct Untaken {
    declared: SymbolId,
    expected: TypeId,
}

/// Whether a member takes the value that a key writes.
enum Answer {
    /// It takes each value of its type, by each key of its names.
    Takes,
    /// It takes this one: by what gives it, by where the key is, or by what a
    /// test left of the key.
    TakesThis,
    Not(Untaken),
}

/// A computed name as the members written before it are asked of it.
struct Asking<'w> {
    key: &'w Key,
    before: &'w [(usize, Member)],
    /// What the tests before it leave of the names of `before`, once asked for.
    left: Option<Left>,
}

/// What the tests of a key leave of some names.
struct Left {
    /// Any name, as the key was given a value of no known name.
    any: bool,
    /// The literal types of the names.
    names: FxHashSet<TypeId>,
}

/// The rule's state over one program.
struct Rules<'r, 'c, 'a> {
    checker: &'r mut Checker<'c>,
    ast: &'a Ast,
    /// Whether a value of the first type is of the second.
    taken: FxHashMap<(TypeId, TypeId), bool>,
    /// Whether the value of the expression is, where not each of its type is.
    given: FxHashMap<(Node, TypeId), bool>,
    /// The names of the keys' types.
    types: KindsOfTypes,
    /// The work left of [`MOST_WORK`].
    left: usize,
    /// And of [`MOST_WORK_OF_A_LITERAL`].
    left_of_the_literal: usize,
}

/// The object literal at hand.
struct Literal {
    node: Node,
    /// Its type's members, of a union.
    parts: Vec<TypeId>,
    /// The members that it, and those that its spreads copy, write themselves.
    own: FxHashSet<Node>,
    /// Where it goes, once asked for.
    place: Option<Place>,
}

impl Rules<'_, '_, '_> {
    /// Adds to `found` the computed names of the object literal `node`, and of
    /// those that its spreads copy, which it adds to `copied`.
    fn literal(&mut self, node: Node, copied: &mut FxHashSet<Node>, found: &mut Vec<Finding>) {
        let ast = self.ast;
        self.checker.begin_query();
        self.left_of_the_literal = MOST_WORK_OF_A_LITERAL;
        let Some(Writes { steps, sure, own }) =
            writes::of_literal(self.checker, ast, node, copied, &mut self.types)
        else {
            return;
        };
        let Some(ty) = recorded_type(self.checker, node) else {
            return;
        };
        if crate::ast::is_assignment_target(ast, node) {
            return;
        }
        let mut literal = Literal {
            node,
            parts: union_members(self.checker, ty),
            own,
            place: None,
        };
        let mut run = Run::new(sure);
        for step in steps {
            match step {
                Step::Reach(names) => run.reach(&names),
                Step::Members(members) => run.write(members),
                Step::Enter(way) => run.enter(way),
                Step::Leave => run.leave(),
                Step::Key(key) => found.extend(self.key(&mut literal, &mut run, &key)),
            }
        }
    }

    /// The first member that the run `run` through `literal` has written by
    /// `key` which does not take its value.
    fn key(&mut self, literal: &mut Literal, run: &mut Run, key: &Key) -> Option<Finding> {
        let mut untold = run.untold(key);
        let mut asking = Asking {
            key,
            before: &run.before,
            left: None,
        };
        let mut finding = None;
        for &(number, member) in run.before.iter().skip(untold.from) {
            if run.writes_again(member.name) {
                // (A literal that a spread copies writes it again in its own
                // way alone: a later key may be of another.)
                if run.is_in_a_way() {
                    untold.stop();
                }
                continue;
            }
            match self.answer(literal, &mut asking, member) {
                Answer::Takes => untold.take(number),
                Answer::TakesThis => untold.stop(),
                Answer::Not(Untaken { declared, expected }) => {
                    finding = Some(Finding {
                        name: key.name,
                        value: key.ty,
                        is_a_number: key.names.is_a_number(),
                        member,
                        declared,
                        expected,
                    });
                    break;
                }
            }
        }
        run.tell(untold);
        finding
    }

    /// Takes `work` of what is left; whether there was as much.
    fn charge(&mut self, work: usize) -> bool {
        let left = (
            self.left.checked_sub(work),
            self.left_of_the_literal.checked_sub(work),
        );
        self.left = left.0.unwrap_or_default();
        self.left_of_the_literal = left.1.unwrap_or_default();
        left.0.is_some() && left.1.is_some()
    }

    /// Whether the member `member` of `literal`, one of those written before the
    /// key of `asking`, takes its value, at the type that it is read at.
    fn answer(&mut self, literal: &mut Literal, asking: &mut Asking<'_>, member: Member) -> Answer {
        let untaken = match self.answer_of_its_type(literal, asking, member) {
            Answer::Not(untaken) => untaken,
            answer => return answer,
        };
        let key = asking.key;
        let place = match literal.place.take() {
            Some(place) => place,
            None => places::of_literal(self.checker, self.ast, literal.node),
        };
        let read = match &place {
            Place::Own => Some(untaken),
            Place::Unread => None,
            Place::Types(types) => types.iter().find_map(|&ty| {
                let declared = self.checker.get_property_of_type(ty, &member.name);
                if declared.is_nil() {
                    return None;
                }
                let expected = self.checker.get_type_of_symbol(declared);
                let takes = self.is_of(key.ty, expected) || self.takes_this(expected, key);
                (!takes).then_some(Untaken { declared, expected })
            }),
        };
        literal.place = Some(place);
        match read {
            Some(read) if !self.is_ruled_out(asking, member, untaken.declared) => Answer::Not(read),
            _ => Answer::TakesThis,
        }
    }

    /// [`Rules::answer`] of the member in the literal's own type.
    fn answer_of_its_type(
        &mut self,
        literal: &Literal,
        asking: &Asking<'_>,
        member: Member,
    ) -> Answer {
        let key = asking.key;
        let work = key.names.weight().saturating_mul(literal.parts.len());
        if !self.charge(work.saturating_add(1)) {
            return Answer::TakesThis;
        }
        let mut answer = Answer::Takes;
        let mut asked: Vec<SymbolId> = Vec::new();
        let mut failed: Vec<Untaken> = Vec::new();
        for &part in &literal.parts {
            let declared = self.checker.get_property_of_type(part, &member.name);
            if declared.is_nil() {
                continue;
            }
            if !key.names.may_name(self.checker, self.ast, declared) {
                return Answer::Takes;
            }
            asked.push(declared);
            let expected = self.checker.get_type_of_symbol(declared);
            if self.is_of(key.ty, expected) {
                continue;
            }
            // (Beside a generic spread the member is of both types, whatever
            // the literal writes last: `T & { a: number }`.)
            let is_generic = self
                .checker
                .ty(part)
                .flags
                .intersects(TypeFlags::INTERSECTION);
            if self.takes_this(expected, key)
                || is_generic && self.is_of_the_last_written(asking, member)
            {
                answer = Answer::TakesThis;
                continue;
            }
            failed.push(Untaken { declared, expected });
        }
        let Some(&first) = failed.first() else {
            return answer;
        };
        if asked.len() == 1 {
            return Answer::Not(first);
        }
        // (Each way of a conditional that a spread copies gives the literal a
        // type of its own. Where TypeScript left out that of this one, another
        // is read in its place.)
        let mut is_here = |declared| self.is_written_by_now(literal, asking.before, declared);
        if let Some(&here) = failed.iter().find(|failed| is_here(failed.declared)) {
            Answer::Not(here)
        } else if asked.into_iter().any(is_here) {
            Answer::TakesThis
        } else {
            Answer::Not(first)
        }
    }

    /// Whether the property `declared` of a type of `literal` is one that the
    /// run has written where it comes to the key that the members `before` are
    /// before: none of a member written after it, or in another way of a
    /// conditional.
    fn is_written_by_now(
        &mut self,
        literal: &Literal,
        before: &[(usize, Member)],
        declared: SymbolId,
    ) -> bool {
        let declaration = self.checker.sym(declared).value_declaration;
        !literal.own.contains(&declaration)
            || !self.charge(before.len())
            || before.iter().any(|(_, member)| member.at == declaration)
    }

    /// Whether the tests of the key of `asking` that the run comes through
    /// leave out the name of `member`, whose property is `declared`: what
    /// TypeScript's own walk leaves of the names of the members, had the key
    /// been declared with them. Of a variable that nothing assigns any more:
    /// what a call may have changed since the test is not what it told.
    fn is_ruled_out(
        &mut self,
        asking: &mut Asking<'_>,
        member: Member,
        declared: SymbolId,
    ) -> bool {
        let ast = self.ast;
        let key = skip_parentheses(ast, asking.key.name.expression(ast));
        if key.kind(ast) != SyntaxKind::Identifier || self.checker.is_known_symbol(declared) {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(key);
        if symbol.is_nil() || !is_settled(self.checker, key, symbol) {
            return false;
        }
        if asking.left.is_none() {
            let work = asking.before.len().saturating_add(RELATION);
            if !self.charge(work) {
                return true;
            }
            let mut names = Vec::new();
            for (_, member) in asking.before {
                names.extend(asking.key.names.types_of(self.checker, ast, member.name));
            }
            let names = self.checker.get_union_type_exported(&names);
            let left = left_by_the_walk(self.checker, ast, (key, Some(symbol)), key, names);
            let left = union_members(self.checker, left);
            asking.left = Some(Left {
                any: left.iter().any(|&left| {
                    let flags = self.checker.ty(left).flags;
                    !flags.intersects(
                        TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE | TypeFlags::NEVER,
                    )
                }),
                names: left.into_iter().collect(),
            });
        }
        let names = asking.key.names.types_of(self.checker, ast, member.name);
        asking
            .left
            .as_ref()
            .is_some_and(|left| !left.any && !names.iter().any(|name| left.names.contains(name)))
    }

    /// Whether the value of the key of `asking` is of the type of what the last
    /// of the writes before it leaves at the name of `member`.
    fn is_of_the_last_written(&mut self, asking: &Asking<'_>, member: Member) -> bool {
        if !self.charge(asking.before.len()) {
            return true;
        }
        let mut before = asking.before.iter().rev();
        let last = before.find(|(_, last)| last.name == member.name);
        last.and_then(|(_, last)| last.written)
            .is_some_and(|written| {
                self.is_of(asking.key.ty, written) || self.takes_this(written, asking.key)
            })
    }

    /// Whether the type `expected` takes the value that `key` writes, though
    /// not each of its type: one that no other place holds (`t.split(",")` at a
    /// `(string | number)[]`), or that its place gives a type (`new Map()`, a
    /// map of any).
    fn takes_this(&mut self, expected: TypeId, key: &Key) -> bool {
        let Some(value) = key.value else {
            return false;
        };
        if let Some(&taken) = self.given.get(&(value, expected)) {
            return taken;
        }
        let length = value.end(self.ast).saturating_sub(value.pos(self.ast));
        let length = usize::try_from(length).unwrap_or_default();
        if !self.charge(length.saturating_mul(TYPING).saturating_add(RELATION)) {
            return true;
        }
        // (Each way of a conditional by itself: TypeScript's type of both may
        // be that of one alone.)
        let taken = ways_of(self.ast, value)
            .into_iter()
            .all(|way| self.takes_way(expected, way));
        self.given.insert((value, expected), taken);
        taken
    }

    /// [`Rules::takes_this`] of the value `way`, no conditional.
    fn takes_way(&mut self, expected: TypeId, way: Node) -> bool {
        let Some(ty) = recorded_type(self.checker, way) else {
            return false;
        };
        if self.is_of(ty, expected) {
            return true;
        }
        self.checker.begin_query();
        self.checker.is_value_taken_in_profile(way, ty, expected)
            || is_typed_by_its_place(self.ast, way)
                && (self.checker.is_type_comparable_to(expected, ty)
                    || self.checker.is_type_comparable_to(ty, expected))
                && {
                    let there = type_as_given_to(self.checker, self.ast, way, expected);
                    self.is_of(there, expected)
                }
    }

    /// Whether a value of the type `value` is of `expected`, whatever more it
    /// has.
    fn is_of(&mut self, value: TypeId, expected: TypeId) -> bool {
        if let Some(&taken) = self.taken.get(&(value, expected)) {
            return taken;
        }
        if !self.charge(RELATION) {
            return true;
        }
        self.checker.begin_query();
        let taken = self.checker.is_type_assignable_in_profile(value, expected) || {
            let regular = self.checker.get_regular_type_of_object_literal(value);
            regular != value
                && self
                    .checker
                    .is_type_assignable_in_profile(regular, expected)
        };
        self.taken.insert((value, expected), taken);
        taken
    }
}

/// The expressions that the expression `value` gives the value of one of: each
/// way of a conditional.
fn ways_of(ast: &Ast, value: Node) -> Vec<Node> {
    let mut ways = Vec::new();
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        let value = skip_parentheses(ast, value);
        if value.kind(ast) == SyntaxKind::ConditionalExpression {
            pending.push(value.when_true(ast));
            pending.push(value.when_false(ast));
        } else {
            ways.push(value);
        }
    }
    ways
}

/// Whether the place of the expression `value`, no conditional, may give it a
/// type: of an object or an array literal, a template or a call.
fn is_typed_by_its_place(ast: &Ast, value: Node) -> bool {
    matches!(
        value.kind(ast),
        SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::TemplateExpression
            | SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
    )
}
