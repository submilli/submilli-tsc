//! What an object literal may write over a member that it declares, where
//! TypeScript does not know the name that it writes (rules of the layer after
//! the check, D-231, which only add their errors in `submilli` mode). Three
//! rows:
//!
//! - **O-993**, row `computed-key-over-member` (PRF-397, D-2040): a computed
//!   name of no literal type (STC0677);
//! - **O-1137**, row `computed-key-of-a-union` (PRF-472, D-2134): one whose
//!   type lists its names (`"name" | "age"`, `keyof S`; STC0677);
//! - **O-1138**, row `record-spread-over-member` (PRF-472, D-2135): a spread
//!   of a value of an index signature (STC0731).
//!
//! TypeScript types `{ ...s, [field]: value }` with the members of `s` as
//! they were and an index signature of `value`'s type beside them, and
//! `{ ...s, ...record }` with the members of `s` alone, though the write may
//! be of any of them: of an `s: { name?: string }` and a `field: string`, a
//! `value: number` leaves a number at `name: string`. Each such write is an
//! error where a member written before it, by a spread or by the literal
//! itself, has a type that the value is not of. Not one:
//!
//! - a member that the key cannot name ([`names`]): none of the names that its
//!   type lists; or, where that is open, of a template's, a number's, or of a
//!   text whose start or end is written; nor one that a test of the key leaves
//!   out there (`if (k === "id") return;`, [`Rules::is_ruled_out`]), nor one
//!   that the record's type lists beside its index signature;
//! - a member that the literal surely writes again after it
//!   ([`writes`]), a spread that it copies being a part of it where it is a
//!   literal too (`...(c ? { [k]: v } : {})`);
//! - one whose type, in the place that the literal goes to, takes the value
//!   ([`places`]): `const r: Record<string, unknown> = { id: 1, [k]: v }`;
//! - one that takes the value which the key's name brings ([`ties`]): `S[K]`
//!   by a `k: K`, and `o[k]` by `k`.
//!
//! What it does not own: a member of a generic value that its bound types
//! wider, or does not list (row `generic-member-overwrite`), a member that
//! follows the computed name or the record and may not be there (rows
//! `computed-key-under-optional` and `record-under-optional`), and
//! `Object.assign` (`copy_rules`).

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
mod ties;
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
use names::{KeyNames, KindsOfTypes, Naming};
use places::Place;
use runs::Run;
use writes::{By, Key, Member, Step, Writes};

/// The work that the rule does for a program before it keeps TypeScript's
/// answer: a literal of many members and many computed names asks one of each
/// other.
const MOST_WORK: usize = 40_000_000;
/// The work that it does for a literal, so that one of them does not take what
/// the others need.
const MOST_WORK_OF_A_LITERAL: usize = 4_000_000;
/// The work of relating a value's type to a member's.
const RELATION: usize = 100;
/// The work of each type that TypeScript makes of another for one name.
const INSTANTIATION: usize = 50;
/// The work of typing a value again, for each character it is written with.
const TYPING: usize = 20;

/// The errors of the three rows in the caller's sources, in the caller's order and by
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
        given_by_ways: FxHashMap::default(),
        tied: FxHashMap::default(),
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
            let (at, around) = match finding.by {
                By::Name { name, .. } => (name, name.parent(ast)),
                By::Record(value) => (value, value),
            };
            let start = get_token_pos_of_node(ast, around, root, false);
            if !pin_errors.any_within(files.span(root, start, around.end(ast))?) {
                let start = get_token_pos_of_node(ast, at, root, false);
                let span = files.span(root, start, at.end(ast))?;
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

/// A key that may write a member its value is not of.
struct Finding {
    by: By,
    /// The value's type.
    value: TypeId,
    told: Told,
    member: Member,
    /// The member as the literal's type has it.
    declared: SymbolId,
    /// The type that it is read at, which the value is not of.
    expected: TypeId,
}

/// What an error's text tells of the key, by its row.
#[derive(Clone, Copy)]
enum Told {
    /// Of a key whose type lists the member's name: the literal type that it
    /// does by, none in a generic type's `keyof`.
    Listed(Option<TypeId>),
    /// Of a key of other names: whether they are numbers.
    Open { is_a_number: bool },
    /// Of a record: whether each member that the spread of this one gives is
    /// surely there, so that the record may come first.
    Record { may_be_first: bool },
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

/// A key as the members written before it are asked of it.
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
    /// The same of an expression that is one way of a value.
    given_by_ways: FxHashMap<(Node, TypeId), bool>,
    /// The type of the value of the expression where the key, of the variable,
    /// has the name of the literal type, by what ties the one to the other.
    tied: FxHashMap<(Node, SymbolId, TypeId), TypeId>,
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
    /// Adds to `found` the keys of the object literal `node`, and of those that
    /// its spreads copy, which it adds to `copied`: each once.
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
                // (A record has a key for each signature of each of its types.)
                Step::Key(key)
                    if found
                        .last()
                        .is_some_and(|last| last.by.node() == key.by.node()) => {}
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
                        by: key.by,
                        value: key.ty,
                        told: self.told(key, &run.before, member, declared),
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

    /// What the error of `key` at the member `member`, whose property is
    /// `declared`, one of those written `before` it, tells of it.
    fn told(
        &mut self,
        key: &Key,
        before: &[(usize, Member)],
        member: Member,
        declared: SymbolId,
    ) -> Told {
        if let By::Record(_) = key.by {
            let mut of_the_spread = before.iter().filter(|(_, other)| other.at == member.at);
            return Told::Record {
                may_be_first: of_the_spread.all(|(_, other)| other.sure),
            };
        }
        match key.names.may_name(self.checker, self.ast, declared) {
            Some(Naming::Listed) => Told::Listed(key.names.listed(member.name)),
            _ => Told::Open {
                is_a_number: key.names.is_a_number(),
            },
        }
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

    /// Whether no work is left, for the program or for the literal at hand: what
    /// is not answered by then keeps TypeScript's answer.
    fn is_spent(&self) -> bool {
        self.left == 0 || self.left_of_the_literal == 0
    }

    /// Takes the work of the types that TypeScript made since the last
    /// `begin_query`; whether there was as much left.
    fn charge_instantiations(&mut self) -> bool {
        let made = usize::try_from(self.checker.instantiation_count).unwrap_or(usize::MAX);
        self.charge(made.saturating_mul(INSTANTIATION))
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
                let takes = self.is_of(key.ty, expected)
                    || self.is_tied_by_type(key, member.name, expected)
                    || self.takes_this(expected, key)
                    || self.is_tied_by_read(key, member.name, expected);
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
            let naming = key.names.may_name(self.checker, self.ast, declared);
            if naming.is_none() {
                return Answer::Takes;
            }
            asked.push(declared);
            let expected = self.checker.get_type_of_symbol(declared);
            if self.is_of(key.ty, expected) || self.is_tied_by_type(key, member.name, expected) {
                continue;
            }
            // (Asked last: of a wide union it is the longer question.)
            if self.is_filtered_out(key, member.name, declared) {
                return Answer::Takes;
            }
            // (Beside a generic spread the member is of both types, whatever
            // the literal writes last: `T & { a: number }`.)
            let is_generic = self
                .checker
                .ty(part)
                .flags
                .intersects(TypeFlags::INTERSECTION);
            if self.takes_this(expected, key)
                || self.is_tied_by_read(key, member.name, expected)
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

    /// Whether the key's type leaves out the name `name`, of the property
    /// `declared` (`Exclude<keyof T, "id">`): each part of it does, or has no
    /// such name.
    fn is_filtered_out(&mut self, key: &Key, name: Name, declared: SymbolId) -> bool {
        if !key.names.has_filters() || self.checker.is_known_symbol(declared) {
            return false;
        }
        let ast = self.ast;
        if self.is_left_out_by_filters(&key.names, name) {
            return true;
        }
        let mut pending = key.names.parts(self.checker, ast, &mut self.types);
        if pending.is_empty() {
            return false;
        }
        // (Type parameters that are bounded by one another share their parts.)
        let mut seen = FxHashSet::default();
        while let Some(part) = pending.pop() {
            let Some(part) = part else {
                return false;
            };
            if !seen.insert(part.ty()) {
                continue;
            }
            if !self.charge(part.weight()) {
                return true;
            }
            if self.is_left_out_by_filters(&part, name) {
                continue;
            }
            let parts = part.parts(self.checker, ast, &mut self.types);
            if !parts.is_empty() {
                pending.extend(parts);
            } else if part.may_name(self.checker, ast, declared).is_some() {
                return false;
            }
        }
        true
    }

    /// Whether the conditional types that the key type of `names` is of leave
    /// out `name`: each of its literal types, by one that leaves out each type
    /// of more names that has it too.
    fn is_left_out_by_filters(&mut self, names: &KeyNames, name: Name) -> bool {
        let filters = names.filters();
        if filters.is_empty() {
            return false;
        }
        let open = names.open_types_of(self.checker, self.ast, name);
        let literals = names.types_of(self.checker, self.ast, name);
        literals.into_iter().all(|literal| {
            filters.iter().any(|&filter| {
                std::iter::once(&literal).chain(&open).all(|&ty| {
                    if !self.charge(RELATION) {
                        return true;
                    }
                    self.checker.begin_query();
                    let is_left_out = names::leaves_out(self.checker, filter, ty);
                    !self.charge_instantiations() || is_left_out
                })
            })
        })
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
        if self.checker.is_known_symbol(declared) {
            return false;
        }
        let Some((key, symbol)) = self.variable_of(asking.key) else {
            return false;
        };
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

    /// The variable that `key` reads, and the read, where nothing assigns it
    /// any more.
    fn variable_of(&mut self, key: &Key) -> Option<(Node, SymbolId)> {
        let By::Name { name, .. } = key.by else {
            return None;
        };
        let read = skip_parentheses(self.ast, name.expression(self.ast));
        if read.kind(self.ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(read);
        let is_settled = !symbol.is_nil() && is_settled(self.checker, read, symbol);
        is_settled.then_some((read, symbol))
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
        let By::Name {
            value: Some(value), ..
        } = key.by
        else {
            return false;
        };
        if let Some(&taken) = self.given.get(&(value, expected)) {
            return taken;
        }
        if !self.charge_typing(value) {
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

    /// Takes the work of typing `value` again; whether there was as much left.
    fn charge_typing(&mut self, value: Node) -> bool {
        let length = value.end(self.ast).saturating_sub(value.pos(self.ast));
        let length = usize::try_from(length).unwrap_or_default();
        self.charge(length.saturating_mul(TYPING).saturating_add(RELATION))
    }

    /// [`Rules::takes_way`], asked once of each type.
    fn takes_way_once(&mut self, expected: TypeId, way: Node) -> bool {
        if let Some(&taken) = self.given_by_ways.get(&(way, expected)) {
            return taken;
        }
        let taken = !self.charge_typing(way) || self.takes_way(expected, way);
        self.given_by_ways.insert((way, expected), taken);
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
