//! The values no other place holds that the pin's types no longer tell
//! (PRF-031, D-1006): what a function returns as a literal written there,
//! at any depth, and the array a method of the default library makes.
//!
//! Rows `array-invariance` (O-20) and `writable-member-invariance` (O-21)
//! relate a writable place both ways, but for a value held at its site
//! alone (`member_variance`). The pin marks such a value on its type, an
//! object literal's fresh type and an array literal's, and drops the mark
//! where it widens a function's inferred return type: `() => ({ o: { v:
//! "a" } })` returns a `{ o: { v: string } }` of which nothing says that
//! each call makes both objects.
//!
//! So where the strict assignability of a value fails by a hook, this
//! module builds the value's type again from what the program writes, with
//! each part that is made there marked ([`ObjectFlags::HELD_HERE`]), and
//! the relation is asked of that type: an object or array literal, down its
//! own members and elements; each way out of a conditional, a logical or a
//! comma operator; the array a `new` or a call of the library's `Array` makes,
//! of the elements it is given; and the result of a call that runs a function
//! the callee surely is (a function's declaration, a `const`'s function), by
//! what that function returns, or a method of the library's that makes an array
//! ([`MAKES_ARRAYS`]), with what its callback returns as the elements, or an
//! iterator of entries ([`MAKES_ENTRIES`]), whose tuples are made there; the
//! variable that one expression alone reads ([`super::read_once`]); the `const`
//! of a literal that several read, at the type they agree on, which has no mark
//! ([`super::joint_types`]); a member, an element or the spread of any of
//! these (I-878, D-1234); and a cast of any, at a type that tells it
//! ([`super::cast_values`], D-1882). Any other part has the type the pin gives
//! it, widened, which has no mark either: another name read twice, an
//! assignment's value, a member's of either.
//!
//! A type is built only where a site's check is deciding (the source file's
//! check ends): each expression it reads was checked by then.
//!
//! Which function a value surely is, that a call of it may be followed, is
//! [`super::sure_functions`]'s; what the program writes as a value,
//! [`super::written_values`]'s.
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

use super::empty_arrays::EmptyArrays;
use super::iterable_members::ITERATOR_METHOD;
use super::joint_types::Part;
use super::literal_members::Read;
use super::member_variance::ARRAY;
use super::read_once::Step;
use super::relations::{SignatureHooks, Undecided};
use super::written_values::{
    cast_value, constructed_array, has_plain_name, holds_itself, is_value, made_elsewhere,
    member_name, past_transparent, reads_literals_alone,
};
use crate::prelude::*;

/// Most values one question builds the type of; past it a value has the
/// pin's type.
pub(super) const STEPS: usize = 4096;

/// How deep a value is followed: its literals, and the functions it calls.
pub(super) const DEPTH: usize = 48;

/// The default library's methods that return an array they make, by the
/// names of their owner's type and their own, with how each fills it.
const MAKES_ARRAYS: [(&str, &str, Filled); 27] = [
    ("Array", "map", Filled::ByCallback(0)),
    ("Array", "flatMap", Filled::ByCallbacksArrays(0)),
    ("Array", "filter", Filled::FromReceiver),
    ("Array", "slice", Filled::FromReceiver),
    ("Array", "toReversed", Filled::FromReceiver),
    ("Array", "toSorted", Filled::FromReceiver),
    ("Array", "concat", Filled::Otherwise),
    ("Array", "splice", Filled::Otherwise),
    ("Array", "toSpliced", Filled::Otherwise),
    ("Array", "with", Filled::Otherwise),
    ("Array", "flat", Filled::Otherwise),
    ("ReadonlyArray", "map", Filled::ByCallback(0)),
    ("ReadonlyArray", "flatMap", Filled::ByCallbacksArrays(0)),
    ("ReadonlyArray", "filter", Filled::FromReceiver),
    ("ReadonlyArray", "slice", Filled::FromReceiver),
    ("ReadonlyArray", "concat", Filled::Otherwise),
    ("ReadonlyArray", "flat", Filled::Otherwise),
    ("ArrayConstructor", "from", Filled::FromIterable),
    ("ArrayConstructor", "of", Filled::Otherwise),
    ("ObjectConstructor", "keys", Filled::Otherwise),
    ("ObjectConstructor", "values", Filled::Otherwise),
    ("ObjectConstructor", "entries", Filled::ByTuples),
    ("String", "split", Filled::Otherwise),
    ("Array", "sort", Filled::Receiver),
    ("Array", "reverse", Filled::Receiver),
    ("Array", "copyWithin", Filled::Receiver),
    ("Array", "fill", Filled::ReceiverGiven(0)),
];

/// The default library's methods that return an iterator of entries, each a
/// tuple made at the step that gives it (I-818), by the names of their
/// owner's type and their own.
const MAKES_ENTRIES: [(&str, &str); 8] = [
    ("Map", "entries"),
    ("Map", "iterator"),
    ("ReadonlyMap", "entries"),
    ("ReadonlyMap", "iterator"),
    ("Set", "entries"),
    ("ReadonlySet", "entries"),
    ("Array", "entries"),
    ("ReadonlyArray", "entries"),
];

/// The default library's methods that return an iterator of an array's
/// elements, by the names of their owner's type and their own.
const GIVES_ELEMENTS: [(&str, &str); 2] = [("Array", "values"), ("ReadonlyArray", "values")];

/// The default library's methods that return an element of an array, by the names
/// of their owner's type and their own.
const GIVES_AN_ELEMENT: [(&str, &str); 8] = [
    ("Array", "at"),
    ("Array", "find"),
    ("Array", "findLast"),
    ("Array", "pop"),
    ("Array", "shift"),
    ("ReadonlyArray", "at"),
    ("ReadonlyArray", "find"),
    ("ReadonlyArray", "findLast"),
];

/// What the elements of an array the default library makes are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Filled {
    /// What the callback at this argument returns.
    ByCallback(usize),
    /// What the callback at the second argument returns; with none, what the
    /// first gives as it is iterated.
    FromIterable,
    /// What the callback at this argument returns, and the elements of each
    /// array it returns.
    ByCallbacksArrays(usize),
    /// Elements of the receiver.
    FromReceiver,
    /// It is the receiver itself.
    Receiver,
    /// It is the receiver itself, with this argument at some positions, or
    /// at each where it is the only one.
    ReceiverGiven(usize),
    /// Tuples that the method makes, of values that another place holds.
    ByTuples,
    /// Other values.
    Otherwise,
}

impl Filled {
    /// Whether the array is the receiver, which the method does not make.
    pub(super) fn is_receiver(self) -> bool {
        matches!(self, Filled::Receiver | Filled::ReceiverGiven(_))
    }
}

/// The functions of the default library's that an array's method may call
/// with its elements: each reads one and keeps none.
const READS_ONLY: [&str; 3] = ["Boolean", "Number", "String"];

/// What the questions of a program found.
#[derive(Default)]
pub(super) struct FreshValues {
    /// By value: its built type, and whether a cast was met there
    /// ([`Walk::cast`]).
    types: FxHashMap<Asked, (Built, bool)>,
    /// By value the check kept no type of: the pin's
    /// ([`Checker::type_of_value`]).
    checked: FxHashMap<Node, TypeId>,
    /// While a value is checked again: the loops then in the flow walk
    /// ([`Checker::keep_checked`]).
    pub(super) keeping: Option<usize>,
    /// The files whose statements the program's check is past.
    files: FxHashSet<Node>,
    /// By an instance of a function's signature, what it is seen through
    /// further and how, [`Seen::below`] aside: the function's built result
    /// ([`Checker::fresh_result`]), and whether a cast was met there.
    results: FxHashMap<(SignatureId, Rc<[MapperId]>, Seen), (Option<Built>, bool)>,
    /// The built types of object literals that may hold members the type does
    /// not list, where that is asked ([`Seen::listed`]).
    unlisted: FxHashMap<TypeId, Unlisted>,
    /// The values whose type is being built.
    pub(super) building: FxHashSet<Node>,
    /// By object literal: whether a function of it holds it
    /// ([`holds_itself`]).
    held_by_itself: FxHashMap<Node, bool>,
}

/// A value whose type is built, and how.
type Asked = (Node, Seen);

/// How a walk came to the values it builds the types of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
struct Seen {
    /// Whether they are written in the site's own value, of which an
    /// assignment's value is a part (`StrictCheck::below`): that part keeps
    /// the pin's type, by which the relation finds it
    /// ([`Checker::enter_assigned_hold`], I-822). Not in a function
    /// followed: its assignment's value is any other's.
    below: bool,
    /// Whether a literal's type must list its members to stand for it: the
    /// value is reached by a name, a written type, an argument or a part of
    /// what a call makes, where TypeScript marks no literal fresh. What a
    /// spread or a computed name gave the literal beyond its type is then
    /// known to no one (rows `optional-member-width` and `index-variance`;
    /// `const c = { ...b }; return c;`). A literal at the site, or that a
    /// function of no written type returns, is TypeScript's (I-797).
    listed: bool,
    /// Which type a reference has that a test narrowed.
    tests: Tests,
    /// Whether the name of a `const` that other places read has the type that
    /// all of them hold its literal at ([`super::joint_types`]): in the site's
    /// own value, not in what a function followed returns.
    joint: bool,
    /// Whether a cast is taken for what it is of, where its type tells that
    /// ([`super::cast_values`]), else at the type it names. A site asks both:
    /// neither type is related to all that the other is, as one that lists an
    /// optional member more is to a type of such members alone.
    casts: bool,
    /// Whether an empty array in a part of a value, which the place of an assignment holds,
    /// is of the type of that place, by which the part is held, else TypeScript's, marked
    /// ([`Checker::with_placed_arrays`]). A site asks both, as a call may infer the latter.
    placed: bool,
}

/// Which type a walk gives a reference that a test narrowed
/// ([`super::before_tests`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
enum Tests {
    /// The pin's, after the test.
    #[default]
    After,
    /// The one it had before its tests.
    Before,
    /// Both at once, where neither is a union: one name may be written at a
    /// place of each (`{ given: row, full: row }`, I-1831).
    Both,
}

/// What may give an object literal members that its type does not list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Unlisted {
    /// A computed name: of its type's index signature.
    ByAKey,
    /// The value it spreads: of any type.
    BySpread,
}

/// A value's type as [`Checker::fresh_type`] builds it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Built {
    pub(super) ty: TypeId,
    /// Whether a part of it is held at the site alone.
    pub(super) held: bool,
    /// Whether the pin's type of a value written at a site does not tell
    /// that: a part is a call's result.
    pub(super) called: bool,
    /// Whether a part of it is a reference with the type it had before a test
    /// narrowed it ([`super::before_tests`]), held elsewhere too.
    pub(super) narrowed: bool,
    /// Whether a part of it has another type than the pin's, and may be held
    /// elsewhere too: a name with its joint type ([`super::joint_types`]), or a copy
    /// of a mapped type ([`super::mapped_views`]).
    pub(super) joint: bool,
    /// Whether each part of it but the primitives is held there alone.
    pub(super) whole: bool,
}

/// What the computed names of an object literal write.
#[derive(Default)]
struct Keys {
    /// The type of every value, where all are made there whole and of one type.
    one: Option<TypeId>,
    /// What those of a key of each type write, in the order of their first.
    each: Vec<Keyed>,
    /// How many more values the literal's members are related to.
    steps: usize,
}

/// What the computed names of an object literal whose key is of one type write.
struct Keyed {
    key: TypeId,
    /// Where the last of them is written.
    last: i32,
    /// One of the values; none where a member is written as no value, a method.
    value: Option<Built>,
}

/// One question's bounds, and the mappers of the instantiation the value
/// is seen through, innermost first.
pub(super) struct Walk {
    steps: usize,
    depth: usize,
    /// Whether a value was not followed: by the bounds, or as its own part.
    /// What a value around it is then depends on where the walk began.
    cut: bool,
    /// Whether a cast was met ([`Seen::casts`]).
    cast: bool,
    /// The types of the values around one not followed, for this walk, and
    /// whether a cast was met there.
    met: FxHashMap<Asked, (Built, bool)>,
    /// The values past the depth, each to be followed from there first.
    deferred: Vec<Asked>,
    mappers: Rc<[MapperId]>,
    seen: Seen,
}

/// What [`Checker::relate_fresh_return`] found.
#[derive(Clone, Copy, Debug)]
pub(crate) enum FreshReturn {
    /// The return types are related.
    Held(Ternary),
    /// This source return type is to be related.
    Related(TypeId),
}

impl Checker<'_> {
    /// The type of the running site's value, of the pin's type `source`,
    /// with each part of it that a call makes held there alone, where it
    /// has one, and each literal written beside an assignment's value, whose
    /// types name no node (an array's, I-822); none in an aliased run (an
    /// assignment holds the value too). After it, where that is another, the
    /// type with each reference in it at the type it had before its tests
    /// (row `narrowed-reference-own-type`), and with each at both. Where the value
    /// has a cast, each of these takes it first for what it is of
    /// ([`Seen::casts`]), whose error is of the part that fails, then at the type
    /// it names. The value is of all, and a target takes it that takes one.
    pub(super) fn fresh_site_sources(&mut self, source: TypeId) -> Result<Vec<TypeId>, Undecided> {
        let ast = self.ast;
        let check = &self.strict_check;
        let &[value] = check.site_values.as_slice() else {
            return Ok(Vec::new());
        };
        if is_spread_element(ast, value) {
            return self.fresh_spread_argument(value, source);
        }
        if check.aliased || check.unhooked || !is_value(ast, value) {
            return Ok(Vec::new());
        }
        // (The pin's type of an empty array written there is that of one beside it.)
        let below = check.below || check.empty_arrays == EmptyArrays::Both;
        if !below
            && !made_elsewhere(ast, value)
                .into_iter()
                .any(|part| self.may_be_made(part))
        {
            return Ok(Vec::new());
        }
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        let own = self.type_of_value(value);
        if !self.is_the_sites_type(own, source) {
            return Ok(self.array_of_a_member(value, source).into_iter().collect());
        }
        let mut sources = Vec::with_capacity(3);
        let mut narrowed = false;
        for tests in [Tests::After, Tests::Before, Tests::Both] {
            if tests == Tests::Both && !narrowed {
                break;
            }
            let mut found =
                self.by_its_casts(|c, casts| c.site_built(value, own, (tests, casts), false));
            if found.iter().any(|built| built.joint) && self.may_hold_an_empty_array(value) {
                found.extend(
                    self.by_its_casts(|c, casts| c.site_built(value, own, (tests, casts), true)),
                );
            }
            for built in found {
                narrowed |= built.narrowed;
                if (built.narrowed || built.joint || built.held && (built.called || below))
                    && !sources.contains(&built.ty)
                {
                    sources.push(built.ty);
                }
            }
        }
        Ok(sources)
    }

    /// [`Checker::fresh_site_sources`] of the argument `spread`, which gives each
    /// element of a value, of the pin's type `source`, to a parameter.
    fn fresh_spread_argument(
        &mut self,
        spread: Node,
        source: TypeId,
    ) -> Result<Vec<TypeId>, Undecided> {
        let ast = self.ast;
        let check = &self.strict_check;
        if check.aliased || check.unhooked {
            return Ok(Vec::new());
        }
        // (What it gives may be made as it is given, a `Map`'s entries.)
        if !check.deciding {
            return Err(Undecided);
        }
        let (below, given) = (check.below, spread.expression(ast));
        // (Not the array that a generic rest packs its arguments into.)
        let own = self.type_of_value(spread);
        if !self.is_the_sites_type(own, source) {
            return Ok(Vec::new());
        }
        let element = self.followed(|c, walk| {
            walk.seen.below = below;
            let element = c.elements_given(given, walk);
            walk.seen = Seen::default();
            element.and_then(|element| c.element_taken(element, &[]))
        });
        Ok(element.into_iter().map(|element| element.ty).collect())
    }

    /// What `build` gives of a value with a cast, first where each cast is taken
    /// for what it is of ([`Seen::casts`]), then where each is at the type that
    /// it names; the latter alone, which it is asked for first, where it tells
    /// that it met none, or while each has that type
    /// (`StrictCheck::names_casts`).
    fn by_its_casts<R>(&mut self, build: impl Fn(&mut Self, bool) -> (R, bool)) -> Vec<R> {
        let (named, cast) = build(self, false);
        if cast && !self.strict_check.names_casts {
            vec![build(self, true).0, named]
        } else {
            vec![named]
        }
    }

    /// Whether `own`, the type of the running site's value, is the one the
    /// site relates, `source`. (It may relate another: a loop's element, a
    /// rest's packed arguments. An argument's literal is checked more than
    /// once, and each check makes its own type.)
    pub(super) fn is_the_sites_type(&mut self, own: TypeId, source: TypeId) -> bool {
        let widened = (self.get_widened_type(own), self.get_widened_type(source));
        own == source || self.is_type_identical_to(widened.0, widened.1)
    }

    /// The type of the running site's `value`, of its own type `own`, as
    /// [`Checker::fresh_type`] builds it.
    pub(super) fn value_as_made(&mut self, value: Node, own: TypeId) -> TypeId {
        self.site_built(value, own, (Tests::After, false), false)
            .0
            .ty
    }

    /// The type of the running site's `value`, of its own type `own`, each
    /// reference in it at the type that `tests` says, and each cast for what it
    /// is of where `casts`; and whether it has a cast. `placed`: see [`Seen::placed`].
    fn site_built(
        &mut self,
        value: Node,
        own: TypeId,
        (tests, casts): (Tests, bool),
        placed: bool,
    ) -> (Built, bool) {
        let below = self.strict_check.below;
        self.followed(|c, walk| {
            walk.seen.below = below;
            walk.seen.tests = tests;
            walk.seen.casts = casts;
            walk.seen.joint = true;
            walk.seen.placed = placed;
            let built = c.fresh_type(value, Some(own), walk);
            walk.seen = Seen::default();
            (built, walk.cast)
        })
    }

    /// The array type `source`, held at its site alone, where the call
    /// `value` is of a method of the default library's on a union of arrays
    /// and `source` what the method gives for one of them, a new array or a
    /// receiver made there: `(text.match(p) ?? []).filter(f)`, whose union
    /// of results drops the `never[]` of the `[]` (I-924).
    fn array_of_a_member(&mut self, value: Node, source: TypeId) -> Option<TypeId> {
        let ast = self.ast;
        let call = past_transparent(ast, value);
        if call.kind(ast) != SyntaxKind::CallExpression || !self.is_array_type(source) {
            return None;
        }
        let signature = self.resolved_call(call)?;
        let members = self.members_of_a_library_call(call, signature)?;
        let mut found = false;
        for (member, filled) in members {
            if self.get_return_type_of_signature(member) != source {
                continue;
            }
            if filled.is_receiver() && !self.is_made_receiver(call, source) {
                return None;
            }
            found = true;
        }
        if !found {
            return None;
        }
        let element = self.get_type_arguments(source).first().copied()?;
        let part = self.elsewhere(element, &[]);
        self.held_reference(source, &[part]).map(|built| built.ty)
    }

    /// Whether each array of the type `ty`'s elements that the receiver of
    /// `call` may be is made there.
    fn is_made_receiver(&mut self, call: Node, ty: TypeId) -> bool {
        let ast = self.ast;
        let callee = past_transparent(ast, call.expression(ast));
        let receiver = callee.expression(ast);
        let built = self.followed(|c, walk| c.fresh_type(receiver, None, walk));
        let elements = self.get_type_arguments(ty).to_vec();
        self.union_members(built.ty).into_iter().all(|member| {
            self.ty(member)
                .object_flags
                .intersects(ObjectFlags::HELD_HERE)
                || !self.is_array_type(member)
                || self.get_type_arguments(member).to_vec() != elements
        })
    }

    /// The signatures of the default library's methods that `call`, of the
    /// signature `signature` of a union of receivers, may run, with how each
    /// fills the array it makes; none where one is no such method.
    fn members_of_a_library_call(
        &mut self,
        call: Node,
        signature: SignatureId,
    ) -> Option<Vec<(SignatureId, Filled)>> {
        let ast = self.ast;
        let composite = self
            .sig(signature)
            .composite
            .clone()
            .filter(|composite| composite.is_union)?;
        let callee = past_transparent(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return None;
        }
        let mut members = Vec::with_capacity(composite.signatures.len());
        for &member in &composite.signatures {
            let declaration = self.declared_as(member);
            if declaration.is_nil()
                || !self.is_prelude_declaration(declaration)
                || !self.is_a_librarys(callee.expression(ast), declaration.parent(ast))
            {
                return None;
            }
            members.push((member, self.fills_an_array(declaration)?));
        }
        Some(members)
    }

    /// The type of the expression `value` with each part made there held by
    /// it alone, else the pin's. Asked where the files are checked.
    pub(super) fn type_as_made(&mut self, value: Node) -> TypeId {
        self.followed(|c, walk| c.fresh_type(value, None, walk)).ty
    }

    /// The type of `initializer`, that of a variable declared with a written
    /// type or read by its name: each part of it that is made there held by the
    /// variable alone, with each cast there taken for what it is of
    /// ([`Seen::casts`]), and where it has one, with each at the type that it
    /// names. None where no part is.
    pub(super) fn literal_as_named(&mut self, initializer: Node) -> Vec<TypeId> {
        let named = |c: &mut Self, casts| {
            c.followed(|c, walk| {
                walk.seen.listed = true;
                walk.seen.casts = casts;
                walk.seen.joint = true;
                let built = c.fresh_type(initializer, None, walk);
                walk.seen = Seen::default();
                (built, walk.cast)
            })
        };
        let built = self.by_its_casts(named);
        built
            .into_iter()
            .filter(|built| built.held)
            .map(|built| built.ty)
            .collect()
    }

    /// Whether `part`, a call or a name, may be one whose value
    /// [`Checker::fresh_type`] builds: a name that alone reads its variable, is
    /// narrowed or is of a `const`'s literal, or a call that
    /// [`Checker::fresh_call`] follows, by the declaration it resolved to, a
    /// function with a way out made there, or a method or the constructor of the
    /// default library that makes an array.
    fn may_be_made(&mut self, part: Node) -> bool {
        if part.kind(self.ast) == SyntaxKind::Identifier {
            return self.read_once(part).is_some()
                || self.step_read_once(part).is_some()
                || self.copy_named(part).is_some()
                || self.aliased_empty_array(part).is_some()
                || self.is_narrowed(part)
                || self.may_have_a_joint_type(part)
                || self.may_hold_an_empty_array(part);
        }
        if part.kind(self.ast) != SyntaxKind::CallExpression {
            return true;
        }
        let call = part;
        if self.may_hold_an_empty_array(call) {
            return true;
        }
        let Some(signature) = self.resolved_call(call) else {
            return true;
        };
        let declaration = self.sig(signature).declaration;
        declaration.is_some()
            && (self.gives_a_made_value(declaration)
                || self.gives_back_alone(declaration).is_some()
                || self.is_prelude_declaration(declaration)
                    && (constructed_array(self.ast, call).is_some()
                        || self.fills_an_array(declaration).is_some()
                        || self.makes_entries(declaration)
                        || self.gives_elements(declaration)
                        || self.gives_an_element(declaration)))
    }

    /// The type of what the function of the signature `source` returns,
    /// with each part it makes held by the call alone; none where it makes
    /// none, or where the value may be another function's
    /// ([`Checker::returns_its_own`]).
    pub(crate) fn fresh_return(&mut self, source: SignatureId) -> Option<TypeId> {
        if !self.strict_check.deciding {
            return None;
        }
        let declaration = self.declared_as(source);
        // (A function held as a value is seen at the return type written of
        // it; its call's result is followed, `fresh_call`.)
        if !self.returns_a_made_value(declaration) || !self.returns_its_own(declaration, true) {
            return None;
        }
        self.by_its_casts(|c, casts| c.return_built(declaration, source, Tests::After, casts))
            .into_iter()
            .flatten()
            .next()
    }

    /// [`Checker::fresh_return`] of the function `declaration`, each reference
    /// in what it returns at the type that `tests` says, and each cast for what
    /// it is of where `casts`; and whether it has a cast.
    fn return_built(
        &mut self,
        declaration: Node,
        source: SignatureId,
        tests: Tests,
        casts: bool,
    ) -> (Option<TypeId>, bool) {
        self.followed(|c, walk| {
            walk.seen.tests = tests;
            walk.seen.casts = casts;
            let built = c.fresh_result(declaration, source, walk);
            walk.seen = Seen::default();
            (built.map(|built| built.ty), walk.cast)
        })
    }

    /// Before the relation of `source_return`, the return type of the
    /// signature `source`, to a target signature's, `target_return`, by
    /// `compare` under `hooks`: in the strict assignability, where a
    /// hook turns it false and `source` declares a function that returns a
    /// value it makes, it is asked again of the type that tells what the
    /// call alone holds of it ([`Checker::fresh_return`]). What to relate,
    /// where neither holds: the type whose failure the hook made.
    pub(crate) fn relate_fresh_return(
        &mut self,
        hooks: SignatureHooks,
        source: SignatureId,
        (source_return, target_return): (TypeId, TypeId),
        compare: &TypeComparer,
    ) -> FreshReturn {
        let pins = FreshReturn::Related(source_return);
        let declaration = self.sig(source).declaration;
        if declaration.is_nil()
            || !self.may_hold_a_return(hooks)
            || !(self.returns_a_made_value(declaration) || self.returns_only_literals(declaration))
        {
            return pins;
        }
        // (What a call makes is new, however the function is held: an
        // aliased run relates it as any other, I-825.)
        let trusted = self.returns_its_own(self.declared_as(source), true);
        let returns = (source_return, target_return);
        let (related, by_hook) = self.relate_return(hooks, source, returns, compare);
        if related != Ternary::FALSE {
            return FreshReturn::Held(related);
        }
        if !by_hook {
            return pins;
        }
        if !self.strict_check.deciding {
            self.abandon_undecided();
            return pins;
        }
        if !trusted {
            return pins;
        }
        let declaration = self.declared_as(source);
        if !self.returns_a_made_value(declaration) {
            return pins;
        }
        // (Row `narrowed-reference-own-type` and a cast, as
        // `fresh_site_sources`.)
        let mut asked: Vec<TypeId> = Vec::new();
        let mut failed = None;
        for tests in [Tests::After, Tests::Before, Tests::Both] {
            let known = asked.len();
            let built =
                self.by_its_casts(|c, casts| c.return_built(declaration, source, tests, casts));
            for built in built.into_iter().flatten() {
                if asked.contains(&built) {
                    continue;
                }
                asked.push(built);
                let returns = (built, target_return);
                let (related, by_hook) = self.relate_return(hooks, source, returns, compare);
                if related != Ternary::FALSE {
                    return FreshReturn::Held(related);
                }
                if by_hook && tests == Tests::After {
                    failed = failed.or(Some(built));
                }
            }
            // (Where no name is of another type before its tests, none is of
            // two.)
            if asked.len() == known {
                break;
            }
        }
        failed.map_or(pins, FreshReturn::Related)
    }

    /// Whether `source_return`, a return type of the signature `source`, is
    /// related to `target_return` by `compare`, with whether a hook turned it
    /// false.
    fn relate_return(
        &mut self,
        hooks: SignatureHooks,
        source: SignatureId,
        (source_return, target_return): (TypeId, TypeId),
        compare: &TypeComparer,
    ) -> (Ternary, bool) {
        let held = self.enter_held_return(hooks, source, source_return);
        let found = self.relate_apart(|c| compare(c, source_return, target_return, false));
        self.leave_held_return(held);
        found
    }

    /// What the function `declaration` returns, as the call of the signature
    /// `signature` (it, or an instance of it) sees it: a union of its ways
    /// out, and of the primitives of its return type (the `undefined` of an
    /// end with no `return`). None where no way out makes a value.
    fn fresh_result(
        &mut self,
        declaration: Node,
        signature: SignatureId,
        walk: &mut Walk,
    ) -> Option<Built> {
        if !self.gives_a_made_value(declaration) {
            return None;
        }
        let seen = Seen {
            below: false,
            ..walk.seen
        };
        let instance = (signature, Rc::clone(&walk.mappers), seen);
        if let Some(&(built, cast)) = self.strict_check.fresh.results.get(&instance) {
            walk.cast |= cast;
            return built;
        }
        let around = walk.enter();
        let built = self.build_result(declaration, signature, walk);
        if !walk.cut {
            let found = (built, walk.cast);
            self.strict_check.fresh.results.insert(instance, found);
        }
        walk.leave(around);
        built
    }

    /// [`Checker::fresh_result`] of a function that makes a value.
    fn build_result(
        &mut self,
        declaration: Node,
        signature: SignatureId,
        walk: &mut Walk,
    ) -> Option<Built> {
        // (The instance's mappers, from the declaration's signature out,
        // then those the whole value is seen through.)
        let mut mappers = Vec::new();
        let mut at = signature;
        while self.sig(at).target.is_some() {
            if self.sig(at).mapper.is_some() {
                mappers.push(self.sig(at).mapper);
            }
            at = self.sig(at).target;
        }
        mappers.reverse();
        mappers.extend_from_slice(&walk.mappers);
        let around = std::mem::replace(&mut walk.mappers, Rc::from(mappers));
        let listed = walk.seen.listed || declaration.type_(self.ast).is_some();
        let seen = walk.see(Seen {
            below: false,
            listed,
            joint: false,
            ..walk.seen
        });
        let mut types = Vec::new();
        let (mut held, mut joint, mut whole) = (false, false, true);
        for &value in self.values_given(declaration).iter() {
            let built = self.fresh_type(value, None, walk);
            held |= built.held;
            joint |= built.joint;
            whole &= built.whole;
            types.push(built.ty);
        }
        walk.mappers = around;
        walk.seen = seen;
        if !held && !joint {
            return None;
        }
        let stated = self.get_return_type_of_signature(signature);
        let stated = self.seen_through(stated, &walk.mappers);
        types.extend(self.primitives_of(stated));
        Some(Built {
            ty: self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
            held,
            called: true,
            narrowed: false,
            joint,
            whole,
        })
    }

    /// The primitive members of `t`.
    fn primitives_of(&mut self, t: TypeId) -> Vec<TypeId> {
        let members = match &self.ty(t).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![t],
        };
        members
            .into_iter()
            .filter(|&member| self.ty(member).flags.intersects(TypeFlags::PRIMITIVE))
            .collect()
    }

    /// The pin's type of the expression `value`: the one it kept, or that of
    /// a check of it again, as an error's elaboration checks a value's
    /// parts, whose sites are the program's own.
    pub(super) fn type_of_value(&mut self, value: Node) -> TypeId {
        let kept = self
            .type_node_links
            .try_get(value)
            .map(|links| links.resolved_type)
            .filter(|kept| kept.is_some());
        if let Some(kept) = kept {
            return kept;
        }
        if let Some(&checked) = self.strict_check.fresh.checked.get(&value) {
            return checked;
        }
        let keeping = self
            .strict_check
            .deciding
            .then_some(self.flow_loop_stack.len());
        let ty = self.check_again(value, keeping);
        if self.strict_check.deciding {
            self.strict_check.fresh.checked.insert(value, ty);
        }
        ty
    }

    /// The type a check of the expression `value` gives it again, `keeping`
    /// those of its parts ([`Checker::keep_checked`]) where it is given.
    pub(super) fn check_again(&mut self, value: Node, keeping: Option<usize>) -> TypeId {
        let around = std::mem::replace(&mut self.strict_check.fresh.keeping, keeping);
        let saved = std::mem::replace(&mut self.strict_check.elaborating, true);
        // (The first check of it is the program's: a call that it resolves is not again, so that
        // its arguments are recorded here alone.)
        let ty = if self.is_in_a_file_to_come(value) {
            self.check_expression(value)
        } else {
            self.elaborating_quietly(|c| c.check_expression(value))
        };
        self.strict_check.elaborating = saved;
        self.strict_check.fresh.keeping = around;
        ty
    }

    /// Notes that the program's check is past the statements of `source_file`, whose sites are
    /// decided now.
    pub(super) fn note_checked_file(&mut self, source_file: Node) {
        self.strict_check.fresh.files.insert(source_file);
    }

    /// Whether a site that is decided now, as its own file's check ends, asks of `value` in a file
    /// that the program's check has not come to.
    pub(super) fn is_in_a_file_to_come(&self, value: Node) -> bool {
        self.strict_check.deciding
            && !(self.strict_check.fresh.files).contains(&get_source_file_of_node(self.ast, value))
    }

    /// Whether the program's check is past the statements of `file`.
    pub(super) fn is_a_checked_file(&self, file: Node) -> bool {
        self.strict_check.fresh.files.contains(&file)
    }

    /// How many files the program's check is past the statements of.
    pub(super) fn checked_files(&self) -> usize {
        self.strict_check.fresh.files.len()
    }

    /// The signature that `call` is resolved to: by a check of it, where the program's has not come
    /// to its file.
    pub(super) fn signature_called(&mut self, call: Node) -> Option<SignatureId> {
        if self.resolved_call(call).is_none() && self.is_in_a_file_to_come(call) {
            self.type_of_value(call);
        }
        self.resolved_call(call)
    }

    /// A check of the expression `node` gave `ty`. Where it is a part of a
    /// value being checked again ([`Checker::type_of_value`]), that is kept
    /// as the part's own type: a value is so checked once, however many
    /// values it is a part of. Not what a check for an inference gave, nor
    /// one in a loop that the flow walk has not finished.
    #[inline]
    pub(in crate::checker) fn keep_checked(&mut self, node: Node, ty: TypeId, mode: CheckMode) {
        if let Some(loops) = self.strict_check.fresh.keeping
            && mode == CheckMode::NORMAL
            && self.flow_loop_stack.len() == loops
        {
            self.strict_check.fresh.checked.insert(node, ty);
        }
    }

    pub(super) fn seen_through(&mut self, t: TypeId, mappers: &[MapperId]) -> TypeId {
        mappers
            .iter()
            .fold(t, |t, &mapper| self.instantiate_type(t, mapper))
    }

    /// The pin's type `t` of a value that other places may hold.
    fn elsewhere(&mut self, t: TypeId, mappers: &[MapperId]) -> Built {
        let widened = self.get_widened_type(t);
        let ty = self.seen_through(widened, mappers);
        Built {
            ty,
            held: false,
            called: false,
            narrowed: false,
            joint: false,
            whole: self.is_all_primitive(ty),
        }
    }

    /// What `root` builds in a walk of its own: where that ends at values
    /// past its depth, again once each of these is followed from there, so
    /// that a type does not depend on the values asked about before it. All
    /// within [`STEPS`].
    fn followed<R>(&mut self, root: impl Fn(&mut Self, &mut Walk) -> R) -> R {
        let mut walk = Walk::new();
        let mut tried: FxHashSet<Asked> = FxHashSet::default();
        loop {
            let built = root(self, &mut walk);
            let mut pending = walk.again(&mut tried);
            if pending.is_empty() {
                return built;
            }
            while let Some(&(value, seen)) = pending.last() {
                walk.seen = seen;
                self.fresh_type(value, None, &mut walk);
                walk.seen = Seen::default();
                let below = walk.again(&mut tried);
                if below.is_empty() {
                    pending.pop();
                }
                pending.extend(below);
            }
        }
    }

    /// The type of the expression `value`, of the pin's type `known` (none:
    /// asked for), with each part of it that is made there held at its site
    /// alone (the module documentation).
    pub(super) fn fresh_type(
        &mut self,
        value: Node,
        known: Option<TypeId>,
        walk: &mut Walk,
    ) -> Built {
        let ast = self.ast;
        let value = past_transparent(ast, value);
        if value.is_nil() {
            return self.elsewhere(self.undefined_type, &[]);
        }
        let plain = walk.mappers.is_empty();
        let asked = (value, walk.seen);
        if plain && let Some(&(built, cast)) = self.strict_check.fresh.types.get(&asked) {
            walk.cast |= cast;
            return built;
        }
        if plain && let Some(&(built, cast)) = walk.met.get(&asked) {
            walk.cut = true;
            walk.cast |= cast;
            return built;
        }
        let taken = walk.take();
        if plain && !taken && walk.steps > 0 {
            walk.deferred.push(asked);
        }
        // (A function that calls itself: its own result is the pin's.)
        if !taken || !self.strict_check.fresh.building.insert(value) {
            let ty = known.unwrap_or_else(|| self.type_of_value(value));
            walk.give_back(taken);
            walk.cut = true;
            return self.elsewhere(ty, &walk.mappers);
        }
        let around = walk.enter();
        let built = match value.kind(ast) {
            SyntaxKind::ConditionalExpression => {
                let ways = [value.when_true(ast), value.when_false(ast)];
                self.fresh_union(&ways, None, walk)
            }
            SyntaxKind::BinaryExpression
                if walk.seen.below && self.is_aliasing_assignment(value) =>
            {
                let ty = known.unwrap_or_else(|| self.type_of_value(value));
                let placed = if plain && !walk.is_at_the_site() {
                    self.of_its_only_place(value, ty)
                } else {
                    None
                };
                Some(Built {
                    ty: placed.unwrap_or(ty),
                    held: false,
                    called: false,
                    narrowed: false,
                    joint: placed.is_some(),
                    whole: false,
                })
            }
            SyntaxKind::BinaryExpression => self.fresh_operator(value, walk),
            SyntaxKind::ObjectLiteralExpression => {
                let ty = known
                    .filter(|&known| self.object_literal_of(known) == Some(value))
                    .unwrap_or_else(|| self.type_of_value(value));
                self.fresh_object(value, ty, walk)
                    .or_else(|| self.fresh_copies(value, ty, walk))
            }
            SyntaxKind::ArrayLiteralExpression => {
                let ty = known
                    .filter(|&known| {
                        self.ty(known)
                            .object_flags
                            .intersects(ObjectFlags::ARRAY_LITERAL)
                    })
                    .unwrap_or_else(|| self.type_of_value(value));
                self.fresh_array(value, ty, walk)
            }
            SyntaxKind::CallExpression => self.fresh_call(value, walk),
            SyntaxKind::NewExpression => self.fresh_construction(value, walk),
            SyntaxKind::Identifier => self.fresh_name(value, walk),
            SyntaxKind::NonNullExpression => {
                let built = self.fresh_type(value.expression(ast), None, walk);
                Some(Built {
                    ty: self.get_non_nullable_type(built.ty),
                    ..built
                })
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.fresh_part(value, walk)
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if let Some(made) = cast_value(ast, value) =>
            {
                self.fresh_cast(value, made, known, walk)
            }
            // (An `as const` literal's own type is the assertion's.)
            SyntaxKind::AsExpression if is_const_assertion(ast, value) => {
                let literal = past_transparent(ast, value.expression(ast));
                matches!(
                    literal.kind(ast),
                    SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
                )
                .then(|| self.fresh_type(literal, None, walk))
            }
            _ => None,
        };
        let built = match built {
            Some(built) => built,
            None => match (walk.seen.tests != Tests::After)
                .then(|| self.type_before_tests_of_part(value))
                .flatten()
            {
                Some(before) => {
                    let ty = if walk.seen.tests == Tests::Both {
                        let stated = self.type_of_value(value);
                        self.type_of_both(stated, before)
                    } else {
                        before
                    };
                    Built {
                        narrowed: true,
                        ..self.elsewhere(ty, &walk.mappers)
                    }
                }
                None => {
                    let ty = known.unwrap_or_else(|| self.type_of_value(value));
                    let placed = if !plain {
                        None
                    } else if walk.is_at_the_site() {
                        self.with_placed_arrays(value, ty, walk.seen.placed)
                    } else {
                        self.of_its_only_place(value, ty)
                    };
                    Built {
                        joint: placed.is_some(),
                        ..self.elsewhere(placed.unwrap_or(ty), &walk.mappers)
                    }
                }
            },
        };
        walk.give_back(taken);
        self.strict_check.fresh.building.remove(&value);
        if plain && walk.cut {
            walk.met.insert(asked, (built, walk.cast));
        } else if plain {
            let found = (built, walk.cast);
            self.strict_check.fresh.types.insert(asked, found);
        }
        walk.leave(around);
        built
    }

    /// What the cast `cast`, of the pin's type `known`, is of: `value`, as it
    /// is made there, where the type that the cast names tells it
    /// ([`Checker::is_told_by_its_cast`], D-1882). TypeScript marks no literal
    /// under a cast fresh, so its type lists its members ([`Seen::listed`]).
    fn fresh_cast(
        &mut self,
        cast: Node,
        value: Node,
        known: Option<TypeId>,
        walk: &mut Walk,
    ) -> Option<Built> {
        walk.cast = true;
        if !walk.seen.casts {
            return None;
        }
        let seen = walk.see(Seen {
            listed: true,
            joint: false,
            ..walk.seen
        });
        let made = self.fresh_type(value, None, walk);
        walk.seen = seen;
        if !made.held {
            return None;
        }
        let named = known.unwrap_or_else(|| self.type_of_value(cast));
        let named = self.elsewhere(named, &walk.mappers).ty;
        // (The pin's type of the cast does not tell what it is of.)
        self.is_told_by_its_cast(made.ty, named).then_some(Built {
            called: true,
            ..made
        })
    }

    /// The type of a value that is of both the object types `stated` and
    /// `before`; `before` where either is another type.
    fn type_of_both(&mut self, stated: TypeId, before: TypeId) -> TypeId {
        let one = |c: &Self, ty| c.ty(ty).flags.intersects(TypeFlags::OBJECT);
        if one(self, stated) && one(self, before) {
            self.get_intersection_type(&[stated, before])
        } else {
            before
        }
    }

    /// The object literal, or the rest of a pattern, of the pin's type `ty`, where
    /// that is of a mapped type whose members the copy may write
    /// ([`Checker::copy_of_mapped`]).
    fn fresh_copy(&mut self, ty: TypeId, walk: &Walk) -> Option<Built> {
        let made = self.elsewhere(ty, &walk.mappers);
        let ty = self.copy_of_mapped(made.ty)?;
        Some(Built {
            ty,
            joint: true,
            ..made
        })
    }

    /// The object literal `literal` of the pin's type `ty`, which may hold itself:
    /// what is known of it is which copies it writes.
    fn fresh_copies(&mut self, literal: Node, ty: TypeId, walk: &mut Walk) -> Option<Built> {
        if !walk.is_at_the_site() {
            let made = self.elsewhere(ty, &walk.mappers);
            return self.literal_with_its_copies(literal, made.ty, walk);
        }
        // (At the site itself the literal's type is TypeScript's, which marks it fresh.)
        let made = self.literal_with_its_copies(literal, ty, walk);
        Some(made.unwrap_or_else(|| Built {
            ty,
            ..self.elsewhere(ty, &walk.mappers)
        }))
    }

    /// The value of the name `name`, where it alone reads a variable
    /// ([`Checker::read_once`]) at the type that has: its initializer's. Of a
    /// name that other places read, one of the type they agree on
    /// ([`Checker::joint_type`]), which they hold too.
    fn fresh_name(&mut self, name: Node, walk: &mut Walk) -> Option<Built> {
        if self.copy_named(name).is_some() {
            let ty = self.type_of_value(name);
            return self.fresh_copy(ty, walk);
        }
        // (What an assignment gave to a place too is read there besides.)
        let is_of_a_place = walk.is_at_the_site() && self.may_hold_an_empty_array(name);
        let alone = self.read_once(name).filter(|&value| {
            !(is_of_a_place && self.is_aliasing_assignment(past_transparent(self.ast, value)))
        });
        let Some(value) = alone else {
            if let Some(element) = self.fresh_step(name, walk) {
                return Some(element);
            }
            if !walk.seen.joint {
                return None;
            }
            let joint = if self.aliased_empty_array(name).is_some() {
                self.joint_type_of_an_alias(name)
            } else {
                self.joint_type(name)
            };
            let Ok(ty) = joint else {
                // (What is built around it is not kept.)
                walk.cut = true;
                return None;
            };
            let ty = ty?;
            // (Those that agree may say nothing of an empty array there.)
            let placed = if is_of_a_place {
                self.with_placed_arrays(name, ty, walk.seen.placed)
            } else {
                None
            };
            let ty = placed.unwrap_or(ty);
            return Some(Built {
                joint: true,
                whole: false,
                ..self.elsewhere(ty, &walk.mappers)
            });
        };
        // (Its name says that its members are not to be written.)
        if is_const_assertion(self.ast, past_transparent(self.ast, value)) {
            return None;
        }
        let mut names = self.written_names();
        if !self.has_its_own_type(name, &mut names) {
            return None;
        }
        let seen = walk.see(Seen {
            below: false,
            listed: true,
            ..walk.seen
        });
        let built = self.fresh_type(value, None, walk);
        walk.seen = seen;
        // (The pin's type of the name does not tell what it holds.)
        (built.held || built.joint).then_some(Built {
            called: true,
            ..built
        })
    }

    /// The element that `name` alone reads at each step of what gives it
    /// ([`Checker::step_read_once`]), of an array or an iterator made there.
    fn fresh_step(&mut self, name: Node, walk: &mut Walk) -> Option<Built> {
        let given = match self.step_read_once(name)? {
            Step::Iterated(given) => given,
            Step::Given(call) => {
                let method = self.method_of_the_library(call)?;
                let (owner, _) = self.names_of_a_librarys(method)?;
                if !matches!(owner, "Array" | "ReadonlyArray") {
                    return None;
                }
                self.receiver_of(call)?
            }
        };
        // (What an empty array is of is told by the places it is at.)
        if self.may_hold_an_empty_array(name) || self.is_narrowed(name) {
            return None;
        }
        // (A primitive of the element is the pin's: what gives it takes no step.)
        self.read_through(name)?;
        let seen = walk.see(Seen {
            below: false,
            listed: true,
            ..walk.seen
        });
        let element = self.elements_given(given, walk);
        walk.seen = seen;
        element.and_then(|element| self.element_taken(element, &[]))
    }

    /// The member or the element that `access` reads of a value made there,
    /// which nothing holds but through it: what a call returns, the elements
    /// of an array it makes, a literal's by any of the keys the access may
    /// have.
    fn fresh_part(&mut self, access: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let listed = walk.seen.listed || !reads_literals_alone(ast, access);
        let seen = walk.see(Seen {
            listed,
            ..walk.seen
        });
        let receiver = self.fresh_type(access.expression(ast), None, walk);
        walk.seen = seen;
        if !receiver.held && !receiver.joint {
            return None;
        }
        // (A read the pin rejects has an error of its own.)
        let stated = self.type_of_value(access);
        if self.ty(stated).flags.intersects(TypeFlags::ANY) {
            return None;
        }
        let names = self.names_read(access);
        let mut types = Vec::new();
        for member in self.union_members(receiver.ty) {
            // (Past `?.`, or a use the pin rejects.)
            if self.ty(member).flags.intersects(TypeFlags::NULLABLE) {
                continue;
            }
            if !self.ty(member).flags.intersects(TypeFlags::OBJECT) {
                return None;
            }
            let found: Vec<SymbolId> = names
                .iter()
                .map(|name| self.get_property_of_type(member, name))
                .filter(|property| property.is_some())
                .collect();
            if !names.is_empty() && found.len() == names.len() {
                for property in found {
                    types.push(self.get_type_of_symbol(property));
                }
                continue;
            }
            // (Of every key, whichever is read.)
            let key = if self.is_array_type(member) || self.is_tuple_type(member) {
                self.number_type
            } else {
                self.string_type
            };
            let element = self.get_index_type_of_type(member, key);
            if element.is_nil() {
                return None;
            }
            types.push(element);
        }
        let held = types.iter().any(|&ty| self.is_held_type(ty));
        if !held && !receiver.joint {
            return None;
        }
        // (An element that may be missing, a chain's `undefined`.)
        let stated = self.seen_through(stated, &walk.mappers);
        types.extend(self.primitives_of(stated));
        Some(Built {
            ty: self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
            held,
            called: true,
            narrowed: false,
            joint: receiver.joint,
            whole: receiver.whole,
        })
    }

    /// The names that `access` may read a member by; none where it is not
    /// known.
    pub(super) fn names_read(&mut self, access: Node) -> Vec<Name> {
        let ast = self.ast;
        if access.kind(ast) == SyntaxKind::PropertyAccessExpression {
            return vec![access.name(ast).text_name(ast)];
        }
        let key = self.type_of_value(access.argument_expression(ast));
        let key = self.get_base_constraint_or_type(key);
        let mut names = Vec::new();
        for key in self.union_members(key) {
            if !self.is_type_usable_as_property_name(key) {
                return Vec::new();
            }
            let text = self.get_property_name_from_type(key);
            names.push(ast.names.intern(&text));
        }
        names
    }

    /// The union of the values `ways`, and of `beside` where given.
    fn fresh_union(
        &mut self,
        ways: &[Node],
        beside: Option<Built>,
        walk: &mut Walk,
    ) -> Option<Built> {
        let mut parts: Vec<Built> = beside.into_iter().collect();
        for &way in ways {
            parts.push(self.fresh_type(way, None, walk));
        }
        Some(self.united(&parts))
    }

    fn united(&mut self, parts: &[Built]) -> Built {
        let types: Vec<TypeId> = parts.iter().map(|part| part.ty).collect();
        Built {
            ty: self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
            held: parts.iter().any(|part| part.held),
            called: parts.iter().any(|part| part.called),
            narrowed: parts.iter().any(|part| part.narrowed),
            joint: parts.iter().any(|part| part.joint),
            whole: parts.iter().all(|part| part.whole),
        }
    }

    /// The value of a comma's last operand, or of either operand of a
    /// logical operator, the left one's as the operator leaves it.
    fn fresh_operator(&mut self, value: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let operator = value.operator_token(ast).kind(ast);
        if operator == SyntaxKind::CommaToken {
            return Some(self.fresh_type(value.right(ast), None, walk));
        }
        if !matches!(
            operator,
            SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::AmpersandAmpersandToken
        ) {
            return None;
        }
        let mut left = self.fresh_type(value.left(ast), None, walk);
        left.ty = match operator {
            SyntaxKind::QuestionQuestionToken => self.get_non_nullable_type(left.ty),
            SyntaxKind::BarBarToken => self.remove_definitely_falsy_types(left.ty),
            _ => self.extract_definitely_falsy_types(left.ty),
        };
        self.fresh_union(&[value.right(ast)], Some(left), walk)
    }

    /// The object literal `literal`, of the pin's type `ty` (a union where a
    /// spread's is one), with each member it writes by a value made there.
    fn fresh_object(&mut self, literal: Node, ty: TypeId, walk: &mut Walk) -> Option<Built> {
        let members = match &self.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        if self.may_hold_itself(literal, &members) {
            return None;
        }
        let mut parts = Vec::with_capacity(members.len());
        for member in members {
            if self.object_literal_of(member) != Some(literal) {
                return None;
            }
            parts.push(self.fresh_object_part(literal, member, walk)?);
        }
        Some(self.united(&parts))
    }

    /// Whether a function that the object literal `literal` holds may keep
    /// the literal by its `this`: one written there, one a spread gives, or
    /// one whose type is a function's that may read it. `parts` are the
    /// pin's type of the literal, or the members of its union.
    fn may_hold_itself(&mut self, literal: Node, parts: &[TypeId]) -> bool {
        if let Some(&known) = self.strict_check.fresh.held_by_itself.get(&literal) {
            return known;
        }
        let ast = self.ast;
        let found = holds_itself(ast, literal)
            || literal.properties(ast).iter().any(|property| {
                property.kind(ast) == SyntaxKind::SpreadAssignment && {
                    let ty = self.type_of_value(property.expression(ast));
                    self.may_hold_a_function(ty)
                }
            })
            || parts.iter().any(|&part| {
                self.get_properties_of_type(part)
                    .into_iter()
                    .any(|property| {
                        let ty = self.get_type_of_symbol(property);
                        let written = self.sym(property).value_declaration;
                        self.may_read_this(ty, literal)
                            || written.is_some()
                                && written.parent(ast) == literal
                                && match self.method_of_a_member(ty, written) {
                                    Ok(Read::Of(ty)) => self.may_read_this(ty, literal),
                                    Ok(Read::Untold) => true,
                                    Ok(Read::None) | Err(Undecided) => false,
                                }
                    })
            });
        self.strict_check
            .fresh
            .held_by_itself
            .insert(literal, found);
        found
    }

    /// Whether a function of the type `ty`, or of a member of the union it
    /// is, declares its `this`, or is a method written elsewhere than in
    /// `literal`, which reads the one of its own object or class.
    fn may_read_this(&mut self, ty: TypeId, literal: Node) -> bool {
        let ast = self.ast;
        let members = match &self.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        members.into_iter().any(|member| {
            self.get_signatures_of_type(member, SignatureKind::CALL)
                .to_vec()
                .into_iter()
                .any(|signature| {
                    let signature = self.sig(signature);
                    let declaration = signature.declaration;
                    signature.this_parameter.is_some()
                        || declaration.is_some()
                            && matches!(
                                declaration.kind(ast),
                                SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature
                            )
                            && declaration.parent(ast) != literal
                })
        })
    }

    fn fresh_object_part(&mut self, literal: Node, ty: TypeId, walk: &mut Walk) -> Option<Built> {
        if !self.ty(ty).flags.intersects(TypeFlags::OBJECT) {
            return None;
        }
        let ast = self.ast;
        self.resolve_structured_type_members(ty);
        // (A member written before a spread or a computed name may have the
        // value of either: one that a computed name's fits is either.)
        let replaced = literal
            .properties(ast)
            .iter()
            .filter(|property| property.kind(ast) == SyntaxKind::SpreadAssignment)
            .map(|property| property.pos(ast))
            .last();
        let unnamed = self.written_by_a_key(literal);
        let keyed = unnamed.last().map(|property| property.pos(ast));
        let by_a_key: FxHashSet<Node> = unnamed.iter().copied().collect();
        let mut keys = self.fresh_values_of_keys(&unnamed, walk);
        let spread = if unnamed.is_empty() {
            self.fresh_spread(literal, walk)
        } else {
            None
        };
        let before: FxHashSet<Name> = if spread.is_some() {
            literal
                .properties(ast)
                .iter()
                .filter_map(|property| self.name_it_writes(property))
                .collect()
        } else {
            FxHashSet::default()
        };
        let members = self.symbols.new_table();
        let (mut called, mut narrowed, mut joint, mut whole) = (false, false, false, true);
        let properties = self.get_properties_of_object_type(ty);
        // (Seen through a mapper, the literal is built at each call.)
        if !walk.mappers.is_empty() {
            walk.steps = walk.steps.saturating_sub(properties.len());
        }
        for property in properties {
            let stated = self.get_type_of_symbol(property);
            let declaration = self.sym(property).value_declaration;
            let named = declaration.is_some()
                && declaration.parent(ast) == literal
                && !by_a_key.contains(&declaration);
            let beside = named && replaced.is_some_and(|replaced| declaration.pos(ast) <= replaced);
            let value = named.then(|| match declaration.kind(ast) {
                SyntaxKind::PropertyAssignment => Some(declaration.initializer(ast)),
                SyntaxKind::ShorthandPropertyAssignment => Some(declaration.name(ast)),
                _ => None,
            });
            // (What a later spread gives beyond its type may stand for the
            // member, so nothing of it is told but which type a name had
            // before its tests, I-1831.)
            let value = value.filter(|_| !beside || walk.seen.tests != Tests::After);
            let name = self.sym(property).name.clone();
            let built = value.flatten().and_then(|value| {
                let part = self.fresh_type(value, Some(stated), walk);
                (!beside || part.narrowed && !part.held).then_some((value, part))
            });
            let part = match built {
                Some((value, part)) => self
                    .written_or_keyed((value, part), &mut keys, &name)
                    .unwrap_or_else(|| self.elsewhere(stated, &walk.mappers)),
                None => spread
                    .filter(|_| declaration.is_nil() || declaration.parent(ast) != literal)
                    .and_then(|spread| self.spread_part((spread, &before), (&name, stated)))
                    .or_else(|| self.member_with_its_copies(literal, property, walk))
                    .unwrap_or_else(|| self.elsewhere(stated, &walk.mappers)),
            };
            called |= part.called;
            narrowed |= part.narrowed;
            joint |= part.joint;
            whole &= part.whole;
            let member = if part.ty == stated {
                property
            } else {
                self.create_symbol_with_type(property, part.ty)
            };
            self.symbols.set(members, &name, member);
        }
        let (symbol, flags) = (self.ty(ty).symbol, self.ty(ty).object_flags);
        let infos = self.ty(ty).as_structured_type().index_infos_list().to_vec();
        let mut index_infos = Vec::with_capacity(infos.len());
        if !infos.is_empty() {
            let part = self.fresh_keyed_part(literal, walk);
            for info in infos {
                let info = self.index_info(info);
                let (key, stated, readonly) = (info.key_type, info.value_type, info.is_readonly);
                let part = match part {
                    Some(part) => part,
                    None => self.elsewhere(stated, &walk.mappers),
                };
                called |= part.called;
                narrowed |= part.narrowed;
                joint |= part.joint;
                whole &= part.whole;
                index_infos.push(self.new_index_info(key, part.ty, readonly, Node::NIL, &[]));
            }
        }
        let made = self.new_anonymous_type(symbol, members, &[], &[], &index_infos);
        self.ty_mut(made).object_flags |= flags
            & (ObjectFlags::OBJECT_LITERAL
                | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL
                | ObjectFlags::CONTAINS_SPREAD)
            | ObjectFlags::HELD_HERE;
        if walk.seen.listed {
            let unlisted = if replaced.is_some() && !spread.is_some_and(|s| self.lists_all(s.ty)) {
                Some(Unlisted::BySpread)
            } else {
                keyed.map(|_| Unlisted::ByAKey)
            };
            if let Some(unlisted) = unlisted {
                self.strict_check.fresh.unlisted.insert(made, unlisted);
            }
        }
        Some(Built {
            ty: made,
            held: true,
            called,
            narrowed,
            joint,
            whole,
        })
    }

    /// Whether a value of the built type `ty` has the members its type lists
    /// and no other.
    fn lists_all(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().all(|member| {
            let ty = self.ty(member);
            ty.flags.intersects(TypeFlags::PRIMITIVE)
                || ty.object_flags.intersects(ObjectFlags::HELD_HERE)
                    && !self.strict_check.fresh.unlisted.contains_key(&member)
        })
    }

    /// Whether the value of the built type `source` may hold a member that
    /// the type tells nothing of, of a name a target asks for (`optional`)
    /// or of any.
    pub(super) fn may_hold_unlisted(&self, source: TypeId, optional: bool) -> bool {
        match self.strict_check.fresh.unlisted.get(&source) {
            Some(Unlisted::BySpread) => true,
            Some(Unlisted::ByAKey) => optional,
            None => false,
        }
    }

    /// The members that the object literal `literal` writes by a computed
    /// name whose key is not known.
    fn written_by_a_key(&mut self, literal: Node) -> Vec<Node> {
        let ast = self.ast;
        let properties = literal.properties(ast).iter();
        properties
            .filter(|&property| {
                if property.kind(ast) == SyntaxKind::SpreadAssignment
                    || has_plain_name(ast, property)
                {
                    return false;
                }
                self.computed_key(property)
                    .is_some_and(|key| !self.is_type_usable_as_property_name(key))
            })
            .collect()
    }

    /// What the computed names of the members `unnamed` write.
    fn fresh_values_of_keys(&mut self, unnamed: &[Node], walk: &mut Walk) -> Keys {
        let ast = self.ast;
        let mut keys = Keys {
            steps: STEPS,
            ..Keys::default()
        };
        let mut alike = true;
        let mut by_key: FxHashMap<TypeId, usize> = FxHashMap::default();
        let mut written: Vec<(TypeId, i32, Vec<Option<Built>>)> = Vec::new();
        for &property in unnamed {
            let Some(key) = self.computed_key(property) else {
                continue;
            };
            let value = (property.kind(ast) == SyntaxKind::PropertyAssignment)
                .then(|| self.fresh_type(property.initializer(ast), None, walk));
            alike &= value.is_some_and(|value| {
                let one = *keys.one.get_or_insert(value.ty);
                value.whole && self.is_type_identical_to(value.ty, one)
            });
            let at = *by_key.entry(key).or_insert(written.len());
            match written.get_mut(at) {
                Some((_, last, values)) => {
                    *last = property.pos(ast);
                    values.push(value);
                }
                None => written.push((key, property.pos(ast), vec![value])),
            }
        }
        if !alike {
            keys.one = None;
        }
        for (key, last, values) in written {
            // (Of one value, however many write it.)
            let values: Option<Vec<Built>> = values.into_iter().collect();
            let value = values.map(|values| self.united(&values));
            keys.each.push(Keyed { key, last, value });
        }
        keys
    }

    /// The member `name` that an object literal writes by the expression
    /// `value`, of the built type `part`, or one of the computed names `keys`
    /// after it that may be the name, where what each writes fits the member;
    /// none where one does not, is written as no value, or the literal's steps
    /// are spent.
    fn written_or_keyed(
        &mut self,
        (value, part): (Node, Built),
        keys: &mut Keys,
        name: &Name,
    ) -> Option<Built> {
        let one = keys.one.filter(|_| part.whole);
        if one.is_some_and(|one| self.is_type_identical_to(part.ty, one)) {
            return Some(part);
        }
        let at = value.pos(self.ast);
        let mut parts = vec![part];
        for keyed in &keys.each {
            keys.steps = keys.steps.checked_sub(1)?;
            if keyed.last < at || !self.may_be_named(keyed.key, name) {
                continue;
            }
            let written = keyed.value?;
            // (Each member is of all of them.)
            keys.steps = keys
                .steps
                .checked_sub(self.union_members(written.ty).len())?;
            // (No member of a primitive is written.)
            if self.is_all_primitive(written.ty) {
                continue;
            }
            if !self.is_type_assignable_to(written.ty, part.ty) {
                return None;
            }
            parts.push(written);
        }
        Some(if parts.len() == 1 {
            part
        } else {
            self.united(&parts)
        })
    }

    /// The one value that the object literal `literal` spreads: its members
    /// are the literal's own, a copy.
    fn fresh_spread(&mut self, literal: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let mut spread = None;
        for property in literal.properties(ast).iter() {
            if property.kind(ast) == SyntaxKind::SpreadAssignment
                && spread.replace(property.expression(ast)).is_some()
            {
                return None;
            }
        }
        let built = self.fresh_type(spread?, None, walk);
        (built.held || built.joint).then_some(built)
    }

    /// The member `name`, of the pin's type `stated`, that the value an
    /// object literal spreads, `spread`, gives it; the literal writes those of
    /// `before` too. A spread of one of several
    /// values (a conditional's) makes a literal of each, whose member is of any
    /// of them that has one (I-1525).
    fn spread_part(
        &mut self,
        (spread, before): (Built, &FxHashSet<Name>),
        (name, stated): (&Name, TypeId),
    ) -> Option<Built> {
        let members = self.union_members(spread.ty);
        let several = members.len() > 1;
        let mut types = Vec::with_capacity(members.len());
        let mut lacking = false;
        for member in members {
            let flags = self.ty(member).flags;
            if several && flags.intersects(TypeFlags::PRIMITIVE) {
                lacking = true;
                continue;
            }
            if !flags.intersects(TypeFlags::OBJECT) {
                return None;
            }
            let property = self.get_property_of_type(member, name);
            if several && property.is_nil() {
                lacking = true;
                continue;
            }
            // (The type that a `const`'s uses agree on may tell its members by an
            // index signature alone.)
            if spread.joint
                && property.is_nil()
                && let Some(keyed) = self.part_type(member, &Part::Member(name.clone()))
            {
                types.push(keyed);
                continue;
            }
            if property.is_nil()
                || self
                    .sym(property)
                    .flags
                    .intersects(SymbolFlags::OPTIONAL | SymbolFlags::ACCESSOR)
            {
                return None;
            }
            let ty = self.get_type_of_symbol(property);
            // (One that is not of this literal's member, a discriminant's. A
            // narrowed name's type before its tests is wider than the
            // member's.)
            if several
                && !self.is_type_assignable_to(ty, stated)
                && !(spread.narrowed && self.is_type_assignable_to(stated, ty))
            {
                return None;
            }
            types.push(ty);
        }
        // (A member written before the spread is kept where that has none.)
        let kept = lacking && before.contains(name);
        if types.is_empty() || kept {
            return None;
        }
        let ty = self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL);
        Some(Built {
            ty,
            held: self.is_held_type(ty),
            called: true,
            narrowed: spread.narrowed,
            joint: spread.joint,
            whole: spread.whole,
        })
    }

    /// Whether a value of the type `ty` is one that this module marked.
    fn is_held_type(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().any(|member| {
            self.ty(member)
                .object_flags
                .intersects(ObjectFlags::HELD_HERE)
        })
    }

    /// Whether each value of the type `ty` is one that this module marked.
    fn is_wholly_held(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().all(|member| {
            self.ty(member)
                .object_flags
                .intersects(ObjectFlags::HELD_HERE)
        })
    }

    /// What a member of the object literal `literal` that a computed name
    /// writes may be: one of its values; none where another member's kind is
    /// written there.
    fn fresh_keyed_part(&mut self, literal: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let mut values = Vec::new();
        for property in literal.properties(ast).iter() {
            if property.kind(ast) != SyntaxKind::PropertyAssignment {
                return None;
            }
            values.push(property.initializer(ast));
        }
        self.fresh_union(&values, None, walk)
    }

    /// The array literal `literal`, of the pin's type `ty`, an array's or a
    /// tuple's, with each element made there.
    fn fresh_array(&mut self, literal: Node, ty: TypeId, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        // (A spread of a union's value makes a union of tuples.)
        let is_tuple = self.is_tuple_type(ty);
        if !is_tuple && !self.is_array_type(ty) {
            return None;
        }
        let elements: Vec<Node> = literal.elements(ast).iter().collect();
        let stated = self.get_type_arguments(ty).to_vec();
        if is_tuple {
            let spread = elements
                .iter()
                .any(|&element| is_spread_element(ast, element));
            let mut parts = Vec::with_capacity(stated.len());
            for (position, &part) in stated.iter().enumerate() {
                parts.push(match elements.get(position) {
                    Some(&element)
                        if !spread && element.kind(ast) != SyntaxKind::OmittedExpression =>
                    {
                        self.fresh_type(element, Some(part), walk)
                    }
                    _ => self.elsewhere(part, &walk.mappers),
                });
            }
            return self.held_reference(ty, &parts);
        }
        // (An empty literal's element type is the pin's own.)
        if elements.is_empty() {
            let element = stated.first().copied()?;
            let part = Built {
                ty: element,
                held: false,
                called: false,
                narrowed: false,
                joint: false,
                whole: true,
            };
            return self.held_reference(ty, &[part]);
        }
        // (The type of an only element is the elements'.)
        let all = stated.first().copied()?;
        let only = (elements.len() == 1).then_some(all);
        let element = self.fresh_elements(&elements, all, only, walk);
        let made = self.held_reference(ty, &[element])?;
        // (A copy of an empty array, whose type the pin's is: it does not tell that
        // this one is made here.)
        let called = made.called || self.is_empty_array_literal_type(ty);
        Some(Built { called, ..made })
    }

    /// The elements that an array given `elements`, each a value or a spread,
    /// is made of, of the pin's type `all`; `only`: that of an only one.
    fn fresh_elements(
        &mut self,
        elements: &[Node],
        all: TypeId,
        only: Option<TypeId>,
        walk: &mut Walk,
    ) -> Built {
        let ast = self.ast;
        let mut parts = Vec::with_capacity(elements.len());
        for &element in elements {
            parts.push(match element.kind(ast) {
                SyntaxKind::OmittedExpression => {
                    let undefined = self.undefined_type;
                    self.elsewhere(undefined, &[])
                }
                SyntaxKind::SpreadElement => {
                    match self.elements_given(element.expression(ast), walk) {
                        Some(part) => part,
                        // (Another iterable's elements: the pin's type of
                        // the literal's.)
                        None => self.elsewhere(all, &walk.mappers),
                    }
                }
                _ => self.fresh_type(element, only, walk),
            });
        }
        self.united(&parts)
    }

    /// The array that `construction` makes, a `new` or a call of the default
    /// library's `Array` by its name (a subclass's constructor may keep it):
    /// of the elements it is given, or of none, by a length or no argument
    /// (O-180 leaves no other use of a length than a `fill` at once).
    fn fresh_construction(&mut self, construction: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let name = constructed_array(ast, construction)?;
        let mut names = self.written_names();
        let array = self.sure_value(name, &mut names)?;
        if !self.is_librarys(array, &mut names) {
            return None;
        }
        let stated = self.type_of_value(construction);
        if !self.is_array_type(stated) {
            return None;
        }
        let signature = self.resolved_call(construction)?;
        let declaration = self.declared_as(signature);
        if declaration.is_nil() {
            return None;
        }
        let takes_elements = declaration
            .parameters(ast)
            .iter()
            .any(|parameter| parameter.dot_dot_dot_token(ast).is_some());
        let elements: Vec<Node> = construction.arguments(ast).iter().collect();
        let element = if takes_elements && !elements.is_empty() {
            let all = self.get_type_arguments(stated).first().copied()?;
            let seen = walk.see(Seen {
                listed: true,
                ..walk.seen
            });
            let element = self.fresh_elements(&elements, all, None, walk);
            walk.seen = seen;
            // (An argument that is no element has the call's own error, and
            // the array is of the type that the call resolved to.)
            let resolved = self.elsewhere(all, &walk.mappers);
            if walk.seen.tests == Tests::After
                && !self.is_type_assignable_to(element.ty, resolved.ty)
            {
                resolved
            } else {
                element
            }
        } else {
            Built {
                ty: self.never_type,
                held: false,
                called: false,
                narrowed: false,
                joint: false,
                whole: true,
            }
        };
        self.held_reference(stated, &[element]).map(|built| Built {
            called: true,
            ..built
        })
    }

    /// What the value `iterable` gives as it is iterated: an array's elements,
    /// the entries that a `Map` makes, or what an iterator made there gives;
    /// none of another iterable.
    fn elements_given(&mut self, iterable: Node, walk: &mut Walk) -> Option<Built> {
        let built = self.fresh_type(iterable, None, walk);
        if let Some(elements) = self.elements_of(built) {
            return Some(elements);
        }
        let mut parts = Vec::new();
        for member in self.union_members(built.ty) {
            if built.held && self.is_the_iterator(member) {
                let ty = self.get_type_arguments(member).first().copied()?;
                parts.push(Built { ty, ..built });
                continue;
            }
            let entry = self.entry_of_map(member)?;
            if self.gives_made_entries("Map", ITERATOR_METHOD).ok() != Some(true) {
                return None;
            }
            parts.push(self.made_entry(entry)?);
        }
        Some(self.united(&parts))
    }

    /// The tuple type `entry` of an entry that the library makes as it gives
    /// it, of parts that its container holds.
    fn made_entry(&mut self, entry: TypeId) -> Option<Built> {
        let parts: Vec<Built> = self
            .get_type_arguments(entry)
            .to_vec()
            .into_iter()
            .map(|part| self.elsewhere(part, &[]))
            .collect();
        let entry = self.held_reference(entry, &parts)?;
        Some(Built {
            called: true,
            whole: false,
            ..entry
        })
    }

    /// The type `ty` with each tuple it may be held where it is given.
    pub(super) fn with_tuples_held(&mut self, ty: TypeId) -> TypeId {
        let mut types = Vec::new();
        for member in self.union_members(ty) {
            let made = if self.is_tuple_type(member) {
                self.made_entry(member)
            } else {
                None
            };
            types.push(made.map_or(member, |made| made.ty));
        }
        self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL)
    }

    /// Whether the value `value` is an iterator that makes each entry it gives,
    /// whichever it is ([`Checker::library_entries`]).
    pub(super) fn is_iterator_of_made(&mut self, value: Node) -> Result<bool, Undecided> {
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        let made = self.type_as_made(value);
        Ok(self.gives_held_tuples(made))
    }

    /// Drops the types built so far, which rest on an answer that did not hold.
    pub(super) fn build_types_again(&mut self) {
        self.strict_check.fresh.types.clear();
        self.strict_check.fresh.results.clear();
    }

    /// Whether the method `form` of a class returns such an iterator at each
    /// call. It is asked apart from the values being built, of which the
    /// method's own may be one.
    pub(super) fn makes_its_entries(&mut self, form: Node) -> bool {
        let building = std::mem::take(&mut self.strict_check.fresh.building);
        let signature = self.get_signature_from_declaration(form);
        let built = self.followed(|c, walk| c.fresh_result(form, signature, walk));
        self.strict_check.fresh.building = building;
        built.is_some_and(|built| self.gives_held_tuples(built.ty))
    }

    /// Whether each value of the type `ty`, one built here, is an iterator that
    /// gives tuples made as it gives them.
    fn gives_held_tuples(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().all(|member| {
            self.is_the_iterator(member)
                && self
                    .get_type_arguments(member)
                    .first()
                    .copied()
                    .is_some_and(|given| {
                        self.union_members(given).into_iter().all(|given| {
                            self.is_tuple_type(given)
                                && self
                                    .ty(given)
                                    .object_flags
                                    .intersects(ObjectFlags::HELD_HERE)
                        })
                    })
        })
    }

    /// The elements of the arrays `array` is, where each of its members is
    /// one.
    fn elements_of(&mut self, array: Built) -> Option<Built> {
        let members = match &self.ty(array.ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![array.ty],
        };
        let mut types = Vec::new();
        for member in members {
            if !self.is_array_type(member) && !self.is_tuple_type(member) {
                return None;
            }
            let number = self.number_type;
            let element = self.get_index_type_of_type(member, number);
            if element.is_nil() {
                return None;
            }
            types.push(element);
        }
        Some(Built {
            ty: self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
            ..array
        })
    }

    /// The array or tuple type of `like`'s kind, of the elements `parts`,
    /// held at its site alone.
    fn held_reference(&mut self, like: TypeId, parts: &[Built]) -> Option<Built> {
        let target = self
            .ty(like)
            .data
            .as_type_reference()
            .map(|reference| reference.object.target)
            .filter(|target| target.is_some())?;
        let types: Vec<TypeId> = parts.iter().map(|part| part.ty).collect();
        let shared = self.create_normalized_type_reference(target, &types);
        if !self
            .ty(shared)
            .object_flags
            .intersects(ObjectFlags::REFERENCE)
        {
            return None;
        }
        let made = self.clone_type_reference(shared);
        self.ty_mut(made).object_flags |= ObjectFlags::ARRAY_LITERAL
            | ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL
            | ObjectFlags::HELD_HERE;
        Some(Built {
            ty: made,
            held: true,
            called: parts.iter().any(|part| part.called),
            narrowed: parts.iter().any(|part| part.narrowed),
            joint: parts.iter().any(|part| part.joint),
            whole: parts.iter().all(|part| part.whole),
        })
    }

    /// The elements that `flatMap` makes of `given`, what its callback
    /// returns: those of each array, and any other value itself. None where a
    /// value may be an array of another type: an interface over one, or a type
    /// parameter's.
    fn elements_flattened(&mut self, given: Built) -> Option<Built> {
        let mut types = Vec::new();
        for member in self.union_members(given.ty) {
            if !self.is_array_type(member) && !self.is_tuple_type(member) {
                if self.ty(member).flags.intersects(TypeFlags::INSTANTIABLE)
                    || self.is_array_like_type(member)
                {
                    return None;
                }
                types.push(member);
                continue;
            }
            let array = Built {
                ty: member,
                ..given
            };
            types.push(self.elements_of(array)?.ty);
        }
        Some(Built {
            ty: self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
            ..given
        })
    }

    /// The result of the call `call`, of a function the callee surely is, of
    /// the default library's `Array`, or of a method of the library's that makes
    /// an array or gives an element of one.
    fn fresh_call(&mut self, call: Node, walk: &mut Walk) -> Option<Built> {
        let signature = self.resolved_call(call)?;
        let declaration = self.declared_as(signature);
        if declaration.is_nil() {
            // (A union's: an array of the library's whichever it runs.)
            let members = self.members_of_a_library_call(call, signature)?;
            let (member, filled) = members.first().copied()?;
            if members.iter().any(|&(_, other)| other != filled) {
                return None;
            }
            let declaration = self.declared_as(member);
            return self.library_array(call, declaration, walk);
        }
        if self.is_prelude_declaration(declaration) {
            if constructed_array(self.ast, call).is_some() {
                return self.fresh_construction(call, walk);
            }
            if self.makes_entries(declaration) {
                return self.library_entries(call, declaration, walk);
            }
            if self.gives_elements(declaration) {
                return self.library_elements(call, declaration, walk);
            }
            if self.gives_an_element(declaration) {
                return self.library_element(call, declaration, walk);
            }
            return self.library_array(call, declaration, walk);
        }
        if !self.is_surely(call.expression(self.ast), declaration) {
            return None;
        }
        if let Some(positions) = self.gives_back_alone(declaration) {
            return self.fresh_arguments(call, &positions, walk);
        }
        self.fresh_result(declaration, signature, walk)
    }

    /// The result of the call `call` of a function that gives back one of its
    /// arguments, at `positions`, and does nothing else with those.
    fn fresh_arguments(
        &mut self,
        call: Node,
        positions: &[usize],
        walk: &mut Walk,
    ) -> Option<Built> {
        let ast = self.ast;
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        if arguments
            .iter()
            .any(|&argument| is_spread_element(ast, argument))
        {
            return None;
        }
        // (An argument left out is `undefined`.)
        let given: Vec<Node> = positions
            .iter()
            .map(|&position| arguments.get(position).copied().unwrap_or(Node::NIL))
            .collect();
        let seen = walk.see(Seen {
            listed: true,
            ..walk.seen
        });
        let built = self.fresh_union(&given, None, walk);
        walk.seen = seen;
        let built = built?;
        built.held.then_some(Built {
            called: true,
            ..built
        })
    }

    /// The names of the type that declares the default library's method
    /// `declaration`, and of the method.
    pub(super) fn names_of_a_librarys(&self, declaration: Node) -> Option<(&str, &str)> {
        let ast = self.ast;
        let owner = declaration.parent(ast);
        if !matches!(
            owner.kind(ast),
            SyntaxKind::InterfaceDeclaration | SyntaxKind::ClassDeclaration
        ) || !has_plain_name(ast, declaration)
            || !has_plain_name(ast, owner)
        {
            return None;
        }
        Some((owner.name(ast).text(ast), declaration.name(ast).text(ast)))
    }

    /// How the default library's method `declaration` fills the array it
    /// makes, where it makes one ([`MAKES_ARRAYS`]).
    pub(super) fn fills_an_array(&self, declaration: Node) -> Option<Filled> {
        let (owner, method) = self.names_of_a_librarys(declaration)?;
        MAKES_ARRAYS
            .iter()
            .find(|&&(of, name, _)| of == owner && name == method)
            .map(|&(_, _, filled)| filled)
    }

    /// How `call`, of a method of the default library's that makes an array or
    /// gives its receiver back, fills it, and the receiver; none of another.
    pub(super) fn array_of_a_method(&mut self, call: Node) -> Option<(Filled, Node)> {
        let declaration = self.method_of_the_library(call)?;
        Some((self.fills_an_array(declaration)?, self.receiver_of(call)?))
    }

    /// Whether `call` calls a method of the default library's on a value of its
    /// type.
    pub(super) fn calls_the_library(&mut self, call: Node) -> bool {
        self.method_of_the_library(call).is_some()
    }

    /// The default library's method that `call` calls on a value of its type.
    pub(super) fn method_of_the_library(&mut self, call: Node) -> Option<Node> {
        let signature = self.resolved_call(call)?;
        let declaration = self.declared_as(signature);
        let receiver = self.receiver_of(call)?;
        (declaration.is_some()
            && self.is_prelude_declaration(declaration)
            && self.is_a_librarys(receiver, declaration.parent(self.ast)))
        .then_some(declaration)
    }

    /// Whether the default library's method `declaration` returns an iterator
    /// of the entries it makes ([`MAKES_ENTRIES`]).
    fn makes_entries(&self, declaration: Node) -> bool {
        self.names_of_a_librarys(declaration)
            .is_some_and(|names| MAKES_ENTRIES.contains(&names))
    }

    /// Whether the default library's method `declaration` returns an iterator
    /// of an array's elements ([`GIVES_ELEMENTS`]).
    fn gives_elements(&self, declaration: Node) -> bool {
        self.names_of_a_librarys(declaration)
            .is_some_and(|names| GIVES_ELEMENTS.contains(&names))
    }

    /// Whether the default library's method `declaration` returns an element of an
    /// array ([`GIVES_AN_ELEMENT`]).
    fn gives_an_element(&self, declaration: Node) -> bool {
        self.names_of_a_librarys(declaration)
            .is_some_and(|names| GIVES_AN_ELEMENT.contains(&names))
    }

    /// The receiver of `call`, of a method, where it is written as one.
    pub(super) fn receiver_of(&self, call: Node) -> Option<Node> {
        let ast = self.ast;
        let callee = past_transparent(ast, call.expression(ast));
        (callee.kind(ast) == SyntaxKind::PropertyAccessExpression).then(|| callee.expression(ast))
    }

    /// The iterator that `call` of the default library's method `declaration`
    /// returns ([`MAKES_ENTRIES`]), each of whose entries is held by the step
    /// that gives it alone; of a subclass's instance too, as every form that
    /// the program has of the method makes them (I-1704).
    fn library_entries(&mut self, call: Node, declaration: Node, walk: &Walk) -> Option<Built> {
        let receiver = self.receiver_of(call)?;
        let (owner, method) = self.names_of_a_librarys(declaration)?;
        let (owner, method) = (owner.to_string(), method.to_string());
        let of_super = receiver.kind(self.ast) == SyntaxKind::SuperKeyword
            && self.is_the_librarys_super(receiver, &owner);
        if !of_super
            && (!self.is_a_containers(receiver, &owner)
                && !self.is_a_librarys(receiver, declaration.parent(self.ast))
                || self.gives_made_entries(&owner, &method).ok() != Some(true))
        {
            return None;
        }
        let stated = self.type_of_value(call);
        let stated = self.seen_through(stated, &walk.mappers);
        let iterator = self.reference_target(stated)?;
        let entry = self.get_type_arguments(stated).first().copied()?;
        if !self.is_tuple_type(entry) {
            return None;
        }
        let entry = self.made_entry(entry)?;
        Some(Built {
            ty: self.create_type_reference(iterator, &[entry.ty]),
            ..entry
        })
    }

    /// The iterator that `call` of the default library's method `declaration`
    /// returns ([`GIVES_ELEMENTS`]), of the elements of an array made there,
    /// each of which it gives once.
    fn library_elements(
        &mut self,
        call: Node,
        declaration: Node,
        walk: &mut Walk,
    ) -> Option<Built> {
        let receiver = self.receiver_of(call)?;
        if !self.is_a_librarys(receiver, declaration.parent(self.ast)) {
            return None;
        }
        let array = self.fresh_type(receiver, None, walk);
        let elements = self.elements_of(array).filter(|elements| elements.held)?;
        let stated = self.type_of_value(call);
        let iterator = self.reference_target(stated)?;
        Some(Built {
            ty: self.create_type_reference(iterator, &[elements.ty]),
            called: true,
            ..elements
        })
    }

    /// The element that `call` of the default library's method `declaration` gives
    /// ([`GIVES_AN_ELEMENT`]) of an array made there, which the call's arguments do
    /// not keep; or the `undefined` of none.
    fn library_element(&mut self, call: Node, declaration: Node, walk: &mut Walk) -> Option<Built> {
        let receiver = self.receiver_of(call)?;
        let arguments = call.arguments(self.ast);
        if !self.is_a_librarys(receiver, declaration.parent(self.ast))
            || !arguments
                .iter()
                .all(|argument| self.keeps_no_argument(argument))
        {
            return None;
        }
        let array = self.fresh_type(receiver, None, walk);
        let element = self.elements_of(array)?;
        let stated = self.type_of_value(call);
        let missing = self.primitives_of(stated);
        self.element_taken(element, &missing)
    }

    /// `element`, one of an array's that is read there alone, or a value of
    /// `besides`.
    fn element_taken(&mut self, element: Built, besides: &[TypeId]) -> Option<Built> {
        let members = self.union_members(element.ty);
        if !element.held || !members.into_iter().any(|ty| self.is_held_type(ty)) {
            return None;
        }
        let mut types = vec![element.ty];
        types.extend_from_slice(besides);
        Some(Built {
            ty: self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
            called: true,
            ..element
        })
    }

    /// Whether the value of `receiver` is an instance of the prelude's container
    /// `owner`, or of a class or an interface over it, whatever that declares.
    fn is_a_containers(&mut self, receiver: Node, owner: &str) -> bool {
        let ty = self.type_of_value(receiver);
        let ty = self.get_non_nullable_type(ty);
        self.union_members(ty).into_iter().all(|member| {
            let member = self.get_apparent_type(member);
            self.extends_container(member, owner)
        })
    }

    /// The array that `call` of the default library's method `declaration`
    /// makes, where it makes one ([`MAKES_ARRAYS`]).
    fn library_array(&mut self, call: Node, declaration: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let filled = self.fills_an_array(declaration)?;
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let receiver = self.receiver_of(call)?;
        if !self.is_a_librarys(receiver, declaration.parent(ast)) {
            return None;
        }
        if let Filled::ReceiverGiven(position) = filled {
            return self.receiver_given(call, receiver, position, walk);
        }
        let made = match filled {
            Filled::FromIterable => match arguments.as_slice() {
                &[iterable] if !is_spread_element(ast, iterable) => {
                    self.elements_given(iterable, walk)
                }
                &[_, callback, ..] => self.fresh_callback(callback, walk),
                _ => None,
            },
            Filled::ByCallback(position) => arguments
                .get(position)
                .and_then(|&callback| self.fresh_callback(callback, walk)),
            Filled::ByCallbacksArrays(position) => arguments
                .get(position)
                .and_then(|&callback| self.fresh_callback(callback, walk))
                .and_then(|built| self.elements_flattened(built)),
            Filled::FromReceiver | Filled::Receiver => {
                if arguments
                    .iter()
                    .all(|&argument| self.keeps_no_argument(argument))
                {
                    let built = self.fresh_type(receiver, None, walk);
                    if matches!(filled, Filled::Receiver) {
                        return built.held.then_some(Built {
                            called: true,
                            ..built
                        });
                    }
                    built.held.then(|| self.elements_of(built)).flatten()
                } else {
                    None
                }
            }
            Filled::ByTuples => {
                let stated = self.type_of_value(call);
                let stated = self.seen_through(stated, &walk.mappers);
                let entry = self.get_type_arguments(stated).first().copied();
                entry
                    .filter(|&entry| self.is_tuple_type(entry))
                    .and_then(|entry| self.made_entry(entry))
            }
            Filled::ReceiverGiven(_) | Filled::Otherwise => None,
        };
        if matches!(filled, Filled::Receiver) {
            return None;
        }
        // (The elements the method leaves out, and an element another place
        // holds, have the pin's type of the array's.)
        let stated = self.type_of_value(call);
        if !self.is_array_type(stated) {
            return None;
        }
        let part = match made {
            Some(made) => made,
            None => {
                let element = self.get_type_arguments(stated).first().copied()?;
                self.elsewhere(element, &walk.mappers)
            }
        };
        self.held_reference(stated, &[part]).map(|built| Built {
            called: true,
            ..built
        })
    }

    /// The array `receiver`, made there, that `call` of a method gives back
    /// with its argument at `position` among the elements: in place of each
    /// where the method is given no other (`fill(v)`, not `fill(v, 1)`).
    fn receiver_given(
        &mut self,
        call: Node,
        receiver: Node,
        position: usize,
        walk: &mut Walk,
    ) -> Option<Built> {
        let ast = self.ast;
        let stated = self.type_of_value(call);
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        if !self.is_array_type(stated)
            || arguments
                .iter()
                .any(|&argument| is_spread_element(ast, argument))
        {
            return None;
        }
        let &value = arguments.get(position)?;
        let array = self.fresh_type(receiver, None, walk);
        // (On each way out of it.)
        if !self.is_wholly_held(array.ty) {
            return None;
        }
        let seen = walk.see(Seen {
            listed: true,
            ..walk.seen
        });
        let mut element = self.fresh_type(value, None, walk);
        walk.seen = seen;
        if arguments.len() > 1 {
            let kept = self.elements_of(array)?;
            element = self.united(&[kept, element]);
        }
        self.held_reference(stated, &[element]).map(|built| Built {
            called: true,
            ..built
        })
    }

    /// Whether the value of `receiver` is one the default library's type
    /// `owner` is the type of: an array (a regex match, an interface over
    /// one), a string or the constructor itself.
    /// Another type may name the type of `owner`'s method for a function of
    /// its own (`{ slice: string[]["slice"] }`, a `Pick`).
    pub(super) fn is_a_librarys(&mut self, receiver: Node, owner: Node) -> bool {
        let ty = self.type_of_value(receiver);
        let ty = self.get_non_nullable_type(ty);
        self.union_members(ty).into_iter().all(|member| {
            let member = self.get_apparent_type(member);
            let symbol = self.ty(member).symbol;
            self.is_array_type(member)
                || self.is_tuple_type(member)
                || symbol.is_some() && self.sym(symbol).declarations.contains(&owner)
                || self.prelude_container_base(member, ARRAY).is_some()
        })
    }

    /// What the callback `callback` returns, a function written there or one
    /// a name surely is.
    fn fresh_callback(&mut self, callback: Node, walk: &mut Walk) -> Option<Built> {
        let ast = self.ast;
        let callback = past_transparent(ast, callback);
        let ty = self.type_of_value(callback);
        let signature = self.get_single_call_signature(ty);
        if signature.is_nil() {
            return None;
        }
        let declaration = self.sig(signature).declaration;
        if declaration.is_nil() || !self.is_surely(callback, declaration) {
            return None;
        }
        self.fresh_result(declaration, signature, walk)
    }

    /// Whether `argument` of an array's method keeps no element it is given:
    /// a primitive; one of the library's functions ([`READS_ONLY`]); or a
    /// function written there that reads of its parameters only primitives,
    /// and the members its result is.
    fn keeps_no_argument(&mut self, argument: Node) -> bool {
        let ast = self.ast;
        let argument = past_transparent(ast, argument);
        match argument.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {}
            _ => {
                let ty = self.type_of_value(argument);
                return self.is_all_primitive(ty) || self.names_a_reader(argument);
            }
        }
        let mut names: FxHashSet<Name> = FxHashSet::default();
        for parameter in argument.parameters(ast).iter() {
            if !self.adds_names_bound(parameter, &mut names) {
                return false;
            }
        }
        let mut pending = vec![argument.body(ast)];
        while let Some(node) = pending.pop() {
            match node.kind(ast) {
                SyntaxKind::Identifier if names.contains(&node.text_name(ast)) => {
                    if !self.reads_no_part(node) {
                        return false;
                    }
                    continue;
                }
                // (A nested function may run later, or bind the name.)
                _ if is_function_like(ast, node) || is_class_like(ast, node) => return false,
                SyntaxKind::Identifier if node.text(ast) == "arguments" => return false,
                SyntaxKind::PropertyAccessExpression => {
                    pending.push(node.expression(ast));
                    continue;
                }
                _ => {}
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        true
    }

    /// Adds the names that `parameter` binds, its own or its pattern's, each a
    /// part of what the function is given. Not where an initializer or a
    /// computed key runs, which may read another parameter, or where a
    /// pattern's iterator may be a program's, which is given the value itself.
    fn adds_names_bound(&mut self, parameter: Node, names: &mut FxHashSet<Name>) -> bool {
        let ast = self.ast;
        let mut pending = vec![parameter];
        while let Some(bound) = pending.pop() {
            let name = bound.name(ast);
            if name.is_nil() {
                // (A hole of an array pattern.)
                continue;
            }
            if bound.initializer(ast).is_some() || has_computed_key(ast, bound) {
                return false;
            }
            match name.kind(ast) {
                SyntaxKind::Identifier => {
                    names.insert(name.text_name(ast));
                }
                SyntaxKind::ObjectBindingPattern => pending.extend(name.elements(ast).iter()),
                SyntaxKind::ArrayBindingPattern => {
                    let ty = self.get_type_of_node(name);
                    if !self.is_array_type(ty) && !self.is_tuple_type(ty) {
                        return false;
                    }
                    pending.extend(name.elements(ast).iter());
                }
                _ => return false,
            }
        }
        true
    }

    /// Whether `argument` names one of the library's functions that keep
    /// nothing they are given ([`READS_ONLY`]).
    pub(super) fn names_a_reader(&mut self, argument: Node) -> bool {
        let ast = self.ast;
        if argument.kind(ast) != SyntaxKind::Identifier || !READS_ONLY.contains(&argument.text(ast))
        {
            return false;
        }
        let mut names = self.written_names();
        self.sure_value(argument, &mut names)
            .is_some_and(|symbol| self.is_librarys(symbol, &mut names))
    }

    /// Whether the read `name` of a parameter of a function whose caller
    /// drops its result gives no other place an object of the argument: its own
    /// or a member's, of a primitive type, or as the result.
    fn reads_no_part(&mut self, name: Node) -> bool {
        let Some(read) = self.read_through(name) else {
            return true;
        };
        matches!(
            read.parent(self.ast).kind(self.ast),
            SyntaxKind::ArrowFunction | SyntaxKind::ReturnStatement
        )
    }

    /// The outermost access that reads `name`, or a member or an element of it;
    /// none where one of these is a primitive, which no other place can hold.
    fn read_through(&mut self, name: Node) -> Option<Node> {
        let ast = self.ast;
        let mut node = name;
        loop {
            let ty = self.type_of_value(node);
            if self.is_all_primitive(ty) {
                return None;
            }
            let parent = node.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::PropertyAccessExpression => {}
                SyntaxKind::ElementAccessExpression if parent.expression(ast) == node => {}
                _ => return Some(node),
            }
            node = parent;
        }
    }
}

impl Walk {
    /// Whether what is followed now is written in the site's own value, where
    /// TypeScript marks a literal fresh: not by a name, a cast or a function.
    pub(super) fn is_at_the_site(&self) -> bool {
        self.seen.joint && !self.seen.listed
    }

    fn new() -> Walk {
        Walk {
            steps: STEPS,
            depth: DEPTH,
            cut: false,
            cast: false,
            met: FxHashMap::default(),
            deferred: Vec::new(),
            mappers: Rc::from([]),
            seen: Seen::default(),
        }
    }

    /// The walk begins again, at another value: gives the values past its
    /// depth that are to be followed first, each once by `tried`.
    fn again(&mut self, tried: &mut FxHashSet<Asked>) -> Vec<Asked> {
        self.cut = false;
        self.cast = false;
        self.met.clear();
        std::mem::take(&mut self.deferred)
            .into_iter()
            .filter(|&value| tried.insert(value))
            .collect()
    }

    /// The values from here on are reached as `seen` says: how they were.
    fn see(&mut self, seen: Seen) -> Seen {
        std::mem::replace(&mut self.seen, seen)
    }

    /// A value begins, whose own `cut` and `cast` are told apart from those of
    /// what is around it: these.
    fn enter(&mut self) -> (bool, bool) {
        (
            std::mem::take(&mut self.cut),
            std::mem::take(&mut self.cast),
        )
    }

    /// The value ends that began with `around` ([`Walk::enter`]).
    fn leave(&mut self, (cut, cast): (bool, bool)) {
        self.cut |= cut;
        self.cast |= cast;
    }

    /// Whether one more value may be followed, which it then counts.
    fn take(&mut self) -> bool {
        let (Some(steps), Some(depth)) = (self.steps.checked_sub(1), self.depth.checked_sub(1))
        else {
            return false;
        };
        (self.steps, self.depth) = (steps, depth);
        true
    }

    /// The value [`Walk::take`] took, or did not, is left.
    fn give_back(&mut self, taken: bool) {
        if taken {
            self.depth = self.depth.saturating_add(1);
        }
    }
}

/// Whether the element `bound` of an object pattern is named by a computed key.
fn has_computed_key(ast: &Ast, bound: Node) -> bool {
    if bound.kind(ast) != SyntaxKind::BindingElement {
        return false;
    }
    let key = bound.property_name(ast);
    key.is_some() && key.kind(ast) == SyntaxKind::ComputedPropertyName
}
