//! Where the value of an `Object.assign` with a `Record` goes (I-2577, I-2697;
//! D-1629, D-1647): whether anyone reads it by TypeScript's signature.
//!
//! The value holds the call's named members too, and its signature is the
//! `Record`'s, `[key: string]: number` (row `object-assign-record-source`,
//! O-596). A key read of the call's own type is of the members' types as well;
//! one by a `Record<string, number>` that the value is given to is a `number`.
//! So a value may take what a key read gives (`r[j] = r[k]`, `written_records`)
//! where each of its uses is one of these:
//!
//! - a read or write of a named member, or by a key of which the type is no
//!   literal's or that is a text put together there (`texts_of_keys`), where the
//!   value is of the call's own type;
//! - one that reads no member by a type: a list of it, `in`, `typeof`, a test, a
//!   comparison;
//! - a variable, a copy `{ ...r }`, a choice (`c ? r : r`), a member of a
//!   literal (`{ r }`), a parameter of a function of the program
//!   (`functions_called`) or what one gives back, whose every use is followed in
//!   turn, whether a type is written for it that is the value's own (`typeof
//!   r`) or none;
//! - a type that is written and takes at every key what the value holds.
//!
//! The uses are told by the text: what is not one of these forms is a use that
//! may read the value by its type.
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

use super::functions_called::{declaration_naming, is_of_an_own_statement, parameters_given};
use super::held_arrays::is_null_or_undefined_expression;
use super::held_reads::Narrowed;
use super::inferred_from::{literal_name, name_written};
use super::record_makers::Makers;
use super::texts_of_keys::is_by_a_text;
use super::written_records::Steps;
use crate::prelude::*;

/// The functions of the library that list a value and read none of its members
/// by a type.
const LISTS: [(&str, &str); 7] = [
    ("Object", "keys"),
    ("Object", "hasOwn"),
    ("JSON", "stringify"),
    ("console", "log"),
    ("console", "error"),
    ("console", "warn"),
    ("console", "info"),
];

/// Most members, one of another, through which a value is followed.
const MEMBERS_DEEP: usize = 4;

/// Most names from an alias to the type that it stands for.
const ALIASES_DEEP: usize = 16;

/// By what a name or an expression that holds the value reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Reading {
    /// The call's own type: a key read is of the members' types too.
    Itself,
    /// The type of the literal that the call wrote onto: its own members.
    Target,
    /// This type that is written: a member that it declares.
    Written(Node),
    /// Another type, by which no member may be read.
    Other,
}

/// How a name or an expression holds the value.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Holding {
    reading: Reading,
    /// The members through which it is reached, the one that is read first last;
    /// none where it is the value itself.
    members: Vec<Name>,
    /// The parameter that was given the value: a `return` of its function gives
    /// it back to the calls that gave it.
    parameter: Option<SymbolId>,
}

impl Holding {
    fn of(reading: Reading) -> Self {
        Self {
            reading,
            members: Vec::new(),
            parameter: None,
        }
    }

    fn read_by(&self, reading: Reading) -> Self {
        Self {
            reading,
            ..self.clone()
        }
    }

    /// By what an object of some of the members of this one, or of others too,
    /// is read: a member that holds the value is of its own type there.
    fn reading_of_a_part(&self) -> Reading {
        if self.members.is_empty() {
            Reading::Other
        } else {
            self.reading
        }
    }

    /// The same of a literal whose member `name` holds it.
    fn within(&self, name: Name) -> Option<Self> {
        let mut around = self.clone();
        around.members.push(name);
        (around.members.len() <= MEMBERS_DEEP).then_some(around)
    }
}

/// How a function gives back the value that a call gave to its parameter.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct GivenBack {
    function: Node,
    /// By what the call's own value is read; none where it is of the type of the
    /// argument, which the call has for the parameter's type parameter.
    reading: Option<Reading>,
    members: Vec<Name>,
}

/// A part of the walk.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Part {
    /// A variable or a parameter, for its uses.
    Name(SymbolId, Holding),
    /// A function that returns the value, for its calls.
    Calls(SymbolId, Holding),
    /// An expression, for what is around it.
    Value(Node, Holding),
}

/// Where a value goes.
#[derive(Debug, Clone)]
pub(super) enum Followed {
    /// To someone who may read it by its signature.
    ToAReader,
    /// To none; these accesses read or write it by a text of a key.
    ToKeys(Rc<FxHashSet<Node>>),
    /// This is not told now, as a type is being inferred.
    NotTold,
}

/// What is still to be followed.
struct Walk {
    makers: Makers,
    /// The type of the variable that is asked about, `null` and `undefined`
    /// aside, which is each value's ([`Checker::makers_of`]). It is known where
    /// the variable is written, as that of another name of a value may not be:
    /// its own may be what is being inferred.
    held: TypeId,
    pending: Vec<Part>,
    seen: FxHashSet<Part>,
    /// By a parameter, the calls that give it the value, each with how its
    /// argument holds it.
    given: FxHashMap<SymbolId, FxHashSet<(Node, Holding)>>,
    /// By a parameter, how each `return` of its function gives the value back.
    given_back: FxHashMap<SymbolId, FxHashSet<GivenBack>>,
    /// What may narrow the keys that something does.
    keys: FxHashMap<SymbolId, Narrowed>,
    /// The accesses by a text of a key.
    texts: FxHashSet<Node>,
    steps: Steps,
}

impl Walk {
    /// The walk from where `makers` make the values, and from each name of one.
    fn of(makers: Makers, held: TypeId) -> Self {
        let mut walk = Self {
            makers,
            held,
            pending: Vec::new(),
            seen: FxHashSet::default(),
            given: FxHashMap::default(),
            given_back: FxHashMap::default(),
            keys: FxHashMap::default(),
            texts: FxHashSet::default(),
            steps: Steps::default(),
        };
        for value in walk.makers.values.clone() {
            walk.follow(Part::Value(value, Holding::of(Reading::Itself)));
        }
        for made in walk.makers.made.clone() {
            walk.follow(Part::Name(made, Holding::of(Reading::Itself)));
        }
        if let Some(target) = walk.makers.target {
            walk.follow(Part::Name(target, Holding::of(Reading::Target)));
        }
        walk
    }

    fn follow(&mut self, part: Part) {
        if self.seen.insert(part.clone()) {
            self.pending.push(part);
        }
    }

    /// Follows `value`, which holds what `holding` says; whether it can.
    fn value(&mut self, value: Node, holding: Holding) -> bool {
        self.follow(Part::Value(value, holding));
        true
    }
}

impl Checker<'_> {
    /// Gives `walk` what the call `call` gives, which was given the value as
    /// `given`, where a function that it runs gives it back as `back`.
    fn give_back(&mut self, call: Node, given: &Holding, back: &GivenBack, walk: &mut Walk) {
        let ast = self.ast;
        let is_inferred = call.type_arguments(ast).iter().next().is_none();
        // (By another signature than the function's own, as an interface's, the
        // call is of the type that that one has.)
        let is_its_own = self.function_of_a_callee(call.expression(ast)) == Some(back.function);
        let reading = match back.reading {
            _ if !is_its_own => Reading::Other,
            Some(reading) => reading,
            None if is_inferred && back.members.starts_with(&given.members) => given.reading,
            None => Reading::Other,
        };
        walk.follow(Part::Value(
            call,
            Holding {
                reading,
                members: back.members.clone(),
                parameter: given.parameter,
            },
        ));
    }

    /// Whether the identifier `node` names a variable that holds what an
    /// `Object.assign` made of a literal, or a copy of it, and whose value no
    /// one reads by TypeScript's signature. Found once for each value.
    pub(super) fn is_read_by_keys_alone(&mut self, node: Node) -> bool {
        let symbol = self.get_resolved_symbol(node);
        let held = self.get_type_of_symbol(symbol);
        let held = self.get_non_nullable_type(held);
        match self.followed_from(symbol, held, true) {
            Followed::ToKeys(_) => true,
            Followed::ToAReader => false,
            // (The write is an error, and may be none once that is told.)
            Followed::NotTold => {
                let not_told = &mut self.typed_facts.object_assign.names_not_told;
                not_told.insert(symbol);
                false
            }
        }
    }

    /// Where the value of the variable `symbol` goes, whose type is `held`; kept
    /// unless that is another name's type (`is_kept`).
    pub(super) fn followed_from(
        &mut self,
        symbol: SymbolId,
        held: TypeId,
        is_kept: bool,
    ) -> Followed {
        let known = &self.typed_facts.object_assign.read_by_keys_alone;
        if let Some(known) = known.get(&symbol) {
            return followed_as(known.clone());
        }
        if let Some(texts) = self.told_to_be_read_by_keys(symbol) {
            return Followed::ToKeys(texts);
        }
        let not_asked = self.typed_facts.object_assign.not_asked;
        let mut steps = Steps::default();
        let texts = match self.makers_of(symbol, &mut steps) {
            Some(makers) => self.are_read_by_keys_alone(makers, held, is_kept),
            None => None,
        };
        if texts.is_none() && self.typed_facts.object_assign.not_asked != not_asked {
            return Followed::NotTold;
        }
        if is_kept {
            let known = &mut self.typed_facts.object_assign.read_by_keys_alone;
            known.insert(symbol, texts.clone());
        }
        followed_as(texts)
    }

    /// The accesses by a text of a key of the values of `makers`, which are of
    /// the type `held`, where no one reads one by TypeScript's signature.
    fn are_read_by_keys_alone(
        &mut self,
        makers: Makers,
        held: TypeId,
        is_kept: bool,
    ) -> Option<Rc<FxHashSet<Node>>> {
        // (A name of one value is each other name's of it.)
        let made = match makers.made.as_slice() {
            &[made] => Some(made),
            _ => None,
        };
        let known = &self.typed_facts.object_assign.read_by_keys_alone;
        if let Some(known) = made.and_then(|made| known.get(&made)) {
            return known.clone();
        }
        let not_asked = self.typed_facts.object_assign.not_asked;
        let mut walk = Walk::of(makers, held);
        let is_alone = self.are_uses_by_keys(&mut walk);
        let texts = is_alone.then(|| Rc::new(walk.texts));
        let is_told = is_alone || self.typed_facts.object_assign.not_asked == not_asked;
        if let Some(made) = made.filter(|_| is_kept && is_told) {
            let known = &mut self.typed_facts.object_assign.read_by_keys_alone;
            known.insert(made, texts.clone());
        }
        texts
    }

    /// [`only_returned`], found once for each function.
    pub(super) fn returned_alone(&mut self, function: Node) -> Option<Node> {
        let known = &self.typed_facts.object_assign.returned_alone;
        if let Some(&known) = known.get(&function) {
            return known;
        }
        // (Of steps of its own: the answer is each value's that comes to it.)
        let returned = only_returned(self.ast, function, &mut Steps::default());
        let known = &mut self.typed_facts.object_assign.returned_alone;
        known.insert(function, returned);
        returned
    }

    /// Whether no use that `walk` comes to reads the value by a signature.
    fn are_uses_by_keys(&mut self, walk: &mut Walk) -> bool {
        while let Some(part) = walk.pending.pop() {
            let is_followed = walk.steps.step()
                && match part {
                    Part::Name(symbol, holding) => self.are_uses_of_a_name(symbol, &holding, walk),
                    Part::Calls(function, holding) => {
                        self.are_uses_of_calls(function, &holding, walk)
                    }
                    Part::Value(value, holding) => self.is_followed(value, &holding, walk),
                };
            if !is_followed {
                return false;
            }
        }
        true
    }

    /// The uses of the variable or the parameter `symbol`, in the block that
    /// declares it.
    fn are_uses_of_a_name(&mut self, symbol: SymbolId, holding: &Holding, walk: &mut Walk) -> bool {
        let declaration = self.sym(symbol).value_declaration;
        let Some(uses) = self.uses_of(symbol, declaration, &mut walk.steps) else {
            return false;
        };
        uses.into_iter()
            .all(|node| walk.value(node, holding.clone()))
    }

    /// The uses of the function `symbol`, which returns the value: each a call,
    /// whose own value is followed, or the name of its type.
    fn are_uses_of_calls(&mut self, symbol: SymbolId, holding: &Holding, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        let Some(uses) = self.uses_of(symbol, declaration, &mut walk.steps) else {
            return false;
        };
        uses.into_iter().all(|node| {
            let call = node.parent(ast);
            // (`ReturnType<typeof make>` calls nothing.)
            call.kind(ast) == SyntaxKind::TypeQuery
                || call.kind(ast) == SyntaxKind::CallExpression
                    && call.expression(ast) == node
                    && walk.value(call, holding.clone())
        })
    }

    /// Whether the expression `node`, which holds the value as `holding`, is used
    /// in none but the ways of the module documentation; `walk` is given what
    /// holds it from here.
    fn is_followed(&mut self, node: Node, holding: &Holding, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let around = node.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => walk.value(around, holding.clone()),
            SyntaxKind::PropertyAccessExpression => {
                let name = around.name(ast).text_name(ast);
                self.is_member_followed(around, name, holding, walk)
            }
            SyntaxKind::ElementAccessExpression if around.expression(ast) == node => {
                self.is_element_followed(around, holding, walk)
            }
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                self.is_member_made(around, holding, walk)
            }
            SyntaxKind::SpreadAssignment => is_copy_followed(ast, around, holding, walk),
            SyntaxKind::ForInStatement => around.expression(ast) == node,
            // (`typeof r` as a type, or of a member, holds no value.)
            SyntaxKind::TypeQuery | SyntaxKind::QualifiedName => true,
            SyntaxKind::TypeOfExpression
            | SyntaxKind::VoidExpression
            | SyntaxKind::ExpressionStatement
            | SyntaxKind::IfStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::ForStatement => true,
            SyntaxKind::PrefixUnaryExpression => {
                around.operator(ast) == SyntaxKind::ExclamationToken
            }
            SyntaxKind::ConditionalExpression => {
                let (whole, other) = (around.when_true(ast), around.when_false(ast));
                if node == around.condition(ast) {
                    return true;
                }
                let other = if node == whole { other } else { whole };
                self.is_choice_followed(around, other, holding, walk)
            }
            SyntaxKind::BinaryExpression => self.is_operand_followed(around, node, holding, walk),
            SyntaxKind::VariableDeclaration => {
                around.initializer(ast) == node && self.is_variable_followed(around, holding, walk)
            }
            SyntaxKind::CallExpression if around.expression(ast) != node => {
                self.is_call_of_the_library(around, &LISTS)
                    || holding.reading == Reading::Target
                        && holding.members.is_empty()
                        && self.is_the_call_onto(around, node, walk)
                    || self.is_followed_to_parameters(around, node, holding, walk)
            }
            SyntaxKind::ReturnStatement | SyntaxKind::ArrowFunction => {
                self.is_followed_to_the_calls(around, holding, walk)
            }
            _ => false,
        }
    }

    /// Whether the read `access` of the member `name` of what holds the value as
    /// `holding` is of a member that its type names, or of another than the one
    /// that holds the value.
    fn is_member_followed(
        &mut self,
        access: Node,
        name: Name,
        holding: &Holding,
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let mut within = holding.clone();
        let Some(member) = within.members.pop() else {
            return self.may_be_read(holding, name, walk);
        };
        if member == name {
            within.reading = self.reading_of_member(holding.reading, name);
            return walk.value(access, within);
        }
        // (No function of a literal reads it by `this`: that is a class's alone.)
        true
    }

    /// [`Self::is_member_followed`], of a read by a key.
    fn is_element_followed(&mut self, access: Node, holding: &Holding, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let key = skip_parentheses(ast, access.argument_expression(ast));
        if let Some(name) = literal_name(ast, key) {
            return self.is_member_followed(access, name, holding, walk);
        }
        if holding.reading != Reading::Itself || !holding.members.is_empty() {
            return false;
        }
        // (It is of what a key may have written there: `may_be_of_a_write`.)
        if is_by_a_text(ast, access) {
            walk.texts.insert(access);
            return true;
        }
        self.is_key_of_no_literal(key, &mut walk.keys)
    }

    /// Whether the value held as `holding` may be read by its member `name`: one
    /// that its type names.
    fn may_be_read(&mut self, holding: &Holding, name: Name, walk: &Walk) -> bool {
        match holding.reading {
            Reading::Itself => {}
            Reading::Target => {
                return walk.makers.target.is_some_and(|target| {
                    let target = self.get_type_of_symbol(target);
                    self.get_property_of_type(target, &name).is_some()
                });
            }
            Reading::Written(ty) => {
                if self.member_written(ty, name).is_none() {
                    return false;
                }
            }
            Reading::Other => return false,
        }
        self.get_property_of_type(walk.held, &name).is_some()
    }

    /// By what the value is read where the member `name` of what is read by
    /// `reading` holds it.
    fn reading_of_member(&mut self, reading: Reading, name: Name) -> Reading {
        match reading {
            Reading::Written(ty) => self
                .member_written(ty, name)
                .map_or(Reading::Other, Reading::Written),
            reading => reading,
        }
    }

    /// The type that the written type `ty` has for its member `name`: of a type
    /// literal or an interface of members alone, or of a name for one, `null`
    /// and `undefined` aside.
    fn member_written(&mut self, ty: Node, name: Name) -> Option<Node> {
        let ast = self.ast;
        let mut at = ty;
        for _ in 0..ALIASES_DEEP {
            match at.kind(ast) {
                SyntaxKind::ParenthesizedType => at = at.type_(ast),
                SyntaxKind::UnionType => at = lone_member_of_union(ast, at)?,
                SyntaxKind::TypeLiteral | SyntaxKind::InterfaceDeclaration => {
                    let mut found = None;
                    for member in at.members(ast).iter() {
                        if member.kind(ast) == SyntaxKind::IndexSignature {
                            return None;
                        }
                        if member.kind(ast) == SyntaxKind::PropertySignature
                            && name_written(ast, member.name(ast)) == Some(name)
                        {
                            found = Some(member.type_(ast)).filter(|ty| ty.is_some());
                        }
                    }
                    return found;
                }
                SyntaxKind::TypeReference if at.type_arguments(ast).iter().next().is_none() => {
                    let symbol = self.get_symbol_from_type_reference(at);
                    let &[declaration] = self.sym(symbol).declarations.as_ref() else {
                        return None;
                    };
                    at = match declaration.kind(ast) {
                        SyntaxKind::TypeAliasDeclaration => declaration.type_(ast),
                        SyntaxKind::TypeParameter => declaration.constraint(ast),
                        SyntaxKind::InterfaceDeclaration
                            if declaration
                                .heritage_clauses(ast)
                                .nodes(ast)
                                .iter()
                                .next()
                                .is_none() =>
                        {
                            declaration
                        }
                        _ => return None,
                    };
                }
                _ => return None,
            }
            if at.is_nil() {
                return None;
            }
        }
        None
    }

    /// How what is held as `holding` is held where `declaration` has a type
    /// written for it; none where the type takes at every key what the value holds,
    /// so that whoever reads it by the type reads it right.
    fn is_held_by_type(
        &mut self,
        declaration: Node,
        holding: &Holding,
        walk: &Walk,
    ) -> Option<Holding> {
        let ty = declaration.type_(self.ast);
        let takes_all = holding.members.is_empty() && self.takes_what_is_held(ty, walk.held);
        (!takes_all).then(|| {
            let reading = self.reading_by_type(declaration, holding, walk);
            holding.read_by(reading)
        })
    }

    /// By what the value is read by the type that is written for `declaration`,
    /// which is given what is held as `holding`: the call's own type where the
    /// written one is that, `typeof r` or a name for it.
    fn reading_by_type(&mut self, declaration: Node, holding: &Holding, walk: &Walk) -> Reading {
        let ty = declaration.type_(self.ast);
        if self.is_type_of_what_is_held(declaration, &holding.members, walk.held) {
            Reading::Itself
        } else {
            Reading::Written(ty)
        }
    }

    /// Whether the type written for `declaration` has the type `held` itself at the
    /// member that `members` come to, or is it where there are none.
    fn is_type_of_what_is_held(
        &mut self,
        declaration: Node,
        members: &[Name],
        held: TypeId,
    ) -> bool {
        let ty = declaration.type_(self.ast);
        // (A type that names no expression down its members has not the value's own.)
        if self.ask_written(|checker, names| checker.writes_members(ty, names)) {
            return false;
        }
        // During the check only a type that is known is read, and no member of it is
        // looked up: a `typeof` there may name what a call that is being resolved
        // gives, and to infer it may ask for the next of these.
        let is_known = members.is_empty() && self.type_node_links.get(ty).resolved_type.is_some();
        if !is_known && !self.typed_facts.check_over {
            self.note_not_asked();
            return false;
        }
        let written = self.get_type_from_type_node(ty);
        let mut at = self.get_non_nullable_type(written);
        for name in members.iter().rev() {
            let property = self.get_property_of_type(at, name);
            if property.is_nil() {
                return false;
            }
            let member = self.get_type_of_symbol(property);
            at = self.get_non_nullable_type(member);
        }
        at == held
    }

    /// Whether the written type `ty` is an object type with an index signature of
    /// each `string`, and each value that one of the type `held` holds is one of
    /// each of its signatures and members. (A type parameter of such a bound is
    /// of the value's own type, which its function may give on.)
    fn takes_what_is_held(&mut self, ty: Node, held: TypeId) -> bool {
        if !self.ask_written(|checker, names| checker.asks_no_expression(ty, names)) {
            return false;
        }
        let target = self.get_type_from_type_node(ty);
        let target = self.get_non_nullable_type(target);
        let string = self.string_type;
        if !self.ty(target).flags.intersects(TypeFlags::OBJECT)
            || self.get_index_info_of_type(target, string).is_nil()
        {
            return false;
        }
        let taken = self.values_held_by(target);
        let values: Vec<TypeId> = self
            .members_of(held)
            .into_iter()
            .flat_map(|part| self.values_held_by(part))
            .collect();
        !values.is_empty()
            && values.into_iter().all(|value| {
                taken
                    .iter()
                    .all(|&taken| self.is_type_assignable_to(value, taken))
            })
    }

    /// The type of each index signature and of each member of the type `t`.
    fn values_held_by(&mut self, t: TypeId) -> Vec<TypeId> {
        let mut values = Vec::new();
        for info in self.get_index_infos_of_type(t) {
            values.push(self.index_info(info).value_type);
        }
        for property in self.get_properties_of_type(t) {
            values.push(self.get_type_of_symbol(property));
        }
        values
    }

    /// Whether the member `property` of an object literal, which holds the value,
    /// is followed: each read of it through the literal. A pattern of an
    /// assignment is no literal: it gives the name another value.
    fn is_member_made(&mut self, property: Node, holding: &Holding, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let literal = property.parent(ast);
        if is_assignment_target(ast, literal) {
            return property.kind(ast) == SyntaxKind::ShorthandPropertyAssignment
                && property.object_assignment_initializer(ast).is_nil()
                || property.kind(ast) == SyntaxKind::PropertyAssignment
                    && is_assignment_target(ast, property.initializer(ast));
        }
        let around = name_written(ast, property.name(ast)).and_then(|name| holding.within(name));
        around.is_some_and(|around| walk.value(literal, around))
    }

    /// Whether the value of `whole`, a choice of what is held as `holding` and of
    /// `other`, is followed: by its own type where the other is of the same call.
    fn is_choice_followed(
        &mut self,
        whole: Node,
        other: Node,
        holding: &Holding,
        walk: &mut Walk,
    ) -> bool {
        let is_alike = holding.reading == Reading::Itself
            && holding.members.is_empty()
            && (is_null_or_undefined_expression(self.ast, other)
                || self
                    .makers_of_value(other, &mut walk.steps)
                    .is_some_and(|other| other.are_among(&walk.makers)));
        let reading = if is_alike {
            Reading::Itself
        } else {
            Reading::Other
        };
        walk.value(whole, holding.read_by(reading))
    }

    /// Whether the operator `whole` reads no member of its operand `node`, or
    /// gives the value on.
    fn is_operand_followed(
        &mut self,
        whole: Node,
        node: Node,
        holding: &Holding,
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let is_left = whole.left(ast) == node;
        match whole.operator_token(ast).kind(ast) {
            SyntaxKind::InKeyword | SyntaxKind::InstanceOfKeyword => {
                is_left == (whole.operator_token(ast).kind(ast) == SyntaxKind::InstanceOfKeyword)
            }
            SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::ExclamationEqualsEqualsToken => true,
            SyntaxKind::CommaToken => is_left || walk.value(whole, holding.clone()),
            // (An object is no value that is left for the right operand.)
            SyntaxKind::AmpersandAmpersandToken if is_left => true,
            SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken => {
                let other = if is_left {
                    whole.right(ast)
                } else {
                    whole.left(ast)
                };
                self.is_choice_followed(whole, other, holding, walk)
            }
            SyntaxKind::AmpersandAmpersandToken => {
                walk.value(whole, holding.read_by(Reading::Other))
            }
            // (An assignment to the name gives it another value.)
            SyntaxKind::EqualsToken if is_left => true,
            SyntaxKind::EqualsToken => {
                self.is_assigned_to(whole.left(ast), holding, walk)
                    && walk.value(whole, holding.clone())
            }
            _ => false,
        }
    }

    /// Whether the target `target` of an assignment of the value is a variable or
    /// a pattern of its members: `walk` is given the variable.
    fn is_assigned_to(&mut self, target: Node, holding: &Holding, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let target = skip_parentheses(ast, target);
        if target.kind(ast) == SyntaxKind::ObjectLiteralExpression {
            return holding.members.is_empty()
                && target.properties(ast).iter().all(|property| {
                    let name = name_written(ast, property.name(ast));
                    property.kind(ast) != SyntaxKind::SpreadAssignment
                        && name.is_some_and(|name| self.may_be_read(holding, name, walk))
                });
        }
        if target.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.get_resolved_symbol(target);
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || !is_of_an_own_statement(ast, declaration)
        {
            return false;
        }
        // (A variable of another function keeps the value for its later calls.)
        let mut holding = holding.clone();
        holding.parameter = holding.parameter.filter(|&parameter| {
            let parameter = self.sym(parameter).value_declaration;
            parameter.parent(ast).contains(ast, declaration)
        });
        if declaration.type_(ast).is_some() {
            return self
                .is_held_by_type(declaration, &holding, walk)
                .is_none_or(|holding| self.is_name_followed(symbol, holding, walk));
        }
        // (The variable is of the type of its first value.)
        let is_alike = holding.reading == Reading::Itself
            && holding.members.is_empty()
            && (walk.makers.made.contains(&symbol)
                || self.initializer_of_a_name(symbol).is_some_and(|first| {
                    self.makers_of_value(first, &mut walk.steps)
                        .is_some_and(|first| first.are_of_the_type_of(&walk.makers))
                }));
        let reading = if is_alike {
            Reading::Itself
        } else {
            Reading::Other
        };
        self.is_name_followed(symbol, holding.read_by(reading), walk)
    }

    /// Gives `walk` the variable `symbol`, which holds the value as `holding`.
    fn is_name_followed(&mut self, symbol: SymbolId, holding: Holding, walk: &mut Walk) -> bool {
        if symbol.is_some() {
            walk.follow(Part::Name(symbol, holding));
        }
        symbol.is_some()
    }

    /// Whether `declaration`, which is initialized with the value, declares
    /// variables that are not exported: `walk` is given each that holds it.
    fn is_variable_followed(
        &mut self,
        declaration: Node,
        holding: &Holding,
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        if !is_of_an_own_statement(ast, declaration) {
            return false;
        }
        let holding = if declaration.type_(ast).is_some() {
            match self.is_held_by_type(declaration, holding, walk) {
                Some(holding) => holding,
                None => return true,
            }
        } else {
            holding.clone()
        };
        self.is_binding_followed(declaration, holding, walk)
    }

    /// Whether the variable, the parameter or the part of a pattern
    /// `declaration`, which is given what is held as `holding`, is followed: by
    /// its name, or by each that its pattern has. A part of a pattern that is a
    /// member of the value holds it no more.
    fn is_binding_followed(
        &mut self,
        declaration: Node,
        holding: Holding,
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        // An explicit stack: a pattern nests as deep as the parser allows.
        let mut pending = vec![(declaration, holding)];
        while let Some((declaration, holding)) = pending.pop() {
            let name = declaration.name(ast);
            if name.kind(ast) == SyntaxKind::Identifier {
                let symbol = self.get_symbol_of_declaration(declaration);
                if !self.is_name_followed(symbol, holding, walk) {
                    return false;
                }
                continue;
            }
            if name.kind(ast) != SyntaxKind::ObjectBindingPattern {
                return false;
            }
            for element in name.elements(ast).iter() {
                if !walk.steps.step() {
                    return false;
                }
                if has_dot_dot_dot_token(ast, element) {
                    // (What is left of the value has the signature, and not each
                    // member.)
                    let reading = holding.reading_of_a_part();
                    pending.push((element, holding.read_by(reading)));
                    continue;
                }
                let written = element.property_name(ast);
                let written = if written.is_some() {
                    written
                } else {
                    element.name(ast)
                };
                let Some(read) = name_written(ast, written) else {
                    return false;
                };
                let mut within = holding.clone();
                let is_followed = match within.members.pop() {
                    None => self.may_be_read(&holding, read, walk),
                    Some(member) if member == read => {
                        within.reading = if element.initializer(ast).is_some() {
                            Reading::Other
                        } else {
                            self.reading_of_member(holding.reading, read)
                        };
                        pending.push((element, within));
                        true
                    }
                    Some(_) => true,
                };
                if !is_followed {
                    return false;
                }
            }
        }
        true
    }

    /// Whether the call `call` writes onto its argument `node` and gives a
    /// variable a value that `walk` follows: each other call onto the literal
    /// gives it a type that is not followed.
    fn is_the_call_onto(&self, call: Node, node: Node, walk: &Walk) -> bool {
        let ast = self.ast;
        let around = walk_up_parenthesized_expressions(ast, call.parent(ast));
        call.arguments(ast).iter().next() == Some(node)
            && around.kind(ast) == SyntaxKind::VariableDeclaration
            && walk.makers.values.contains(&call)
    }

    /// Whether the argument `node` of the call `call` is given to a parameter of
    /// functions of the program alone: `walk` is given each.
    fn is_followed_to_parameters(
        &mut self,
        call: Node,
        node: Node,
        holding: &Holding,
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let Some(functions) = self.functions_called(call.expression(ast), &mut walk.steps) else {
            return false;
        };
        let mut before = 0_usize;
        for argument in call.arguments(ast).iter() {
            if argument == node {
                break;
            }
            if argument.kind(ast) == SyntaxKind::SpreadElement {
                return false;
            }
            before = before.saturating_add(1);
        }
        functions
            .into_iter()
            .all(|function| self.is_given_to(function, before, (call, holding), walk))
    }

    /// Whether the parameter of `function` at `position`, which `call` gives what
    /// is held as `holding`, is followed.
    fn is_given_to(
        &mut self,
        function: Node,
        position: usize,
        (call, holding): (Node, &Holding),
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let parameters = parameters_given(ast, function);
        let is_rest = |parameter: &Node| has_dot_dot_dot_token(ast, *parameter);
        // (A rest parameter takes each argument from its own place on.)
        if !walk.steps.step()
            || parameters
                .iter()
                .take(position.saturating_add(1))
                .any(is_rest)
        {
            return false;
        }
        let Some(&parameter) = parameters.get(position) else {
            // (A callback of fewer parameters does not read it.)
            return true;
        };
        let mut held = if parameter.type_(ast).is_some() {
            match self.is_held_by_type(parameter, holding, walk) {
                Some(held) => held,
                None => return true,
            }
        } else {
            holding.read_by(Reading::Other)
        };
        if parameter.name(ast).kind(ast) != SyntaxKind::Identifier {
            held.parameter = None;
            return self.is_binding_followed(parameter, held, walk);
        }
        let symbol = self.get_symbol_of_declaration(parameter);
        held.parameter = Some(symbol);
        let given = (call, holding.clone());
        let is_new = walk.given.entry(symbol).or_default().insert(given);
        if is_new {
            for back in walk.given_back.get(&symbol).cloned().unwrap_or_default() {
                self.give_back(call, holding, &back, walk);
            }
        }
        self.is_name_followed(symbol, held, walk)
    }

    /// Whether `returning`, a `return` of the value or an arrow function whose
    /// body it is, gives it to calls that are known: those that gave the value to
    /// a parameter of the function, or every one of its name.
    fn is_followed_to_the_calls(
        &mut self,
        returning: Node,
        holding: &Holding,
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let function = if returning.kind(ast) == SyntaxKind::ReturnStatement {
            get_containing_function(ast, returning)
        } else {
            returning
        };
        if function.is_nil() || get_function_flags(ast, function) != FunctionFlags::NORMAL {
            return false;
        }
        let name = declaration_naming(ast, function);
        // (A call by a name of a written type reads by that: no more than a value of the
        // written result has, but not the value's own type where that is it.)
        let is_name_typed = name.is_some_and(|name| name != function && name.type_(ast).is_some());
        let returned = function.type_(ast);
        let reading = if returned.is_some() && is_name_typed {
            Reading::Written(returned)
        } else if returned.is_some() {
            self.reading_by_type(function, holding, walk)
        } else if is_name_typed {
            Reading::Other
        } else if self.returned_alone(function).is_some() {
            holding.reading
        } else {
            // (Another value that it may return makes the type a union.)
            Reading::Other
        };
        let given = holding.parameter.filter(|&parameter| {
            let declaration = self.sym(parameter).value_declaration;
            declaration.is_some() && declaration.parent(ast) == function
        });
        if let Some(symbol) = given {
            let parameter = self.sym(symbol).value_declaration;
            // (The parameter's type is what the call has for `T`.)
            let is_as_given = holding.reading == Reading::Written(parameter.type_(ast))
                && reading != Reading::Other
                && self.gives_back_its_own_type(function, parameter);
            let back = GivenBack {
                function,
                reading: (!is_as_given).then_some(reading),
                members: holding.members.clone(),
            };
            let known = walk.given_back.entry(symbol).or_default();
            if known.insert(back.clone()) {
                for (call, given) in walk.given.get(&symbol).cloned().unwrap_or_default() {
                    self.give_back(call, &given, &back, walk);
                }
            }
            return true;
        }
        let Some(name) = name else {
            return false;
        };
        let symbol = self.get_symbol_of_declaration(name);
        // (The host calls `main`, and reads what it returns by its type.)
        if symbol.is_nil()
            || name.name(ast).text(ast) == "main"
            || self.function_of_a_name(symbol) != Some(function)
        {
            return false;
        }
        let returned = holding.read_by(reading);
        // (A function expression's own name, which its body may call.)
        if function.kind(ast) == SyntaxKind::FunctionExpression && function.name(ast).is_some() {
            let own = self.get_symbol_of_declaration(function);
            walk.follow(Part::Calls(own, returned.clone()));
        }
        walk.follow(Part::Calls(symbol, returned));
        true
    }

    /// Whether `function`, called with no type argument written, gives what it is
    /// given for its parameter `parameter` the argument's own type: that is a
    /// type parameter of the function, which no other of its parameters' types
    /// names, and so is what it returns, if that is written.
    pub(super) fn gives_back_its_own_type(&mut self, function: Node, parameter: Node) -> bool {
        let ast = self.ast;
        let Some(own) = self.type_parameter_of(function, parameter.type_(ast)) else {
            return false;
        };
        let is_named = declaration_naming(ast, function)
            .is_some_and(|name| name != function && name.type_(ast).is_some());
        let returned = function.type_(ast);
        if is_named || returned.is_some() && self.type_parameter_of(function, returned) != Some(own)
        {
            return false;
        }
        let name = parameter.type_(ast).type_name(ast).text_name(ast);
        parameters_given(ast, function)
            .into_iter()
            .filter(|&other| other != parameter)
            .all(|other| {
                let ty = other.type_(ast);
                ty.is_some() && !names_type(ast, ty, name)
            })
    }

    /// The type parameter of `function` that the written type `ty` is.
    fn type_parameter_of(&mut self, function: Node, ty: Node) -> Option<SymbolId> {
        let ast = self.ast;
        if ty.is_nil() || ty.kind(ast) != SyntaxKind::TypeReference {
            return None;
        }
        let symbol = self.get_symbol_from_type_reference(ty);
        let &[declaration] = self.sym(symbol).declarations.as_ref() else {
            return None;
        };
        (declaration.kind(ast) == SyntaxKind::TypeParameter && declaration.parent(ast) == function)
            .then_some(symbol)
    }

    /// Whether `node` calls one of `functions` of the library, by an object's
    /// name and a member's.
    pub(super) fn is_call_of_the_library(
        &mut self,
        node: Node,
        functions: &[(&str, &str)],
    ) -> bool {
        let ast = self.ast;
        let callee = node.expression(ast);
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            || callee.expression(ast).kind(ast) != SyntaxKind::Identifier
        {
            return false;
        }
        let object = callee.expression(ast);
        let named = (object.text(ast), callee.name(ast).text(ast));
        functions.contains(&named) && {
            let symbol = self.get_resolved_symbol(object);
            self.is_declared_by_prelude(symbol)
        }
    }
}

/// Whether the copy that `spread` is a part of is followed: `{ ...r }` is of the
/// value's own type, and one of other members too of none that is told.
fn is_copy_followed(ast: &Ast, spread: Node, holding: &Holding, walk: &mut Walk) -> bool {
    let copy = spread.parent(ast);
    if is_assignment_target(ast, copy) {
        return false;
    }
    if lone_spread(ast, copy).is_some() {
        return walk.value(copy, holding.clone());
    }
    walk.value(copy, holding.read_by(holding.reading_of_a_part()))
}

/// What `texts`, the accesses by a text of a value that no one reads by its
/// signature, say of it.
fn followed_as(texts: Option<Rc<FxHashSet<Node>>>) -> Followed {
    texts.map_or(Followed::ToAReader, Followed::ToKeys)
}

/// What the object literal `node` copies, where it is `{ ...value }`.
pub(super) fn lone_spread(ast: &Ast, node: Node) -> Option<Node> {
    if node.kind(ast) != SyntaxKind::ObjectLiteralExpression {
        return None;
    }
    let mut members = node.properties(ast).iter();
    let spread = members.next()?;
    let is_lone = members.next().is_none() && spread.kind(ast) == SyntaxKind::SpreadAssignment;
    is_lone.then(|| spread.expression(ast))
}

/// The one member of the union type `ty` but `null` and `undefined`.
fn lone_member_of_union(ast: &Ast, ty: Node) -> Option<Node> {
    let mut members = ty.types(ast).nodes(ast).iter().filter(|member| {
        let is_null = member.kind(ast) == SyntaxKind::LiteralType
            && member.literal(ast).kind(ast) == SyntaxKind::NullKeyword;
        member.kind(ast) != SyntaxKind::UndefinedKeyword && !is_null
    });
    let member = members.next()?;
    members.next().is_none().then_some(member)
}

/// Whether the written type `ty` has a part of the name `name`, or too many.
fn names_type(ast: &Ast, ty: Node, name: Name) -> bool {
    let mut steps = Steps::default();
    // An explicit stack: a type nests as deep as the parser allows.
    let mut pending = vec![ty];
    while let Some(node) = pending.pop() {
        if !steps.step() || node.kind(ast) == SyntaxKind::Identifier && node.text_name(ast) == name
        {
            return true;
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    false
}

/// What the function `function` returns, where it is by one `return` alone, or
/// an arrow function's body.
fn only_returned(ast: &Ast, function: Node, steps: &mut Steps) -> Option<Node> {
    let body = function.body(ast);
    if body.is_nil() {
        return None;
    }
    if body.kind(ast) != SyntaxKind::Block {
        return Some(skip_parentheses(ast, body));
    }
    let mut found = None;
    let mut pending = vec![body];
    while let Some(node) = pending.pop() {
        if !steps.step() {
            return None;
        }
        if node.kind(ast) == SyntaxKind::ReturnStatement
            && (node.expression(ast).is_nil() || found.replace(node.expression(ast)).is_some())
        {
            return None;
        }
        node.for_each_child(ast, |child| {
            if !is_function_like(ast, child) {
                pending.push(child);
            }
            false
        });
    }
    found.map(|value| skip_parentheses(ast, value))
}
