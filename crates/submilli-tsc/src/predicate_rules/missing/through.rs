//! The way that a value which is read came by (PRF-278, D-1698): what the object that it is read
//! of was given, through the names, the patterns, the loops, the calls and the copies that lead
//! there. Two things on it make the value missing where its type says that it is there: a cast of
//! an object, or of one that holds it, whose own type says that the value may be missing
//! (`(o as { r: string[] }).r` of an `o: { r?: string[] }`), and an object without it that is
//! stored in the place of one on the way (`p.w = { a: 1 }` beside `o.w.r`).
//!
//! What it does not own: what is stored where the value itself is read (`stored`), and what a
//! mark says of it (`marks`).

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

use rustc_hash::{FxHashMap, FxHashSet};

use super::bounds::{GIVES_ONE, Held, Part, method_of, outermost_of};
use super::lacks::{Given, Lacks};
use super::least::loop_of;
use super::parts::{part_named, part_taken};
use super::runs::Runs;
use super::search::given_back;
use super::stored::{Place, Stored};
use super::wider::is_written_on;
use super::{function_around, place_of, within_run};
use crate::ast::{
    Ast, get_source_file_of_node, is_assignment_target, is_function_like, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, uses_of, write_of};
use crate::predicate_rules::throws::Within;
use crate::prelude::{Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId, TypePredicateId};

/// The places that the way to one value is followed through: past them, it may be missing.
const PLACES: usize = 1024;

/// The steps from an object to a value within it that are followed: past them, it may be missing.
const STEPS: usize = 64;

/// The turns of a loop that goes from one object to the next (`n = n.next`) that are followed: each
/// meets one place with a step more, of the types of the turns before.
const TURNS: usize = 2;

/// Those of a name of any type, which each call of its function gives another object.
const TURNS_OF_ANY: usize = 8;

/// The copies that are asked of, each of what the one before it copies: past them, what is copied
/// may be missing.
const COPIES: usize = 16;

/// What asking of one object that is put on the way costs of the program's work.
const STEPS_PER_PUT: usize = 8;

/// The methods of a list that give a new one with its elements.
pub(super) const NEW_COPIES: &[&str] = &[
    "concat",
    "filter",
    "slice",
    "splice",
    "toReversed",
    "toSorted",
    "toSpliced",
    "with",
];

/// Those that give the list itself, or go over it.
pub(super) const SAME: &[&str] = &["reverse", "sort", "values"];

/// A step from an object to what it holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Step {
    Member(Name),
    /// The element at this place.
    Place(usize),
    /// Any element, or any member by a key.
    Element,
    /// A value of a `Map` or a `Set`.
    Kept,
}

/// What a type says of the value that some steps lead to.
enum Said {
    /// Its type.
    Type(TypeId),
    /// Nothing of any value: it is of any type.
    Nothing,
    /// That it names no such value.
    None,
    /// That it names nothing on the way that would hold one.
    Unheld,
}

/// A place on the way: what is read of it, by which steps, what a test on the way from it tells that
/// it is not (`xs.filter((x) => x !== undefined)`), and the call that gave it back, or `NIL`.
type On = (Node, Vec<Step>, Lacks, Node);

/// What is given each place that a value comes by, with the steps to it from there.
type Ways<'w> = &'w mut dyn FnMut(Node, Vec<Step>);

/// `steps` past `step`.
fn past(step: Step, steps: &[Step]) -> Vec<Step> {
    let mut all = Vec::with_capacity(steps.len().saturating_add(1));
    all.push(step);
    all.extend_from_slice(steps);
    all
}

impl Rules<'_, '_, '_> {
    /// What the value that `steps` lead to from `of` may be, though its type there says not,
    /// by a cast on the way that it came, or by what is stored in the place of what is on it.
    pub(super) fn lacks_through(&mut self, of: Node, steps: Vec<Step>, within: &Within) -> Lacks {
        self.lacks_on(vec![(of, steps, Lacks::NONE, Node::NIL)], within)
    }

    /// [`Self::lacks_through`], of what the pattern of `declaration` gives its name.
    pub(super) fn lacks_through_part(&mut self, declaration: Node, within: &Within) -> Lacks {
        let mut left = Vec::new();
        self.ways_to_part(declaration, &[], within, &mut |node, steps| {
            left.push((node, steps, Lacks::NONE, Node::NIL));
        });
        self.lacks_on(left, within)
    }

    fn lacks_on(&mut self, mut left: Vec<On>, within: &Within) -> Lacks {
        let ast = self.ast;
        let mut lacks = Lacks::NONE;
        let mut met: FxHashSet<On> = FxHashSet::default();
        let mut turns: FxHashMap<Node, Vec<Vec<Step>>> = FxHashMap::default();
        while let Some((node, steps, told, call)) = left.pop() {
            if lacks == Lacks::EITHER {
                break;
            }
            if !met.insert((node, steps.clone(), told, call)) {
                continue;
            }
            let is_met_again = turns.contains_key(&node);
            if is_met_again && self.is_no_way(node, &steps) {
                continue;
            }
            // (The steps of one turn end with those of the turn before.)
            let before = turns.entry(node).or_default();
            let count = before.iter().filter(|&of| steps.ends_with(of)).count();
            before.push(steps.clone());
            // (What a type parameter is of is another at each call.)
            let turns = if self.is_untold_node(node) {
                TURNS_OF_ANY
            } else {
                TURNS
            };
            if count > turns || is_met_again && self.returns_to_its_type(node, &steps) > TURNS {
                continue;
            }
            if steps.len() > STEPS || met.len() > PLACES || !self.pay(1) {
                return Lacks::EITHER;
            }
            let steps = self.steps_of_kept(node, steps);
            let mut at = node;
            // (By a type that says something: `o as unknown as { r: string[] }`.)
            let mut outer = node;
            while is_written_on(ast, at) {
                let inner = at.expression(ast);
                if self
                    .type_of(inner)
                    .is_some_and(|ty| !self.is_untold_type(ty))
                {
                    if inner != outer {
                        lacks = lacks
                            | self
                                .lacks_by_cast((inner, outer), &steps, within)
                                .without(told);
                    }
                    outer = inner;
                }
                at = inner;
            }
            let told = if steps.as_slice() == [Step::Element] {
                told | self.told_by_test(at)
            } else {
                told
            };
            if let [first, rest @ ..] = steps.as_slice()
                && !rest.is_empty()
            {
                let mut put = Vec::new();
                lacks = lacks
                    | self
                        .lacks_by_put(at, *first, (rest, within), &mut put)
                        .without(told);
                left.extend(
                    put.into_iter()
                        .map(|(node, steps)| (node, steps, told, Node::NIL)),
                );
            }
            lacks = lacks | self.lacks_by_copy((at, call), &steps, within).without(told);
            let runs = |node: Node| {
                node.kind(ast) == SyntaxKind::CallExpression
                    && method_of(ast, node) != Some("assign")
            };
            let of_call = if runs(at) {
                at
            } else if call.is_some() && self.is_of_one_run(at) {
                call
            } else {
                Node::NIL
            };
            // (What gives what it reads is not told: any of it may be missing.)
            if at.kind(ast) == SyntaxKind::CallExpression && self.functions_giving(at).is_none() {
                return Lacks::EITHER;
            }
            self.ways_to(at, &steps, within, &mut |node, steps| {
                let call = if runs(past_casts(ast, node)) {
                    Node::NIL
                } else {
                    of_call
                };
                left.push((node, steps, told, call));
            });
        }
        lacks
    }

    /// Whether `node`, within a function, is given what it is by the run of that which reads it: a
    /// variable of its own, or what is no name and no member. (What another holds, one run may leave
    /// for the next; what a parameter is given stands at the call.)
    fn is_of_one_run(&mut self, node: Node) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => false,
            SyntaxKind::Identifier => self.symbol_named(node).is_some_and(|name| {
                let mut declared = self.checker.sym(name).value_declaration;
                while declared.is_some() && declared.kind(ast) == SyntaxKind::BindingElement {
                    declared = declared.parent(ast).parent(ast);
                }
                declared.is_some()
                    && declared.kind(ast) == SyntaxKind::VariableDeclaration
                    && function_around(ast, declared) == function_around(ast, node)
            }),
            _ => true,
        }
    }

    /// Whether the type of `node` says nothing of what it is.
    fn is_untold_node(&self, node: Node) -> bool {
        self.type_of(node).is_none_or(|ty| self.is_untold_type(ty))
    }

    /// Whether `node` is of a type that names nothing where `steps` lead: they came there from
    /// another call than that which gives it.
    fn is_no_way(&mut self, node: Node, steps: &[Step]) -> bool {
        self.type_of(node)
            .is_some_and(|ty| matches!(self.type_through(ty, steps), Said::None | Said::Unheld))
    }

    /// What the member that `steps` start with may be of the object that `node` makes, where it is a
    /// copy of what may be missing: that has none (`{ ...xs[5]! }.r`), nor has a member that is not
    /// written beside it. `call` gave it, if one did.
    fn lacks_by_copy(
        &mut self,
        (node, call): (Node, Node),
        steps: &[Step],
        within: &Within,
    ) -> Lacks {
        let ast = self.ast;
        let Some(&Step::Member(name)) = steps.first() else {
            return Lacks::NONE;
        };
        let (copied, written) = self.copied_into(node);
        if copied.is_empty() || written.iter().any(|&own| own == Some(name)) {
            return Lacks::NONE;
        }
        let mut is_there = false;
        let mut is_one = false;
        for from in copied {
            // (Of a type that does not name it, or lets it be missing, the type of the copy says so.)
            let ty = self.type_of(past_casts(ast, from));
            let ty = ty.and_then(|ty| self.type_there(ty));
            let is_named = ty.is_none_or(|ty| {
                self.member_type(ty, name)
                    .is_none_or(|ty| !self.lacks_typed(ty).undefined)
            });
            let is_gone = is_named && self.may_copy_nothing(from, call, within);
            is_one |= is_gone;
            is_there |=
                is_named && !is_gone && ty.is_some_and(|ty| self.member_type(ty, name).is_some());
        }
        Lacks::UNDEFINED.when(is_one && !is_there)
    }

    /// What `node`, a literal or a call of `Object.assign`, copies the members of, and the names of
    /// those that it writes itself (`None`: of one that is not told).
    fn copied_into(&mut self, node: Node) -> (Vec<Node>, Vec<Option<Name>>) {
        let ast = self.ast;
        let mut copied = Vec::new();
        let mut written = Vec::new();
        let mut literals = Vec::new();
        if node.kind(ast) == SyntaxKind::ObjectLiteralExpression {
            literals.push(node);
        } else if self.is_assign(node) {
            for argument in node.arguments(ast).iter() {
                let past = past_casts(ast, argument);
                if past.kind(ast) == SyntaxKind::ObjectLiteralExpression {
                    literals.push(past);
                } else {
                    copied.push(argument);
                }
            }
        }
        for literal in literals {
            for member in literal.properties(ast).iter() {
                if member.kind(ast) == SyntaxKind::SpreadAssignment {
                    copied.push(member.expression(ast));
                } else {
                    let name = member.name(ast);
                    let is_told = matches!(
                        name.kind(ast),
                        SyntaxKind::Identifier | SyntaxKind::StringLiteral
                    );
                    written.push(is_told.then(|| name.text_name(ast)));
                }
            }
        }
        (copied, written)
    }

    /// Whether `node` is a call of `Object.assign`.
    fn is_assign(&mut self, node: Node) -> bool {
        let ast = self.ast;
        method_of(ast, node) == Some("assign") && {
            let of = skip_parentheses(ast, node.expression(ast)).expression(ast);
            self.is_global(skip_parentheses(ast, of))
        }
    }

    /// What a pattern gives the name `node` of a literal that is written there: `x`, of the `b` of
    /// `const { a: b } = { a: x }`.
    fn value_in_pattern(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.symbol_named(node)?;
        let mut at = self.checker.sym(symbol).value_declaration;
        if at.is_nil() || self.checker.is_symbol_assigned(symbol) {
            return None;
        }
        let mut parts = Vec::new();
        while at.kind(ast) == SyntaxKind::BindingElement {
            parts.push(part_taken(ast, at)?);
            at = at.parent(ast).parent(ast);
        }
        (!parts.is_empty() && at.kind(ast) == SyntaxKind::VariableDeclaration).then_some(())?;
        let mut value = Some(at.initializer(ast)).filter(|value| value.is_some())?;
        for (name, place) in parts.into_iter().rev() {
            let literal = skip_parentheses(ast, value);
            value = match (literal.kind(ast), place) {
                (SyntaxKind::ArrayLiteralExpression, Some(place)) => {
                    let mut before = literal.elements(ast).iter().take(place.saturating_add(1));
                    before
                        .all(|one| one.kind(ast) != SyntaxKind::SpreadElement)
                        .then_some(())?;
                    literal.elements(ast).iter().nth(place)?
                }
                (SyntaxKind::ObjectLiteralExpression, None) => {
                    let mut found = None;
                    for member in literal.properties(ast).iter() {
                        // (Another may give the member too.)
                        matches!(
                            member.kind(ast),
                            SyntaxKind::PropertyAssignment
                                | SyntaxKind::ShorthandPropertyAssignment
                        )
                        .then_some(())?;
                        let named = member.name(ast);
                        (named.kind(ast) == SyntaxKind::Identifier).then_some(())?;
                        if named.text_name(ast) == name {
                            found = Some(if member.kind(ast) == SyntaxKind::PropertyAssignment {
                                member.initializer(ast)
                            } else {
                                named
                            });
                        }
                    }
                    found?
                }
                _ => return None,
            };
        }
        Some(value)
    }

    /// Whether `from`, whose members are copied, may be missing, though a mark, a cast or its type
    /// says not, where `call` gave the copy, if one did. Asked once; while it is, it is not.
    fn may_copy_nothing(&mut self, from: Node, call: Node, within: &Within) -> bool {
        let mut name = from;
        while matches!(
            name.kind(self.ast),
            SyntaxKind::NonNullExpression | SyntaxKind::ParenthesizedExpression
        ) {
            name = name.expression(self.ast);
        }
        let from = self
            .value_in_pattern(name)
            // (A mark says more than such a type.)
            .filter(|&value| name == from || !self.is_nullable(value))
            .unwrap_or(from);
        // (Its own type says so: that of the copy does too.)
        if self.is_nullable(from) {
            return false;
        }
        let asked = (from, call, within.clone());
        match self.writers.copies.get(&asked) {
            Some(&Some(known)) => return known,
            Some(None) => {
                self.writers.is_copy_assumed = true;
                return false;
            }
            None => {}
        }
        let open = self.writers.copies_open;
        if open >= COPIES {
            return true;
        }
        self.writers.copies_open = open.saturating_add(1);
        self.writers.copies.insert(asked.clone(), None);
        let is_one = self.may_run_without(from, call, within);
        self.writers.copies_open = open;
        self.writers.copies.insert(asked, Some(is_one));
        // (What was told while it was taken not to be is not told any more.)
        if is_one && self.writers.is_copy_assumed {
            self.forget_what_is_there();
        }
        self.writers.is_copy_assumed &= open > 0;
        is_one
    }

    /// Whether `from` may be missing where `call` runs the function that it is in, if that is told:
    /// by what is so at any call, or by what is told before this one.
    fn may_run_without(&mut self, from: Node, call: Node, within: &Within) -> bool {
        let ast = self.ast;
        let function = function_around(ast, from);
        let is_run = |function: Node| within.iter().any(|&(one, _)| one == function);
        // (What it is given is read in the function that the call is in.)
        let is_told = call.is_some()
            && function.is_some()
            && !is_run(function)
            && is_run(function_around(ast, call))
            && {
                let functions = self.functions_called(skip_parentheses(ast, call.expression(ast)));
                functions.is_some_and(|functions| functions.as_slice() == [function])
            };
        if !is_told {
            // (What a parameter of it is given is not by the guard's caller: `{ ...g() }`.)
            let is_other = function.is_some() && !is_run(function);
            let run = is_other
                .then(|| within_run(ast, (function, Given::THERE), None, within))
                .unwrap_or_else(|| within.clone());
            return self.lacks_of(from, &run).any();
        }
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let given = self.given_by_call(function, &arguments, within);
        let any = within_run(ast, (function, given), None, &within.of_any());
        self.lacks_of(from, &any).any()
            && self
                .where_told(function, call, within, |rules, call| {
                    let within = within_run(ast, (function, given), Some(call), within);
                    rules.lacks_of(from, &within).any()
                })
                .unwrap_or(true)
    }

    /// How many of `steps` lead to one more object of the type of `node`, from which they started: a
    /// walk by any of its members (`n = n.a;`, `n = n.b;`).
    fn returns_to_its_type(&mut self, node: Node, steps: &[Step]) -> usize {
        let start = self.type_of(node).and_then(|ty| self.type_there(ty));
        let (Some(start), Some((_, before))) = (start, steps.split_last()) else {
            return 0;
        };
        let mut count: usize = 0;
        let mut at = start;
        for &step in before {
            if self.is_untold_type(at) {
                break;
            }
            let Said::Type(ty) = self.type_at_step(at, step) else {
                break;
            };
            let Some(there) = self.type_there(ty) else {
                break;
            };
            count = count.saturating_add(usize::from(there == start));
            at = there;
        }
        count
    }

    /// What the cast `to` of `from` hides that the value `steps` lead to may be.
    fn lacks_by_cast(
        &mut self,
        (from, to): (Node, Node),
        steps: &[Step],
        within: &Within,
    ) -> Lacks {
        let (Some(of), Some(cast)) = (self.type_of(from), self.type_of(to)) else {
            return Lacks::NONE;
        };
        if of == cast || self.is_as_guarded(from, cast, within) {
            return Lacks::NONE;
        }
        let said = match self.type_through(cast, steps) {
            Said::Type(ty) => self.lacks_typed(ty),
            Said::Nothing | Said::None | Said::Unheld => return Lacks::NONE,
        };
        let hidden = match self.type_through(of, steps) {
            Said::Type(ty) => self.lacks_typed(ty),
            Said::Nothing => Lacks::NONE,
            // (What a key of a record reads is told by a test of the key.)
            Said::None if self.is_by_a_key(cast, steps) => Lacks::NONE,
            Said::None | Said::Unheld => Lacks::UNDEFINED,
        };
        // (Of an index signature, a type that names the member says that it is there.)
        let is_keyed = self.is_by_a_key(of, steps) && !self.is_by_a_key(cast, steps);
        let hidden = hidden | Lacks::UNDEFINED.when(is_keyed);
        let is_short =
            matches!(steps, &[Step::Place(place)] if self.may_be_shorter(from, (of, cast), place));
        hidden.without(said) | Lacks::UNDEFINED.when(is_short)
    }

    /// Whether `from` is the value that the guard tells of, cast to a type that each value of
    /// the guard's own is of: one that lacks what that names is none of them, and `false` says so
    /// (`(v as A).r` in a `v is A`).
    fn is_as_guarded(&mut self, from: Node, cast: TypeId, within: &Within) -> bool {
        let ast = self.ast;
        let guard = within.first().map_or(Node::NIL, |&(guard, _)| guard);
        if guard.is_nil()
            || guard.type_(ast).is_nil()
            || guard.type_(ast).kind(ast) != SyntaxKind::TypePredicate
        {
            return false;
        }
        let from = past_casts(ast, from);
        let Some(name) = self.symbol_named(from) else {
            return false;
        };
        let signature = self.checker.get_signature_from_declaration(guard);
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate == TypePredicateId::NIL {
            return false;
        }
        let (index, wanted) = {
            let predicate = self.checker.pred(predicate);
            (predicate.parameter_index, predicate.t)
        };
        let parameter = usize::try_from(index)
            .ok()
            .and_then(|index| guard.parameters(ast).iter().nth(index));
        parameter.is_some_and(|parameter| parameter.symbol(ast) == name)
            && !self.checker.is_symbol_assigned(name)
            && self.is_of(wanted, cast)
    }

    /// Whether `from`, a list of the type `of` that is cast to the tuple `cast`, may have no element
    /// at `place`.
    fn may_be_shorter(&mut self, from: Node, (of, cast): (TypeId, TypeId), place: usize) -> bool {
        if !self.checker.is_tuple_type(cast) || self.checker.is_tuple_type(of) {
            return false;
        }
        let Some(count) = place
            .checked_add(1)
            .filter(|_| self.elements_of(of).is_some())
        else {
            return false;
        };
        if self.count_made(from).is_some_and(|made| made >= count) {
            return false;
        }
        // (Nothing takes an element from it then.)
        let function = function_around(self.ast, from);
        let is_kept = function.is_some()
            && self
                .shorteners_of(function, Held::Name)
                .is_some_and(|calls| calls.is_empty());
        !is_kept || !self.gives_as_many(from, count, &Runs::default())
    }

    /// Whether the last of `steps` reads a value of `ty` by an index signature.
    fn is_by_a_key(&mut self, ty: TypeId, steps: &[Step]) -> bool {
        let Some((&last, before)) = steps.split_last() else {
            return false;
        };
        let Said::Type(of) = self.type_through(ty, before) else {
            return false;
        };
        let Some(of) = self.type_there(of) else {
            return false;
        };
        match last {
            Step::Member(name) => self.member_type(of, name).is_none(),
            Step::Element | Step::Place(_) => self.elements_of(of).is_none(),
            Step::Kept => false,
        }
    }

    /// The type of the value that `steps` lead to from one of the type `ty`: none where the last of
    /// them reads what is not there, and what another reads is not held.
    fn type_through(&mut self, ty: TypeId, steps: &[Step]) -> Said {
        let mut at = ty;
        for (place, &step) in steps.iter().enumerate() {
            let Some(of) = self.type_there(at).filter(|&of| !self.is_untold_type(of)) else {
                return Said::Nothing;
            };
            let is_last = place.saturating_add(1) == steps.len();
            let said = if is_last {
                self.type_at_step(of, step)
            } else {
                self.type_on_the_way(of, step)
            };
            match said {
                Said::Type(ty) => at = ty,
                other => return other,
            }
        }
        Said::Type(at)
    }

    /// `ty` without `undefined` and `null`; none where it is no more.
    pub(super) fn type_there(&mut self, ty: TypeId) -> Option<TypeId> {
        let there: Vec<TypeId> = self
            .parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .filter(|&part| !self.checker.ty(part).flags.intersects(TypeFlags::NULLABLE))
            .collect();
        (!there.is_empty()).then(|| self.checker.get_union_type(&there))
    }

    /// The type of what `step` reads of those of the values of the type `of` that have it: of another,
    /// the next step throws.
    fn type_on_the_way(&mut self, of: TypeId, step: Step) -> Said {
        let mut types = Vec::new();
        for part in self.parts_of(of, TypeFlags::UNION) {
            match self.type_at_step(part, step) {
                Said::Type(ty) => types.push(ty),
                Said::Nothing => return Said::Nothing,
                Said::None | Said::Unheld => {}
            }
        }
        if types.is_empty() {
            Said::Unheld
        } else {
            Said::Type(self.checker.get_union_type(&types))
        }
    }

    fn type_at_step(&mut self, of: TypeId, step: Step) -> Said {
        let held = match step {
            Step::Member(name) => self.member_type(of, name).or_else(|| self.keyed_type(of)),
            Step::Element => match self.elements_of(of) {
                Some((_, of_all)) => Some(of_all),
                // (Of a `Map`, a text, an iterable: what is gone over is no member.)
                None => match self.keyed_type(of) {
                    Some(ty) => Some(ty),
                    None => return Said::Nothing,
                },
            },
            Step::Place(place) => match self.elements_of(of) {
                Some((elements, of_all)) if self.checker.is_tuple_type(of) => {
                    Some(elements.get(place).copied().unwrap_or(of_all))
                }
                Some((_, of_all)) => Some(of_all),
                None => self.keyed_type(of),
            },
            Step::Kept => {
                if !self.is_prelude_type(of, &["Map", "ReadonlyMap", "ReadonlySet", "Set"]) {
                    return Said::Nothing;
                }
                self.checker.type_arguments_of(of).last().copied()
            }
        };
        held.map_or(Said::None, Said::Type)
    }

    /// The type of what the index signatures of `ty` read, if it has one.
    fn keyed_type(&mut self, ty: TypeId) -> Option<TypeId> {
        let mut types = Vec::new();
        for part in self.parts_of(ty, TypeFlags::UNION) {
            for info in self.checker.get_index_infos_of_type(part).to_vec() {
                types.push(self.checker.index_info(info).value_type);
            }
        }
        (!types.is_empty()).then(|| self.checker.get_union_type(&types))
    }

    /// The step that the access `node` is.
    pub(super) fn step_read(&mut self, node: Node) -> Step {
        match self.part_read(node) {
            Some(Part::Member(name)) => Step::Member(name),
            Some(Part::Place(place)) => Step::Place(place),
            Some(Part::By(_)) | None => Step::Element,
        }
    }

    /// What the value that `rest` lead to from what `holder` holds at `step` may be, by an object
    /// that is stored there, though by another type of the holder than that it is read by.
    /// Adds to `left` each such object that is told by a name or a call.
    fn lacks_by_put(
        &mut self,
        holder: Node,
        step: Step,
        (rest, within): (&[Step], &Within),
        left: &mut Vec<(Node, Vec<Step>)>,
    ) -> Lacks {
        let ast = self.ast;
        let place = match step {
            Step::Member(name) => Place::named(ast, name),
            Step::Place(_) | Step::Element => Place::Element,
            Step::Kept => Place::Kept,
        };
        let stores = self.stores_for(holder, within);
        if !stores.puts.iter().any(|put| put.place.may_be(place)) {
            return Lacks::NONE;
        }
        let mut reading = self.reading((place, None), holder, holder, (&stores, within));
        reading.index = match step {
            Step::Place(index) => Some(index),
            _ => None,
        };
        let reading = self.as_callers(&stores, reading);
        let mut lacks = Lacks::NONE;
        for put in stores.puts.iter() {
            if lacks == Lacks::EITHER {
                break;
            }
            self.checker.spend(STEPS_PER_PUT);
            if !put.place.may_be(place) || !self.may_reach(put, &reading) {
                continue;
            }
            let into = put
                .into
                .and_then(|into| self.type_of(past_casts(ast, into)));
            let is_one = into
                .zip(reading.of)
                .is_none_or(|(into, of)| self.may_be_one(into, of));
            if is_one {
                lacks = lacks | self.lacks_put(put.stored, rest);
                left.extend(way_to_put(ast, put.stored, rest));
            }
        }
        lacks
    }

    /// What the value that `steps` lead to from what is stored may be, by its type, or that of what a
    /// cast of it is written on.
    fn lacks_put(&mut self, stored: Stored, steps: &[Step]) -> Lacks {
        let mut types: Vec<TypeId> = self.type_stored(stored).into_iter().collect();
        if let Stored::Value(mut value) = stored {
            while is_written_on(self.ast, value) {
                value = value.expression(self.ast);
                types.extend(self.type_of(value));
            }
        }
        types
            .into_iter()
            .map(|ty| match self.type_through(ty, steps) {
                Said::Type(ty) => self.lacks_typed(ty),
                Said::Nothing | Said::Unheld => Lacks::NONE,
                Said::None => Lacks::UNDEFINED,
            })
            .collect()
    }

    /// Adds to `left` what the value of `node`, no cast, may be, or be read of, with the steps from
    /// there to what `steps` lead to from it.
    fn ways_to(&mut self, node: Node, steps: &[Step], within: &Within, left: Ways<'_>) {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::Identifier => self.ways_to_name(node, steps, within, left),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let step = self.step_read(node);
                left(node.expression(ast), past(step, steps));
                let implicit = self.implicit();
                for getter in self.getters_run_by(node, &implicit) {
                    for value in given_back(ast, getter) {
                        left(value, steps.to_vec());
                    }
                }
            }
            SyntaxKind::ConditionalExpression => {
                left(node.when_true(ast), steps.to_vec());
                left(node.when_false(ast), steps.to_vec());
            }
            SyntaxKind::BinaryExpression => {
                let is_logical = matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::QuestionQuestionToken
                );
                let is_right = matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::CommaToken | SyntaxKind::EqualsToken
                );
                if is_logical {
                    left(node.left(ast), steps.to_vec());
                }
                if is_logical || is_right {
                    left(node.right(ast), steps.to_vec());
                }
            }
            SyntaxKind::ObjectLiteralExpression => ways_into_object(ast, node, steps, left),
            SyntaxKind::ArrayLiteralExpression => {
                let Some((_, rest)) = steps.split_first() else {
                    return;
                };
                for element in node.elements(ast).iter() {
                    if element.kind(ast) == SyntaxKind::SpreadElement {
                        left(element.expression(ast), past(Step::Element, rest));
                    } else if !rest.is_empty() {
                        left(element, rest.to_vec());
                    }
                }
            }
            SyntaxKind::CallExpression => self.ways_to_call(node, steps, left),
            // (`new Map(es)`, `new Set(xs)`.)
            SyntaxKind::NewExpression if node.argument_list(ast).is_some() => {
                let list = node.arguments(ast).first();
                if let (Some(list), Some((Step::Kept, rest))) = (list, steps.split_first())
                    && self.is_collection(node)
                {
                    let rest = if self.is_pairs(node) {
                        past(Step::Place(1), rest)
                    } else {
                        rest.to_vec()
                    };
                    left(list, past(Step::Element, &rest));
                }
            }
            _ => {}
        }
    }

    /// Whether `node`, a `Map` or a `Set`, is a `Map`.
    fn is_pairs(&mut self, node: Node) -> bool {
        self.type_of(node)
            .is_some_and(|ty| self.is_prelude_type(ty, &["Map", "ReadonlyMap"]))
    }

    /// `steps` from `node`, by what it holds where a loop goes over a `Map` or a `Set` itself.
    fn steps_of_kept(&mut self, node: Node, steps: Vec<Step>) -> Vec<Step> {
        match steps.as_slice() {
            [Step::Element, rest @ ..] if self.is_collection(node) => {
                if !self.is_pairs(node) {
                    past(Step::Kept, rest)
                } else if let [Step::Place(1), rest @ ..] = rest {
                    past(Step::Kept, rest)
                } else {
                    steps
                }
            }
            _ => steps,
        }
    }

    /// The functions of the program that give the value of the call `call`: of one of what its
    /// function is given (`g()`), each that the calls of the program give. None where such a call
    /// is not told of; empty where it is of no function of the program.
    fn functions_giving(&mut self, call: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        if let Some(functions) = self.functions_called(callee) {
            return Some(functions);
        }
        if is_function_like(ast, callee) {
            return Some(vec![callee]);
        }
        let is_given = callee.kind(ast) == SyntaxKind::Identifier
            && self.symbol_named(callee).is_some_and(|name| {
                let declaration = self.checker.sym(name).value_declaration;
                declaration.is_some() && declaration.kind(ast) == SyntaxKind::Parameter
            });
        if !is_given {
            return Some(Vec::new());
        }
        // (Of the whole program: what gives the value read need not be run by the guard.)
        let stores = self.stores_of_program();
        if stores.is_untold() || !self.pay(stores.calls.len() / 16) {
            return None;
        }
        let functions = stores.calls.iter().filter(|run| run.call == call);
        let functions: Vec<Node> = functions.map(|run| run.function).collect();
        Some(functions).filter(|functions| !functions.is_empty())
    }

    /// [`Self::ways_to`], of the value of the call `call`.
    fn ways_to_call(&mut self, call: Node, steps: &[Step], left: Ways<'_>) {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        if !self.is_builtin_member(callee) {
            for function in self.functions_giving(call).unwrap_or_default() {
                for value in given_back(ast, function) {
                    left(value, steps.to_vec());
                }
            }
            return;
        }
        let (Some(method), Some((_, rest))) = (method_of(ast, call), steps.split_first()) else {
            return;
        };
        let of = callee.expression(ast);
        let arguments = || call.arguments(ast).iter();
        if self.is_assign(call) {
            // (The first is what it gives, and it has the members of each.)
            for from in arguments() {
                left(from, steps.to_vec());
            }
        } else if method == "get" && self.is_collection(past_casts(ast, of)) {
            left(of, past(Step::Kept, steps));
        } else if method == "values" && self.is_collection(past_casts(ast, of)) {
            left(of, past(Step::Kept, rest));
        } else if method == "flat" && self.is_array_value(of) {
            left(of, past(Step::Element, &past(Step::Element, rest)));
        } else if GIVES_ONE.contains(&method) && self.is_array_value(of) {
            left(of, past(Step::Element, steps));
        } else if method == "from" && self.is_global(skip_parentheses(ast, of)) {
            if let Some(list) = arguments().next() {
                left(list, past(Step::Element, rest));
            }
        } else if (NEW_COPIES.contains(&method) || SAME.contains(&method))
            && self.is_array_value(of)
        {
            // (By which place, the call says; a list's elements are of one type.)
            left(of, past(Step::Element, rest));
            if method == "concat" {
                for list in arguments() {
                    left(list, past(Step::Element, rest));
                }
            }
        } else if matches!(method, "flatMap" | "map") && self.is_array_value(of) {
            // (What the function gives is an element, or, to `flatMap`, a list of them.)
            let gives_lists = method == "flatMap";
            let function = arguments().next().map(|one| skip_parentheses(ast, one));
            let functions = function
                .filter(|_| gives_lists || !rest.is_empty())
                .and_then(|one| self.functions_given(one));
            for function in functions.into_iter().flatten() {
                for value in given_back(ast, function) {
                    if gives_lists {
                        left(value, steps.to_vec());
                    }
                    if !rest.is_empty() && !(gives_lists && self.is_array_value(value)) {
                        left(value, rest.to_vec());
                    }
                }
            }
        }
    }

    /// [`Self::ways_to`], of the value of the name `name`.
    fn ways_to_name(&mut self, name: Node, steps: &[Step], within: &Within, left: Ways<'_>) {
        let ast = self.ast;
        let Some(symbol) = self.symbol_named(name) else {
            return;
        };
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return;
        }
        match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration if is_plain_name(ast, declaration) => {
                if let Some(statement) = loop_of(ast, declaration) {
                    if statement.kind(ast) == SyntaxKind::ForOfStatement {
                        left(statement.expression(ast), past(Step::Element, steps));
                    }
                } else if declaration.initializer(ast).is_some() {
                    left(declaration.initializer(ast), steps.to_vec());
                }
            }
            SyntaxKind::BindingElement => self.ways_to_part(declaration, steps, within, left),
            SyntaxKind::Parameter if is_plain_name(ast, declaration) => {
                self.ways_to_parameter(declaration, steps, within, left);
            }
            _ => {}
        }
        if self.checker.is_symbol_assigned(symbol) {
            for (value, mut way) in self.values_assigned(symbol, declaration) {
                way.extend_from_slice(steps);
                left(value, way);
            }
        }
    }

    /// What each assignment to the name `symbol` gives it, or is taken apart for it, with the steps
    /// from there.
    fn values_assigned(&mut self, symbol: SymbolId, declaration: Node) -> Vec<(Node, Vec<Step>)> {
        let ast = self.ast;
        let scope = outermost_of(ast, declaration)
            .unwrap_or_else(|| get_source_file_of_node(ast, declaration));
        if !is_plain_name(ast, declaration) || !self.pay_walk(scope) {
            return Vec::new();
        }
        let mut values = Vec::new();
        for used in uses_of(ast, scope, declaration.name(ast).text(ast)) {
            if is_assignment_target(ast, used) && self.is_name_of(used, symbol) {
                given_by_target(ast, used, &mut values);
            }
        }
        values
    }

    /// [`Self::ways_to`], of what the pattern of `declaration` gives its name.
    fn ways_to_part(&mut self, declaration: Node, steps: &[Step], within: &Within, left: Ways<'_>) {
        let ast = self.ast;
        let mut steps = steps.to_vec();
        let mut whole = declaration;
        while whole.kind(ast) == SyntaxKind::BindingElement {
            if whole.dot_dot_dot_token(ast).is_some() {
                // (The rest has what the whole has, but at other places.)
                if let Some(first @ Step::Place(_)) = steps.first_mut() {
                    *first = Step::Element;
                }
            } else {
                let Some((name, place)) = part_named(ast, whole) else {
                    return;
                };
                let step = place.map_or(Step::Member(name), Step::Place);
                if whole.initializer(ast).is_some() {
                    left(whole.initializer(ast), steps.clone());
                }
                steps = past(step, &steps);
            }
            whole = whole.parent(ast).parent(ast);
        }
        if whole.kind(ast) == SyntaxKind::Parameter {
            self.ways_to_parameter(whole, &steps, within, left);
            return;
        }
        if whole.initializer(ast).is_some() {
            left(whole.initializer(ast), steps);
        } else if let Some(statement) =
            loop_of(ast, whole).filter(|one| one.kind(ast) == SyntaxKind::ForOfStatement)
        {
            left(statement.expression(ast), past(Step::Element, &steps));
        }
    }

    /// [`Self::ways_to`], of what the calls that the guard runs give the parameter `parameter`.
    /// (Of the guard's own, its caller gives what its type says.)
    fn ways_to_parameter(
        &mut self,
        parameter: Node,
        steps: &[Step],
        within: &Within,
        left: Ways<'_>,
    ) {
        let ast = self.ast;
        let function = parameter.parent(ast);
        if parameter.initializer(ast).is_some() {
            left(parameter.initializer(ast), steps.to_vec());
        }
        let Some(place) = place_of(ast, function, parameter) else {
            return;
        };
        if let Some((list, at)) = self.listed_for(function)
            && at.checked_sub(1) == Some(place)
        {
            left(list, past(Step::Element, steps));
        }
        let is_rest = parameter.dot_dot_dot_token(ast).is_some();
        let stores = self.stores_of(within);
        // (A name says the same at each call that is given it.)
        let mut named: FxHashSet<SymbolId> = FxHashSet::default();
        if !self.pay(stores.calls.len() / 16) {
            // (What is left to ask of is not paid for either.)
            left(parameter, Vec::new());
            return;
        }
        for run in stores.calls.iter() {
            let arguments = &run.arguments;
            if run.function != function {
                continue;
            }
            if is_rest {
                let Some((_, rest)) = steps.split_first().filter(|(_, rest)| !rest.is_empty())
                else {
                    continue;
                };
                for &argument in arguments.iter().skip(place) {
                    left(argument, rest.to_vec());
                }
            } else if let Some(&argument) = arguments.get(place)
                && argument.kind(ast) != SyntaxKind::SpreadElement
                && self
                    .symbol_named(argument)
                    .is_none_or(|name| named.insert(name))
            {
                left(argument, steps.to_vec());
            }
        }
    }
}

/// The way to what `stored` puts, with `steps` from there, where its text does not say it: by a name,
/// a member or a call, or within a literal.
fn way_to_put(ast: &Ast, stored: Stored, steps: &[Step]) -> Option<(Node, Vec<Step>)> {
    match stored {
        Stored::Value(value) => {
            let is_literal = matches!(
                past_casts(ast, value).kind(ast),
                SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
            );
            (!is_literal || steps.len() > 1).then(|| (value, steps.to_vec()))
        }
        Stored::ElementOf(of) => Some((of, past(Step::Element, steps))),
        Stored::Member(of, name) => Some((of, past(Step::Member(name), steps))),
        Stored::EachOf(_)
        | Stored::Typed(_)
        | Stored::Nothing
        | Stored::Taken(_)
        | Stored::HoleOf(_) => None,
    }
}

/// Adds to `values` each value that an assignment gives its target `used`, in a pattern or a loop
/// too, with the steps from there: a default of the pattern, and what is taken apart.
fn given_by_target(ast: &Ast, used: Node, values: &mut Vec<(Node, Vec<Step>)>) {
    let mut steps = Vec::new();
    let mut at = used;
    loop {
        let around = at.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ShorthandPropertyAssignment => {
                // (`({ q = e } = z)`.)
                let default = around.object_assignment_initializer(ast);
                if default.is_some() {
                    values.push((default, steps.clone()));
                }
                steps = past(Step::Member(around.name(ast).text_name(ast)), &steps);
                at = around.parent(ast);
            }
            SyntaxKind::PropertyAssignment if around.initializer(ast) == at => {
                let name = around.name(ast);
                if name.kind(ast) != SyntaxKind::Identifier {
                    return;
                }
                steps = past(Step::Member(name.text_name(ast)), &steps);
                at = around.parent(ast);
            }
            SyntaxKind::ArrayLiteralExpression => {
                let Some(place) = around.elements(ast).iter().position(|one| one == at) else {
                    return;
                };
                steps = past(Step::Place(place), &steps);
                at = around;
            }
            // (The rest has what the whole has, at other places.)
            SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment => {
                if let Some(first @ Step::Place(_)) = steps.first_mut() {
                    *first = Step::Element;
                }
                at = around.parent(ast);
            }
            SyntaxKind::BinaryExpression if around.left(ast) == at => {
                values.push((around.right(ast), steps.clone()));
                let is_default = matches!(
                    around.parent(ast).kind(ast),
                    SyntaxKind::ArrayLiteralExpression | SyntaxKind::PropertyAssignment
                ) && is_assignment_target(ast, around.parent(ast));
                if !is_default {
                    return;
                }
                at = around;
            }
            SyntaxKind::ForOfStatement if around.initializer(ast) == at => {
                values.push((around.expression(ast), past(Step::Element, &steps)));
                return;
            }
            _ if is_written_on(ast, around) => at = around,
            _ => return,
        }
    }
}

/// Whether `declaration` declares one name.
fn is_plain_name(ast: &Ast, declaration: Node) -> bool {
    declaration.name(ast).kind(ast) == SyntaxKind::Identifier
}

/// Adds to `left` what the object literal `node` is written with where `steps` lead, or spreads.
fn ways_into_object(ast: &Ast, node: Node, steps: &[Step], left: Ways<'_>) {
    let Some((&first, rest)) = steps.split_first() else {
        return;
    };
    for member in node.properties(ast).iter() {
        match member.kind(ast) {
            SyntaxKind::SpreadAssignment => left(member.expression(ast), steps.to_vec()),
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment
                if !rest.is_empty() =>
            {
                let name = member.name(ast);
                let is_other = matches!(
                    name.kind(ast),
                    SyntaxKind::Identifier | SyntaxKind::StringLiteral
                ) && matches!(first, Step::Member(of) if of != name.text_name(ast));
                if !is_other {
                    let value = if member.kind(ast) == SyntaxKind::PropertyAssignment {
                        member.initializer(ast)
                    } else {
                        name
                    };
                    left(value, rest.to_vec());
                }
            }
            _ => {}
        }
    }
}
