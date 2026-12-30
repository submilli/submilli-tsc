//! What a text of a key reads of the value of an `Object.assign` with a
//! `Record` (I-2757, I-2758; D-1666).
//!
//! TypeScript has a text that is put together there, `` r[`x${i}`] ``, of the
//! type of its parts: `` `x${string}` ``, or the literal that a test or a constant
//! leaves. That names few of the value's members or none, and so the read is of
//! the signature alone, though a write by another key, `r[j] = r[k]`, may have put
//! what a member holds there (`written_records`). So such a read is of what a
//! `string` key reads (row `object-assign-record-source`, O-596) where one of
//! the program's writes may have: one onto a value that the read may be of, by a
//! key that may be the same, of what a key reads. Of every other it stays
//! TypeScript's, as no value is of another type there.
//!
//! What is written may be such a read itself (`` r[`x${i}`] = r[`x${i - 1}`] ``):
//! it is of the wider type only where a third write makes it so, which is looked
//! for from read to write to read.
//!
//! The writes and where their values go are told by the program's text, and what
//! is written by its type, where that may be asked for: the read may be what the
//! type is inferred from. Where it may not, the text decides; and where that does
//! not tell either, the read is of the wider type, and the program is checked
//! again once that is told (`told_again`).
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

use super::held_reads::{GivenValue, NODES_OF_A_SOURCE, skip_outer_expressions};
use super::inferred_from::by_two_names;
use super::record_uses::{Followed, lone_spread};
use super::written_records::{Steps, Writing, writing_of};
use crate::prelude::*;

/// What every key that an expression gives has at one end, by its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge<'a> {
    /// These characters, or none that are told.
    Text(&'a str),
    /// A number's text.
    Number,
}

impl Edge<'_> {
    /// Whether a key that `self` tells of may have what `other` tells at `end` too.
    fn may_meet(self, other: Self, end: End) -> bool {
        match (self, other) {
            (Self::Number, Self::Number) => true,
            (Self::Number, Self::Text(text)) | (Self::Text(text), Self::Number) => {
                // (`Infinity` and `NaN` are numbers' too.)
                let at_the_end = match end {
                    End::First => text.chars().next(),
                    End::Last => text.chars().next_back(),
                };
                let others = match end {
                    End::First => "-IN",
                    End::Last => "yN",
                };
                at_the_end.is_none_or(|one| one.is_ascii_digit() || others.contains(one))
            }
            (Self::Text(a), Self::Text(b)) => match end {
                End::First => a.starts_with(b) || b.starts_with(a),
                End::Last => a.ends_with(b) || b.ends_with(a),
            },
        }
    }
}

/// An end of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    First,
    Last,
}

/// What every key that an expression gives begins and ends with.
#[derive(Debug, Clone, Copy)]
struct Ends<'a> {
    first: Edge<'a>,
    last: Edge<'a>,
}

impl Ends<'_> {
    /// Whether a key of these may be one of `other`.
    fn may_meet(self, other: Self) -> bool {
        self.first.may_meet(other.first, End::First) && self.last.may_meet(other.last, End::Last)
    }
}

/// A write by a key that may give a value what a key reads.
#[derive(Debug)]
struct KeyWrite {
    access: Node,
    /// What is written; none where that is not told.
    given: Option<GivenValue>,
    /// What is written where that is `undefined`: the default of the place in a
    /// pattern.
    default: Option<Node>,
}

/// The writes by a key onto one variable.
#[derive(Debug)]
struct WritesOfAName {
    name: SymbolId,
    writes: Vec<KeyWrite>,
}

/// An access by a text of a key that the check asked about.
#[derive(Debug, Clone, Copy)]
struct AskedText {
    /// The type of the value that it is of.
    held: TypeId,
    /// Whether it was ever taken to meet a key's write.
    is_of_a_write: bool,
}

/// What is known of the program's texts of keys.
#[derive(Debug, Default)]
pub(super) struct TextsOfKeys {
    /// By a source, the writes by a key onto its variables.
    writes: Option<Rc<FxHashMap<Node, Vec<WritesOfAName>>>>,
    /// By an access, whether a key may have written more than TypeScript has
    /// there.
    answers: FxHashMap<Node, bool>,
    /// By an access, the other reads by a text that what is written there may be
    /// of; none where that is what a key reads.
    given: FxHashMap<Node, Option<Rc<[Node]>>>,
    /// By an access, the blocks of the constants whose new values it reads
    /// ([`Checker::blocks_of_what_is_read`]).
    blocks: FxHashMap<Node, Option<Rc<[Node]>>>,
    /// By a write of no other key's read, the reads by a text that its value may
    /// be of.
    texts_written: FxHashMap<Node, Rc<[Node]>>,
    /// By a variable and the name of a key, how many accesses have them
    /// ([`Checker::is_surely_wider`]).
    by_two_names: Option<Rc<FxHashMap<[SymbolId; 2], usize>>>,
    /// By a variable, where its values are made, with what they are copies of or
    /// without ([`Checker::places_of_values`]).
    places: FxHashMap<(SymbolId, bool), Option<Rc<Places>>>,
    /// Whether the type of what is written is being asked for: what that asks
    /// for in turn is told by the text, so that no answer waits for itself.
    is_asking: bool,
    /// How many reads by a text, and guards, are being told, each asked for by a
    /// type that the one before asks for.
    depth: usize,
    /// The accesses by a text that the check asked about.
    asked: FxIndexMap<Node, AskedText>,
    /// Whether one of them was taken to meet a write where that was not told.
    pub(super) is_guessed: bool,
    /// Whether what is written is taken for TypeScript's where its type is wider and
    /// that may come of a guess ([`Checker::texts_to_read_as_typescript`]).
    is_hopeful: bool,
}

impl TextsOfKeys {
    /// What is known of the same program where nothing is told yet but its
    /// writes.
    pub(super) fn of_the_same_writes(&self) -> Self {
        Self {
            writes: self.writes.clone(),
            ..Self::default()
        }
    }

    /// Has each of `accesses` be told to meet no write.
    pub(super) fn take_as_unmet(&mut self, accesses: impl IntoIterator<Item = Node>) {
        let answers = accesses.into_iter().map(|access| (access, false));
        self.answers.extend(answers);
    }
}

/// How many of these may each ask for a type that has the next: past it
/// none asks for a type that is not known, as what they are told by has no end
/// that TypeScript has.
const MAX_DEPTH: usize = 3;

/// The expressions that make some values.
type Places = FxHashSet<Node>;

/// What a write gives.
enum Given {
    /// What a key reads, of more than TypeScript's type.
    More,
    /// No more than these reads by a text of a key do.
    Texts(Rc<[Node]>),
}

/// The expressions of which the value of `value` is one: those of a choice.
fn parts_of_a_choice(ast: &Ast, value: Node) -> Vec<Node> {
    let mut found = Vec::new();
    // An explicit stack: a source nests as deep as the parser allows.
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match value.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => pending.push(value.expression(ast)),
            SyntaxKind::ConditionalExpression => {
                pending.extend([value.when_true(ast), value.when_false(ast)]);
            }
            SyntaxKind::BinaryExpression => match value.operator_token(ast).kind(ast) {
                SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::AmpersandAmpersandToken => {
                    pending.extend([value.left(ast), value.right(ast)]);
                }
                SyntaxKind::CommaToken | SyntaxKind::EqualsToken => pending.push(value.right(ast)),
                _ => found.push(value),
            },
            _ => found.push(value),
        }
    }
    found
}

/// Whether the access `node` is by a key that is a text put together there.
pub(super) fn is_by_a_text(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::ElementAccessExpression
        && skip_parentheses(ast, node.argument_expression(ast)).kind(ast)
            == SyntaxKind::TemplateExpression
}

impl<'a> Checker<'a> {
    /// Whether the access `node`, by a text of a key, of a value of the type
    /// `held`, may meet what a key's write put there that is of more than the
    /// signature. Not where the access is by another key.
    pub(super) fn may_be_of_a_write(&mut self, node: Node, held: TypeId) -> bool {
        let ast = self.ast;
        if !is_by_a_text(ast, node) {
            return false;
        }
        if let Some(&known) = self.typed_facts.object_assign.texts.answers.get(&node) {
            return known;
        }
        let depth = self.typed_facts.object_assign.texts.depth;
        self.typed_facts.object_assign.texts.depth = depth.saturating_add(1);
        let is_of_a_write = self.is_met_by_a_write(node, held);
        self.typed_facts.object_assign.texts.depth = depth;
        is_of_a_write
    }

    /// [`Self::may_be_of_a_write`], of a read that is given its type by it now:
    /// what is told later goes by that type, as others may be inferred from it.
    pub(super) fn is_read_of_a_write(&mut self, node: Node, held: TypeId) -> bool {
        let is_of_a_write = self.is_text_of_a_write(node, held);
        if is_of_a_write {
            let answers = &mut self.typed_facts.object_assign.texts.answers;
            answers.insert(node, true);
        }
        is_of_a_write
    }

    /// [`Self::may_be_of_a_write`], of an access whose type goes by it now, which is
    /// noted for the question whether the check stands (`told_again`).
    pub(super) fn is_text_of_a_write(&mut self, node: Node, held: TypeId) -> bool {
        if !is_by_a_text(self.ast, node) {
            return false;
        }
        let is_of_a_write = self.may_be_of_a_write(node, held);
        let texts = &mut self.typed_facts.object_assign.texts;
        texts.is_guessed |= is_of_a_write && !texts.answers.contains_key(&node);
        let asked = texts.asked.entry(node).or_insert(AskedText {
            held,
            is_of_a_write,
        });
        asked.held = held;
        asked.is_of_a_write |= is_of_a_write;
        is_of_a_write
    }

    /// Of the accesses that the check of `before` took to meet a write, those
    /// that may meet none, asked once the check is over: where only the type of what
    /// is written says so, that may be wider as a guess made it, which the next
    /// check tells.
    pub(super) fn texts_to_read_as_typescript(&mut self, before: &TextsOfKeys) -> Vec<Node> {
        self.typed_facts.object_assign.texts.is_hopeful = true;
        let mut found = Vec::new();
        for (&access, asked) in &before.asked {
            if asked.is_of_a_write && !self.may_be_of_a_write(access, asked.held) {
                found.push(access);
            }
        }
        self.typed_facts.object_assign.texts.is_hopeful = false;
        found
    }

    /// Whether the access `text`, by a text, that the check of `before` was given
    /// as one that meets no write meets one by the types that it found.
    pub(super) fn is_met_after_all(&mut self, text: Node, before: &TextsOfKeys) -> bool {
        let asked = before.asked.get(&text);
        asked.is_some_and(|asked| self.may_be_of_a_write(text, asked.held))
    }

    /// Whether the check of `node`, a function or an expression, may be asked for
    /// here though a type is being inferred, or a call resolved. Not while a type
    /// predicate is: what is told of the function then would be kept.
    fn may_be_checked_now(&mut self, node: Node) -> bool {
        self.typed_facts.object_assign.texts.depth <= MAX_DEPTH
            && self.typed_facts.object_assign.guards_in_progress.is_empty()
            && self.is_checked_apart(node)
            && !self.is_of_a_call_in_progress(node)
    }

    /// The type predicate that TypeScript infers for `function`, which is noted
    /// meanwhile (D-1668).
    pub(crate) fn hook_predicate_from_body(&mut self, function: Node) -> TypePredicateId {
        self.typed_facts
            .object_assign
            .guards_in_progress
            .push(function);
        let predicate = self.get_type_predicate_from_body(function);
        self.typed_facts.object_assign.guards_in_progress.pop();
        predicate
    }

    /// The type of the expression `node`, by its check, which is made now where
    /// that may be asked for here.
    pub(super) fn type_checked_now(&mut self, node: Node) -> Option<TypeId> {
        if let Some(facts) = self.typed_facts.last_checked(node) {
            return Some(facts.ty);
        }
        if !self.may_be_checked_now(node) {
            return None;
        }
        let depth = self.typed_facts.object_assign.texts.depth;
        self.typed_facts.object_assign.texts.depth = depth.saturating_add(1);
        let ty = self.check_expression_cached(node);
        self.typed_facts.object_assign.texts.depth = depth;
        Some(ty)
    }

    /// Whether TypeScript infers a type predicate for `function`; none where that
    /// may not be asked for here. (What the function does may ask for the next one
    /// of another: [`MAX_DEPTH`].)
    pub(super) fn is_inferred_a_guard(&mut self, function: Node) -> Option<bool> {
        if !self.may_be_checked_now(function) {
            return None;
        }
        let depth = self.typed_facts.object_assign.texts.depth;
        self.typed_facts.object_assign.texts.depth = depth.saturating_add(1);
        let signature = self.get_signature_from_declaration(function);
        let predicate = self.get_type_predicate_of_signature(signature);
        self.typed_facts.object_assign.texts.depth = depth;
        Some(predicate.is_some())
    }

    /// [`Self::may_be_of_a_write`], from read to write to read.
    fn is_met_by_a_write(&mut self, node: Node, held: TypeId) -> bool {
        let mut is_final = true;
        // By a read, the one whose write gives it.
        let mut given_to: FxHashMap<Node, Option<Node>> = FxHashMap::default();
        given_to.insert(node, None);
        let mut pending = vec![node];
        while let Some(text) = pending.pop() {
            let mut is_more = false;
            match self.typed_facts.object_assign.texts.answers.get(&text) {
                Some(false) => continue,
                Some(true) => is_more = true,
                None => {
                    let own = if text == node {
                        Some(held)
                    } else {
                        self.type_of_the_object(text)
                    };
                    match self.given_where_a_text_reads(text, own, &mut is_final) {
                        Some(given) => {
                            for &other in given.iter() {
                                if !given_to.contains_key(&other) {
                                    given_to.insert(other, Some(text));
                                    pending.push(other);
                                }
                            }
                        }
                        None => is_more = true,
                    }
                }
            }
            if is_more {
                // (So is each that is given it from there.)
                let answers = &mut self.typed_facts.object_assign.texts.answers;
                let mut told = is_final.then_some(text);
                while let Some(text) = told {
                    answers.insert(text, true);
                    told = given_to.get(&text).copied().flatten();
                }
                return true;
            }
        }
        let answers = &mut self.typed_facts.object_assign.texts.answers;
        answers.extend(given_to.into_keys().map(|text| (text, false)));
        false
    }

    /// [`Self::given_to_a_text`], of every name of the source; found once, where
    /// it is told.
    fn given_where_a_text_reads(
        &mut self,
        text: Node,
        own: Option<TypeId>,
        is_final: &mut bool,
    ) -> Option<Rc<[Node]>> {
        if let Some(known) = self.typed_facts.object_assign.texts.given.get(&text) {
            return known.clone();
        }
        let writes = self.writes_by_keys_onto_names();
        let mut is_told = true;
        let mut found = Some(Vec::new());
        for onto in writes
            .get(&get_source_file_of_node(self.ast, text))
            .into_iter()
            .flatten()
        {
            match (
                &mut found,
                self.given_to_a_text((text, own), onto, &mut is_told),
            ) {
                (Some(found), Some(given)) => found.extend(given),
                _ => {
                    found = None;
                    break;
                }
            }
        }
        let found: Option<Rc<[Node]>> = found.map(Into::into);
        if is_told {
            let known = &mut self.typed_facts.object_assign.texts.given;
            known.insert(text, found.clone());
        } else {
            *is_final = false;
        }
        found
    }

    /// The other reads by a text that what `onto` writes where the access `text`
    /// reads may be of; none where one writes what a key reads. (`is_final` is
    /// made false where what is not told now decides that.)
    fn given_to_a_text(
        &mut self,
        (text, own): (Node, Option<TypeId>),
        onto: &WritesOfAName,
        is_final: &mut bool,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let ends = self.ends_of(text.argument_expression(ast));
        let mut writes = Vec::new();
        for write in &onto.writes {
            let written = self.ends_of(write.access.argument_expression(ast));
            if ends.may_meet(written) && !self.is_read_before(text, write.access) {
                writes.push(write);
            }
        }
        if writes.is_empty() || self.is_of_other_values(text, onto.name) {
            return Some(Vec::new());
        }
        // (The type of the name may be what is being inferred: where the text
        // reads its value, that is of the type `own`.)
        let is_told = self.may_be_asked_by_a_text(onto.name);
        let held = if is_told {
            let held = self.get_type_of_symbol(onto.name);
            Some(self.get_non_nullable_type(held))
        } else {
            own
        };
        let Some(held) = held else {
            *is_final = false;
            return None;
        };
        let of_the_value = match self.followed_from(onto.name, held, is_told) {
            Followed::ToAReader => return Some(Vec::new()),
            Followed::ToKeys(texts) if !texts.contains(&text) => return Some(Vec::new()),
            Followed::ToKeys(texts) => Some(texts),
            Followed::NotTold => {
                *is_final = false;
                None
            }
        };
        let mut texts = Vec::new();
        for write in writes {
            match self.given_by(write, (held, of_the_value.as_deref()), is_final) {
                Given::More => return None,
                Given::Texts(given) => texts.extend(given.iter()),
            }
        }
        Some(texts)
    }

    /// What `write` gives a value of the type `held`, which `of_the_value` read by
    /// a text of a key.
    fn given_by(
        &mut self,
        write: &KeyWrite,
        (held, of_the_value): (TypeId, Option<&FxHashSet<Node>>),
        is_final: &mut bool,
    ) -> Given {
        let ast = self.ast;
        let known = &self.typed_facts.object_assign.texts.texts_written;
        if let Some(known) = known.get(&write.access) {
            return Given::Texts(Rc::clone(known));
        }
        let Some(given) = &write.given else {
            return Given::More;
        };
        let mut texts = Vec::new();
        let values = given.values.iter().map(|&value| (value, given.is_alone));
        for (value, is_alone) in values.chain(write.default.map(|value| (value, true))) {
            for part in parts_of_a_choice(ast, value) {
                if let Some(read) = self.texts_given_by(part, (held, of_the_value)) {
                    texts.extend(read);
                    continue;
                }
                // (Of a part of a pattern's value the type is not that of what is
                // written.)
                let ty = is_alone.then(|| self.type_of_a_source(part));
                let Some(ty) = ty.flatten() else {
                    *is_final = false;
                    return Given::More;
                };
                let ty = self.get_non_nullable_type(ty);
                let written = self.type_of_the_signature(held);
                if written.is_some_and(|written| self.is_type_assignable_to(ty, written)) {
                    continue;
                }
                if !self.typed_facts.object_assign.texts.is_hopeful || self.is_surely_wider(part) {
                    return Given::More;
                }
            }
        }
        let texts: Rc<[Node]> = texts.into();
        let known = &mut self.typed_facts.object_assign.texts.texts_written;
        known.insert(write.access, Rc::clone(&texts));
        Given::Texts(texts)
    }

    /// Whether `part` is what another key reads, of its whole type, which no guess
    /// makes. An assignment or a test may narrow a read to a type that is one's, or
    /// leave it whole as a guess made it an error's `any`: so it is only where the
    /// source has the variable by this name of a key nowhere else.
    fn is_surely_wider(&mut self, part: Node) -> bool {
        let ast = self.ast;
        if part.kind(ast) != SyntaxKind::ElementAccessExpression
            || is_by_a_text(ast, part)
            || !self.is_wider_read(part)
        {
            return false;
        }
        // (TypeScript narrows no read by another key.)
        let key = skip_outer_expressions(ast, part.argument_expression(ast));
        key.kind(ast) != SyntaxKind::Identifier
            || by_two_names(ast, part).is_some_and(|names| {
                let names = names.map(|name| self.get_resolved_symbol(name));
                self.accesses_by_two_names().get(&names) == Some(&1)
            })
    }

    /// How often the program has each variable's element by each name of a key:
    /// read once.
    fn accesses_by_two_names(&mut self) -> Rc<FxHashMap<[SymbolId; 2], usize>> {
        if let Some(known) = &self.typed_facts.object_assign.texts.by_two_names {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut found: FxHashMap<[SymbolId; 2], usize> = FxHashMap::default();
        for &access in &self.names_of_program().by_two_names {
            if let Some(names) = by_two_names(ast, access) {
                let names = names.map(|name| self.get_resolved_symbol(name));
                let count = found.entry(names).or_default();
                *count = count.saturating_add(1);
            }
        }
        let found = Rc::new(found);
        self.typed_facts.object_assign.texts.by_two_names = Some(Rc::clone(&found));
        found
    }

    /// The reads by a text of a key that `part` may be, written onto a value of
    /// the type `held` that has the accesses `of_the_value`; none where it may be
    /// another read whose type is wider than TypeScript's, or one of these may
    /// name a member: that is of the member's type in TypeScript too.
    fn texts_given_by(
        &mut self,
        part: Node,
        (held, of_the_value): (TypeId, Option<&FxHashSet<Node>>),
    ) -> Option<Vec<Node>> {
        let texts = self.texts_read_in(&[part])?;
        for &text in &texts {
            let held = if of_the_value.is_some_and(|of| of.contains(&text)) {
                held
            } else {
                self.type_of_the_object(text)?
            };
            if self.may_name(text, held) {
                return None;
            }
        }
        Some(texts)
    }

    /// The type of the signature of a `string` that the type `held` has.
    fn type_of_the_signature(&mut self, held: TypeId) -> Option<TypeId> {
        let info = self.get_index_info_of_type(held, self.string_type);
        info.is_some().then(|| self.index_info(info).value_type)
    }

    /// The type of the variable that the access `text` reads, where it is one whose
    /// type may be asked for.
    fn type_of_the_object(&mut self, text: Node) -> Option<TypeId> {
        let object = skip_parentheses(self.ast, text.expression(self.ast));
        if object.kind(self.ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.get_resolved_symbol(object);
        self.may_be_asked_by_a_text(symbol).then(|| {
            let held = self.get_type_of_symbol(symbol);
            self.get_non_nullable_type(held)
        })
    }

    /// Whether the type of the variable `symbol` may be asked for
    /// ([`Self::may_be_asked`]) where a read by a text is being told, whose own
    /// type another may be waiting for.
    pub(super) fn may_be_asked_by_a_text(&mut self, symbol: SymbolId) -> bool {
        self.is_told(symbol)
            || self.typed_facts.object_assign.texts.depth <= MAX_DEPTH && self.may_be_asked(symbol)
    }

    /// Whether what the access `text` reads is made, and copied of what is made,
    /// at other places than each value of the variable `name`: a function that makes
    /// one makes another at each call.
    fn is_of_other_values(&mut self, text: Node, name: SymbolId) -> bool {
        let ast = self.ast;
        let object = skip_parentheses(ast, text.expression(ast));
        let read = if object.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.get_resolved_symbol(object);
            self.places_of_a_name(symbol, true)
        } else {
            self.places_of(object, true)
        };
        let Some(read) = read else {
            return false;
        };
        let written = self.places_of_a_name(name, false);
        written.is_some_and(|written| written.is_disjoint(&read))
    }

    /// [`Self::places_of`], of the variable `name`, found once.
    fn places_of_a_name(&mut self, name: SymbolId, with_copied: bool) -> Option<Rc<Places>> {
        let known = &self.typed_facts.object_assign.texts.places;
        if let Some(known) = known.get(&(name, with_copied)) {
            return known.clone();
        }
        let values = self.values_of_a_variable(name, &mut Steps::default());
        let found = values.and_then(|values| self.places_of_values(values, with_copied));
        let known = &mut self.typed_facts.object_assign.texts.places;
        known.insert((name, with_copied), found.clone());
        found
    }

    fn places_of(&mut self, value: Node, with_copied: bool) -> Option<Rc<Places>> {
        self.places_of_values(vec![value], with_copied)
    }

    /// The expressions that make the values that `values` may be: a call that
    /// makes a new one, or a copy, and what that is of (`with_copied`). None where
    /// one is not told.
    fn places_of_values(&mut self, values: Vec<Node>, with_copied: bool) -> Option<Rc<Places>> {
        let ast = self.ast;
        let mut found = Places::default();
        let mut names = FxHashSet::default();
        let mut steps = Steps::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut pending = values;
        while let Some(value) = pending.pop() {
            if !steps.step() {
                return None;
            }
            let value = skip_parentheses(ast, value);
            match value.kind(ast) {
                SyntaxKind::ConditionalExpression => {
                    pending.extend([value.when_true(ast), value.when_false(ast)]);
                }
                SyntaxKind::ObjectLiteralExpression => {
                    let copied = lone_spread(ast, value)?;
                    found.insert(value);
                    pending.extend(with_copied.then_some(copied));
                }
                SyntaxKind::CallExpression if self.makes_a_new_value(value) => {
                    found.insert(value);
                }
                SyntaxKind::CallExpression => {
                    let (given, _) = self.value_of_a_call(value)?;
                    pending.push(value.contains(ast, given).then_some(given)?);
                }
                SyntaxKind::Identifier => {
                    let name = self.get_resolved_symbol(value);
                    if names.insert(name) {
                        pending.extend(self.values_of_a_variable(name, &mut steps)?);
                    }
                }
                _ => return None,
            }
        }
        Some(Rc::new(found))
    }

    /// Whether the text of the access `text` may be the name of a member of the
    /// type `held` whose own type is more than the signature's.
    fn may_name(&mut self, text: Node, held: TypeId) -> bool {
        let ast = self.ast;
        let ends = self.ends_of(text.argument_expression(ast));
        let Some(value) = self.type_of_the_signature(held) else {
            return true;
        };
        self.get_properties_of_type(held)
            .into_iter()
            .any(|property| {
                let name = self.sym(property).name;
                let name = Edge::Text(ast.names.text(&name));
                let name = Ends {
                    first: name,
                    last: name,
                };
                self.is_named_by_keys_of_type(property) && ends.may_meet(name) && {
                    let member = self.get_type_of_symbol(property);
                    !self.is_type_assignable_to(member, value)
                }
            })
    }

    /// What every key that `key` gives has at its ends.
    fn ends_of(&mut self, key: Node) -> Ends<'a> {
        Ends {
            first: self.edge_of(key, End::First),
            last: self.edge_of(key, End::Last),
        }
    }

    /// What every text that `key` gives has at `end`, as far as it is a literal's
    /// or a number's.
    fn edge_of(&mut self, key: Node, end: End) -> Edge<'a> {
        let ast = self.ast;
        let mut at = key;
        loop {
            at = skip_outer_expressions(ast, at);
            match at.kind(ast) {
                SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                    return Edge::Text(at.text(ast));
                }
                SyntaxKind::TemplateExpression => {
                    let spans = at.template_spans(ast).nodes(ast);
                    let (text, part) = match end {
                        End::First => (Some(at.head(ast)), spans.first()),
                        End::Last => {
                            let last = spans.last();
                            (last.map(|span| span.literal(ast)), last)
                        }
                    };
                    let text = text.map_or("", |text| text.text(ast));
                    let Some(part) = part.filter(|_| text.is_empty()) else {
                        return Edge::Text(text);
                    };
                    at = part.expression(ast);
                }
                // (Beside a text, `+` joins: of a number and a number it is one.)
                SyntaxKind::BinaryExpression
                    if at.operator_token(ast).kind(ast) == SyntaxKind::PlusToken =>
                {
                    at = match end {
                        End::First => at.left(ast),
                        End::Last => at.right(ast),
                    };
                }
                _ if self.is_a_number(at) => return Edge::Number,
                _ => return Edge::Text(""),
            }
        }
    }

    /// Whether the expression `node` is a number, by its check, where that is
    /// done, or by its text.
    fn is_a_number(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) == SyntaxKind::Identifier && self.may_be_read_unassigned(node) {
            return false;
        }
        if let Some(facts) = self.typed_facts.last_checked(node) {
            let ty = facts.ty;
            return self.is_type_assignable_to_kind(ty, TypeFlags::NUMBER_LIKE);
        }
        let is_literal =
            |node: Node| node.is_some() && node.kind(ast) == SyntaxKind::NumericLiteral;
        if node.kind(ast) != SyntaxKind::Identifier {
            return is_literal(node);
        }
        let symbol = self.get_resolved_symbol(node);
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil()
            || !matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
            )
        {
            return false;
        }
        let ty = declaration.type_(ast);
        if ty.is_some() {
            let is_optional = declaration.kind(ast) == SyntaxKind::Parameter
                && declaration.question_token(ast).is_some();
            ty.kind(ast) == SyntaxKind::NumberKeyword && !is_optional
        } else {
            is_literal(declaration.initializer(ast))
        }
    }

    /// Whether the variable that the identifier `node` names may have no value yet
    /// where the check does not tell so: in a function of its own.
    fn may_be_read_unassigned(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let symbol = self.get_resolved_symbol(node);
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() || declaration.kind(ast) != SyntaxKind::VariableDeclaration {
            return false;
        }
        let statement = declaration.parent(ast).parent(ast);
        let is_given = declaration.initializer(ast).is_some()
            || matches!(
                statement.kind(ast),
                SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
            );
        // (A `let` or a `const` is read after its initializer, or not at all.)
        let is_of_a_block =
            get_combined_node_flags(ast, declaration).intersects(NodeFlags::BLOCK_SCOPED);
        if is_given && is_of_a_block {
            return false;
        }
        get_containing_function(ast, node) != get_containing_function(ast, declaration)
    }

    /// The type of what is written, `source`: that of its check, or of one that
    /// is made now, before its place, where nothing that is in progress may be
    /// asked for by it.
    fn type_of_a_source(&mut self, source: Node) -> Option<TypeId> {
        if self.typed_facts.object_assign.texts.is_asking {
            return self.typed_facts.last_checked(source).map(|facts| facts.ty);
        }
        self.typed_facts.object_assign.texts.is_asking = true;
        let ty = self.type_checked_now(source);
        self.typed_facts.object_assign.texts.is_asking = false;
        ty
    }

    /// Whether the check of `source` may be a part of that of a call: a call
    /// around it or in it is being resolved, or a parameter of a function around
    /// it has the type that a call gives it. (Past [`NODES_OF_A_SOURCE`] it may
    /// be.)
    fn is_of_a_call_in_progress(&self, source: Node) -> bool {
        let ast = self.ast;
        let mut around = source.parent(ast);
        while around.is_some() {
            let is_given = is_function_like(ast, around)
                && around.parameters(ast).iter().any(|parameter| {
                    parameter.type_(ast).is_nil() && parameter.initializer(ast).is_nil()
                });
            if is_given || self.is_being_resolved(around) {
                return true;
            }
            around = around.parent(ast);
        }
        // An explicit stack: a source nests as deep as the parser allows.
        let mut pending = vec![source];
        let mut steps = 0_usize;
        while let Some(node) = pending.pop() {
            steps = steps.saturating_add(1);
            if steps > NODES_OF_A_SOURCE || self.is_being_resolved(node) {
                return true;
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// Whether the access `text` is done with before the write `write`, onto the
    /// value that it reads or another: the write comes later in each block of
    /// what it reads.
    fn is_read_before(&mut self, text: Node, write: Node) -> bool {
        let ast = self.ast;
        text.end(ast) <= write.pos(ast)
            && self.blocks_of_what_is_read(text).is_some_and(|blocks| {
                blocks
                    .iter()
                    .all(|&block| are_done_in_order(ast, block, text, write))
            })
    }

    /// [`Self::find_blocks_of_what_is_read`], found once.
    fn blocks_of_what_is_read(&mut self, text: Node) -> Option<Rc<[Node]>> {
        let known = &self.typed_facts.object_assign.texts.blocks;
        if let Some(known) = known.get(&text) {
            return known.clone();
        }
        let found = self.find_blocks_of_what_is_read(text).map(Into::into);
        let known = &mut self.typed_facts.object_assign.texts.blocks;
        known.insert(text, found.clone());
        found
    }

    /// The blocks of the variables that the access `text` reads the values of,
    /// where each is one that nothing assigns again and that an `Object.assign`
    /// made a new value for. (Past [`NODES_OF_A_SOURCE`] none is told.)
    fn find_blocks_of_what_is_read(&mut self, text: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut blocks = Vec::new();
        let mut seen = FxHashSet::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut pending = vec![text.expression(ast)];
        let mut steps = 0_usize;
        while let Some(value) = pending.pop() {
            steps = steps.saturating_add(1);
            if steps > NODES_OF_A_SOURCE {
                return None;
            }
            let value = skip_parentheses(ast, value);
            match value.kind(ast) {
                SyntaxKind::ConditionalExpression => {
                    pending.extend([value.when_true(ast), value.when_false(ast)]);
                }
                SyntaxKind::ObjectLiteralExpression => pending.push(lone_spread(ast, value)?),
                SyntaxKind::CallExpression => match self.value_of_a_call(value) {
                    Some((given, _)) if value.contains(ast, given) => pending.push(given),
                    _ => return None,
                },
                SyntaxKind::Identifier => {
                    let symbol = self.get_resolved_symbol(value);
                    if !seen.insert(symbol) {
                        continue;
                    }
                    let made = self.initializer_of_a_name(symbol)?;
                    if !self.is_never_assigned_again(symbol) {
                        return None;
                    }
                    if self.makes_a_new_value(made) {
                        let declaration = self.sym(symbol).value_declaration;
                        blocks.push(get_enclosing_block_scope_container(ast, declaration));
                    } else {
                        // (Another name is made in the block of the first.)
                        pending.push(made);
                    }
                }
                _ => return None,
            }
        }
        Some(blocks)
    }

    /// Whether the variable `symbol` is a `const`, or a `let` that nothing assigns:
    /// each run of its block has one of its own. (A `var` is its function's.)
    fn is_never_assigned_again(&mut self, symbol: SymbolId) -> bool {
        let declaration = self.sym(symbol).value_declaration;
        self.is_constant_variable(symbol)
            || declaration.is_some()
                && get_combined_node_flags(self.ast, declaration).intersects(NodeFlags::LET)
                && !self.is_symbol_assigned(symbol)
    }

    /// Whether `value` is an `Object.assign` onto a literal, or calls a function
    /// that returns one.
    fn makes_a_new_value(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let is_made = |checker: &mut Self, value: Node| {
            value.kind(ast) == SyntaxKind::CallExpression
                && checker.is_call_of_object_assign(value)
                && value.arguments(ast).iter().next().is_some_and(|target| {
                    let target = skip_parentheses(ast, target);
                    target.kind(ast) == SyntaxKind::ObjectLiteralExpression
                })
        };
        is_made(self, value)
            || value.kind(ast) == SyntaxKind::CallExpression
                && self
                    .function_of_a_callee(value.expression(ast))
                    .and_then(|function| self.returned_alone(function))
                    .is_some_and(|returned| is_made(self, returned))
    }

    /// The writes of the program by a key onto a variable, but those of an
    /// operator that makes what it writes of what it reads there: read once.
    fn writes_by_keys_onto_names(&mut self) -> Rc<FxHashMap<Node, Vec<WritesOfAName>>> {
        if let Some(known) = &self.typed_facts.object_assign.texts.writes {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let names = self.names_of_program();
        let mut found: FxHashMap<Node, FxIndexMap<SymbolId, Vec<KeyWrite>>> = FxHashMap::default();
        for &access in &names.written_by_key {
            let object = skip_parentheses(ast, access.expression(ast));
            if object.kind(ast) != SyntaxKind::Identifier {
                continue;
            }
            let given = match writing_of(ast, access) {
                None | Some(Writing::Number) => continue,
                Some(Writing::Choice) => Some(GivenValue {
                    values: vec![get_assignment_target(ast, access).right(ast)],
                    is_alone: true,
                }),
                Some(Writing::Value) => self.value_given_to(access),
            };
            let name = self.get_resolved_symbol(object);
            let of_the_source = found.entry(get_source_file_of_node(ast, access));
            let of_the_name = of_the_source.or_default().entry(name).or_default();
            of_the_name.push(KeyWrite {
                access,
                given,
                default: own_default(ast, access),
            });
        }
        let found = found.into_iter().map(|(file, names)| {
            let names = names.into_iter();
            let names = names.map(|(name, writes)| WritesOfAName { name, writes });
            (file, names.collect())
        });
        let found = Rc::new(found.collect());
        self.typed_facts.object_assign.texts.writes = Some(Rc::clone(&found));
        found
    }

    /// Whether the access `node` reads by a text of a key what an
    /// `Object.assign` made.
    pub(super) fn is_by_a_text_of_a_made_value(&mut self, node: Node) -> bool {
        is_by_a_text(self.ast, node) && {
            let object = node.expression(self.ast);
            self.is_a_made_value(object)
        }
    }
}

/// The default that a pattern has at its place `target`: `r[j] = 1` in
/// `[r[j] = 1] = xs`.
fn own_default(ast: &Ast, target: Node) -> Option<Node> {
    let mut at = target;
    let mut around = at.parent(ast);
    while around.is_some() && around.kind(ast) == SyntaxKind::ParenthesizedExpression {
        at = around;
        around = at.parent(ast);
    }
    (around.is_some()
        && around.kind(ast) == SyntaxKind::BinaryExpression
        && around.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && around.left(ast) == at
        && is_assignment_target(ast, around))
    .then(|| around.right(ast))
}

/// Whether `around` does what has `second` before what has `first`, which is
/// before it in the text: a pattern is given its value before its defaults are
/// asked for, and a `switch` asks for each of its cases before its `default` runs.
fn is_done_against_the_text(ast: &Ast, around: Node, first: Node, second: Node) -> bool {
    let has = |part: Node, node: Node| part.is_some() && part.contains(ast, node);
    match around.kind(ast) {
        SyntaxKind::VariableDeclaration | SyntaxKind::Parameter | SyntaxKind::BindingElement => {
            has(around.name(ast), first) && has(around.initializer(ast), second)
        }
        SyntaxKind::BinaryExpression => {
            let target = skip_parentheses(ast, around.left(ast));
            around.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                && matches!(
                    target.kind(ast),
                    SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
                )
                && has(target, first)
                && has(around.right(ast), second)
        }
        SyntaxKind::CaseBlock => {
            let clauses = around.clauses(ast).nodes(ast);
            clauses.iter().any(|clause| {
                clause.kind(ast) == SyntaxKind::DefaultClause && clause.contains(ast, first)
            }) && clauses.iter().any(|clause| {
                clause.kind(ast) == SyntaxKind::CaseClause && has(clause.expression(ast), second)
            })
        }
        _ => false,
    }
}

/// Whether `first`, which is before `second` in the text of `block`, is done
/// before it each time that the block runs: it is in no function or class of its
/// own, no loop has both, and a function that has the second is made after it. (A
/// function's declaration is there from the start.)
fn are_done_in_order(ast: &Ast, block: Node, first: Node, second: Node) -> bool {
    if block.is_nil() {
        return false;
    }
    for node in [first, second] {
        let mut around = node.parent(ast);
        while around != block {
            if around.is_nil() {
                return false;
            }
            let is_apart = if node == first {
                is_function_like(ast, around) || is_class_like(ast, around)
            } else {
                around.kind(ast) == SyntaxKind::FunctionDeclaration
            };
            let is_repeated = is_iteration_statement(ast, around, false)
                && around.contains(ast, first)
                && around.contains(ast, second);
            if is_apart || is_repeated || is_done_against_the_text(ast, around, first, second) {
                return false;
            }
            around = around.parent(ast);
        }
    }
    true
}
