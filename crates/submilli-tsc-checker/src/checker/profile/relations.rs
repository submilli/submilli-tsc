//! The relation hooks of the `strict` rows of `docs/divergences.md` §6
//! (PRF-004, D-906): the strict check.
//!
//! A hook in the pin's relations would change what the checker computes
//! from them (inference, the choice of an overload, conditional types,
//! narrowing, variances), so the hooks run in a relation of their own: the
//! strict check, a relation of the pin's kind with its own cache, run only
//! at a site that reports a relation the pin's holds. Each hook there only
//! turns true into false; the pin's relation, its cache and its answers to
//! every query stay the pin's, and the strict check only adds diagnostics:
//!
//! - every `checkTypeRelatedToEx` with an error node, and every
//!   `checkTypeRelatedToAndOptionallyElaborate` where the pin relates
//!   ([`Checker::strict_check_related`]);
//! - a call whose resolution succeeded ([`Checker::strict_check_call`],
//!   D-907), so the pin's choice and inference stand (but of an overload
//!   that takes an empty object, [`super::passed_overloads`], before it): its
//!   written type
//!   arguments against their constraints (TS2344); an inferred type
//!   argument the strict check rejects at its constraint is taken as the
//!   constraint, as the pin's inference does for one that fails the pin's;
//!   then the relations the signature's last applicability check kept
//!   (`is_signature_applicable` keeps each argument's relation that held,
//!   [`Checker::note_applicable`]) are related again, reported, up to the
//!   first that fails; no argument expression is checked again, and site 1
//!   does not run inside an applicability check;
//! - a cast the pin accepts ([`Checker::strict_check_assertion`]);
//! - a class's heritage the pin relates unreported and finds to hold
//!   ([`Checker::strict_check_heritage`], D-907), reported as the pin's
//!   `issueMemberSpecificError` reports;
//! - a property's relation to an index signature's type that the pin's
//!   `checkIndexConstraintForProperty` finds to hold
//!   ([`Checker::strict_check_index_constraint`], I-787), reported as its
//!   TS2411.
//!
//! A site met while a run of the strict check is in progress (a
//! declaration the run resolves lazily, whose check reports) is deferred
//! to the source file's end, so the runs follow one another and do not
//! nest (I-786, [`Checker::defers_nested`]).
//!
//! A relation the strict relater starts afresh (a nested `isTypeRelatedTo`)
//! is the pin's; a variance of a generic type or alias the program
//! declares is the strict assignability's own
//! ([`Checker::strict_variances`], D-918), as the pin's measure holds a
//! method's parameters bivariant. A strict failure no hook explains (the hooks
//! are the only difference) is not reported. The strict caches keep, beside
//! each failure a hook caused, that hook (`failed_rows`), so a later run
//! that meets the cached failure names its row with no relation again; and
//! a hook that fired in a relation that holds (an alternative of a union
//! another member satisfies) is no cause of the run's failure
//! ([`Checker::enter_fired_scope`]). A failure the depth's hook caused
//! holds only as deep as it was met, and is related again met with more
//! depth left ([`Checker::cached_failure_stands`]). A hook that cannot
//! decide without resolving a type while a resolution is in progress
//! (O-26's emptiness, in a class's base expression) leaves the run
//! undecided: its site is checked again when the source file's check ends
//! ([`Checker::check_deferred_sites`]), so the strict check resolves nothing
//! the pin's types depend on.
//! In a cast's strict comparability, a pair is held by a key tagged with
//! the cast's orientation (whether the cast's value is the relation's
//! source, [`Checker::oriented_key`]), since O-172 reads which side is the
//! value: a pair related one way is no answer for the other. A reported
//! failure names the
//! row of the first hook that turned the relation false
//! (`Diagnostic::submilli_rule`), so the product and the harness attribute
//! it (D-852).
//!
//! The hooks:
//!
//! - [`Checker::hook_simple_relation`]: rows `nominal-enums` (O-31: a
//!   number of no enum at a numeric enum's type) and `empty-object-type`
//!   (O-26: an empty object type, which a primitive may hold, at
//!   `object`), in the assignability of the simple relation;
//! - [`Checker::hook_relation_depth`]: row `relation-depth` (O-121): the
//!   relation's backstop of 100 levels, where the pin assumes the types
//!   related, is a failure;
//! - [`Checker::hook_cast_call_missing_argument`]: the row of O-172,
//!   `cast-call-missing-argument` (D-907): in a cast's
//!   comparability, a signature of the value that requires a parameter, of
//!   a type that holds no `undefined`, where the cast's type has an
//!   optional or a rest parameter, which lets a call leave it out; it
//!   reads a generic signature's written parameters, and runs wherever the
//!   cast's comparability relates two signatures (a member's function, a
//!   callback's parameter); a rest of a type parameter is read by its
//!   constraint's tuple (I-791); and the row of O-189,
//!   `cast-call-absent-argument` (D-935): such a parameter at a position
//!   past the cast's type's parameters;
//! - [`Checker::hook_method_variance`]: row `method-parameter-variance`
//!   (O-23, D-918): in the strict assignability, the parameters and `this`
//!   of a method, a method signature or a constructor target the program
//!   declares relate contravariantly only (a target the prelude declares
//!   keeps the pin's comparison); [`Checker::hook_variances`] relates two
//!   references to a generic type or alias the program declares by the
//!   variances the strict assignability measures;
//! - [`Checker::hook_callback_return_variance`]: the row of O-24,
//!   `callback-return-variance` (D-918): a callback's results under such a
//!   method relate covariantly only;
//! - [`Checker::hook_rest_function`]: row `rest-and-overrides` (O-35(b),
//!   D-918): a target of a rest parameter is satisfied only by a source of
//!   a rest parameter with as many declared parameters;
//! - [`Checker::hook_predicates`]: rows `guard-false-branch` (O-138: a
//!   type guard is taken only at a guard of its own type) and
//!   `assertion-predicates` (O-139: an assertion's function type is
//!   satisfied only by an assertion that establishes what it asserts), of
//!   signatures the prelude does not declare both of (PRF-006);
//! - [`Checker::hook_nominal_relation`]: rows `nominal-classes` (O-30: a
//!   class's instance type relates only from an instance of the class or
//!   a subclass) and `nominal-method-interfaces` (O-32: an interface with
//!   a method not from a plain object type), before the structural
//!   comparison of two object types (D-924); the values a union of
//!   subtype reduction absorbs are sites of their own
//!   (`profile::absorbed`, [`Checker::strict_check_value`]).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin; each hook's and site's call in the pin's code is
//! marked and listed in `docs/interventions.md`; Go: none.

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
use super::iterable_members::Redeclared;
use super::literal_members::Read;
use super::member_variance::{INDEX_VARIANCE, SpineEntry, UNWIDENED_LITERAL, ValueHold};
use super::pattern_values::{Step, is_in_a_pattern};
use super::shared_parts::Sharing;
use super::shared_type_parameters::SHARED_TYPE_PARAMETER_ASSIGNMENT;
use crate::diagnostics::Message;
use crate::prelude::*;
use submilli_tsc_core::options::{ClassAccessor, ClassInterface};

/// Row `nominal-enums` (O-31).
const NOMINAL_ENUMS: &str = "nominal-enums";
/// Row `empty-object-type` (O-26).
pub(super) const EMPTY_OBJECT_TYPE: &str = "empty-object-type";
pub(super) const ROUTED_PRIMITIVE_VIEW: &str = "routed-primitive-view";
/// Row `relation-depth` (O-121).
const RELATION_DEPTH: &str = "relation-depth";
/// Row `cast-call-missing-argument` (O-172).
const CAST_CALL_MISSING_ARGUMENT: &str = "cast-call-missing-argument";
/// Row `cast-call-absent-argument` (O-189).
const CAST_CALL_ABSENT_ARGUMENT: &str = "cast-call-absent-argument";
/// Row `method-parameter-variance` (O-23).
const METHOD_PARAMETER_VARIANCE: &str = "method-parameter-variance";
/// Row `callback-return-variance` (O-24).
const CALLBACK_RETURN_VARIANCE: &str = "callback-return-variance";
/// Row `rest-and-overrides` (O-35).
const REST_AND_OVERRIDES: &str = "rest-and-overrides";
/// Row `guard-false-branch` (O-138).
const GUARD_FALSE_BRANCH: &str = "guard-false-branch";
/// Row `assertion-predicates` (O-139).
const ASSERTION_PREDICATES: &str = "assertion-predicates";
/// Row `nominal-classes` (O-30).
const NOMINAL_CLASSES: &str = "nominal-classes";
/// Row `nominal-method-interfaces` (O-32).
const NOMINAL_METHOD_INTERFACES: &str = "nominal-method-interfaces";

/// The mark of a key held in a cast's orientation
/// ([`Checker::oriented_key`]): a bit no intersection state has (they are
/// below 4) for a plain key, a change of its hash's high word for a
/// generic one.
#[derive(Clone, Copy)]
struct OrientationMark {
    state: u32,
    hash: u64,
}

impl OrientationMark {
    /// The mark of the pairs related with the functions of the set `number`
    /// (below 2^18) known (D-1006, `StrictCheck::sure`): an answer for that
    /// set alone. The bits 2 to 19 of a plain key.
    const fn of_set(number: u32) -> Self {
        Self {
            state: number << 2,
            hash: 0xc0ac_29b7_c97c_50dd ^ ((number as u64) << 32),
        }
    }
}

/// A pair whose source is the type of a class's method, on a value of the
/// class (D-1006, `StrictCheck::known_function`): no answer for another
/// value of the type.
const KNOWN_FUNCTION: OrientationMark = OrientationMark {
    state: 1 << 22,
    hash: 0x801f_2e28_58ef_c166,
};

/// The cast's value at the key's source.
const VALUE_AT_SOURCE: OrientationMark = OrientationMark {
    state: 1 << 30,
    hash: 0x243f_6a88_85a3_08d3,
};
/// The cast's value at the key's target.
const VALUE_AT_TARGET: OrientationMark = OrientationMark {
    state: 1 << 31,
    hash: 0x9e37_79b9_7f4a_7c15,
};
/// A pair of an aliased value's run (D-933): related with no literal's
/// exemption, so no answer for a run of a value held at its site alone.
const ALIASED_VALUE: OrientationMark = OrientationMark {
    state: 1 << 29,
    hash: 0x4528_21e6_38d0_1377,
};

/// A pair of a flowing assignment value's run (D-933, I-766): aliased,
/// but for the empty array literal's shortcut.
const FLOWING_VALUE: OrientationMark = OrientationMark {
    state: 1 << 26,
    hash: 0x082e_fa98_ec4e_6c89,
};

/// A pair of a run whose value has an assignment's value below it
/// (I-809, `StrictCheck::below`): its literals are held by where they are
/// written, so no answer for another run.
const BELOW_ASSIGNMENT: OrientationMark = OrientationMark {
    state: 1 << 21,
    hash: 0x3f84_d5b5_b547_0917,
};

/// A pair related with no member or container hook (D-933,
/// `StrictCheck::unhooked`), so no answer for a run of the hooks.
const UNHOOKED: OrientationMark = OrientationMark {
    state: 1 << 28,
    hash: 0x1319_8a2e_0370_7344,
};

/// A pair related while row `shared-type-parameter-assignment` asks the
/// pin's relation of a pair its fresh instance failed (D-935 (2),
/// `StrictCheck::pin_signatures`): O-185 is inert there, so no answer for
/// a run where it is not, nor the other way.
const PIN_SIGNATURES: OrientationMark = OrientationMark {
    state: 1 << 24,
    hash: 0x9216_d5d9_8979_fb1b,
};

/// A pair related inside the relation of a pair to a generic target's
/// fresh instance (D-935 (2), `StrictCheck::in_fresh_instance`): a nested
/// pair's fresh failure there is decided by the enclosing pair's pin
/// relation, not its own, so it fails with no cause, and is no answer for
/// a run outside one, nor the other way.
const IN_FRESH_INSTANCE: OrientationMark = OrientationMark {
    state: 1 << 23,
    hash: 0x6c5a_8e2f_d41b_93a7,
};

/// A pair whose source is a type held at the site alone that the pin does
/// not mark fresh (D-933, `StrictCheck::held_source`).
const HELD_SOURCE: OrientationMark = OrientationMark {
    state: 1 << 27,
    hash: 0xa409_3822_299f_31d0,
};

/// A pair of a run whose site writes the empty array literals of its value
/// (D-933, D-1966, `StrictCheck::empty_arrays`): the literal's type is exempt
/// from O-20 and O-33 there, so no answer for another run.
const WROTE_EMPTY_ARRAY: OrientationMark = OrientationMark {
    state: 1 << 25,
    hash: 0xbe54_66cf_34e9_0c6c,
};

/// A pair of two types with no value (`EmptyArrays::Unasked`), whose empty arrays
/// relate as TypeScript's, so no answer for a run of a value.
const NO_VALUE: OrientationMark = OrientationMark {
    state: 1 << 20,
    hash: 0x5a27_1c93_e6f0_4b8d,
};

/// A pair related with no predicate compared (`StrictCheck::trusts_guards`):
/// a run of no cast, so both of a cast's bits mark no pair of one.
const TRUSTED_GUARDS: OrientationMark = OrientationMark {
    state: VALUE_AT_SOURCE.state | VALUE_AT_TARGET.state,
    hash: 0x7137_449f_428a_2f98,
};

/// A pair related while each cast that a function returns has the type it names
/// (`StrictCheck::names_casts`). No other pair has both bits: those of a cast's
/// orientation are comparabilities, held in a cache of their own, and only an
/// assignability has an assignment's value below it.
const NAMED_CASTS: OrientationMark = OrientationMark {
    state: VALUE_AT_SOURCE.state | BELOW_ASSIGNMENT.state,
    hash: 0xc97c_50dd_3f84_d5b5,
};

/// Which relation a relater runs: the pin's, or the strict check's, whose
/// hooks may turn a relation false.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Strictness {
    #[default]
    Pin,
    Strict,
}

/// Which hooks of the strict check a comparison of two signatures
/// (`compareSignaturesRelated`) runs (D-918).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignatureHooks {
    /// None of these: a relation of the pin's, or the strict
    /// comparability, whose cast's hook (O-172) its orientation decides.
    Pin,
    /// The strict assignability's: a target's rest parameter (O-35), a
    /// method's parameters and `this` (O-23) and its callbacks' results
    /// (O-24).
    Assignable,
    /// The strict assignability's, within a callback parameter of a method
    /// the prelude declares: O-35's only, as such a method's parameters
    /// keep TypeScript's bivariance (D-918), its callbacks' results too.
    AssignableUnderPreludeMethod,
}

/// What the first hook that turned a strict relation false found: its row,
/// and the message that says why, with its arguments.
#[derive(Clone, Debug)]
pub(crate) struct Fired {
    pub(super) row: &'static str,
    message: &'static Message,
    args: FiredArgs,
}

/// The arguments of a [`Fired`] message: two types, written out only
/// where the message is reported (a hook fires in unreported relations
/// too, and a type's text grows with its nesting), or texts.
#[derive(Clone, Debug)]
pub(super) enum FiredArgs {
    Types(TypeId, TypeId),
    Texts(Vec<String>),
    /// A member's name.
    Symbol(SymbolId),
    /// A member's name and the source's type as an error displays it
    /// beside the target's (`getTypeNamesForErrorDisplay`).
    MissingIn(SymbolId, TypeId, TypeId),
    /// A type's text.
    Type(TypeId),
    /// A signature's text.
    Signature(SignatureId),
    /// The texts of two predicates.
    Predicates(TypePredicateId, TypePredicateId),
}

/// Where a relation of a call's applicability is checked, for the strict
/// check of the call (site 2): the `this` argument, the argument at a
/// position, or the arguments a rest parameter takes from a position on.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PairPlace {
    This,
    Argument(i32),
    Rest(i32),
}

/// A site's state of the strict check, held apart while a relation of no
/// site's runs ([`Checker::enter_no_site`]).
pub(super) struct SavedSite {
    aliased: bool,
    flowing: bool,
    below: bool,
    unhooked: bool,
    pin_signatures: bool,
    in_fresh_instance: bool,
    trusts_guards: bool,
    names_casts: bool,
    held_source: Option<TypeId>,
    sure: Option<super::sure_functions::Sure>,
    known_function: Option<TypeId>,
    written: Vec<(Node, Node)>,
    empty_arrays: EmptyArrays,
}

/// A relation that held in a call's applicability check
/// (`is_signature_applicable`): its types, where the pin reports it, and
/// its head message.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ApplicablePair {
    source: TypeId,
    target: TypeId,
    place: PairPlace,
    head: &'static Message,
}

/// The relations of the last applicability check that held
/// ([`Checker::note_applicable`]): of the call `node` and the signature
/// `signature`.
#[derive(Debug)]
pub(crate) struct Applicable {
    node: Node,
    signature: SignatureId,
    pairs: Vec<ApplicablePair>,
}

impl Applicable {
    /// The types of each relation: an argument's and its parameter's.
    pub(super) fn types(&self) -> Vec<(TypeId, TypeId)> {
        let types = self.pairs.iter().map(|pair| (pair.source, pair.target));
        types.collect()
    }
}

/// Which side of a cast's strict comparability its value is at the
/// signatures being compared (D-907): the cast's hook (O-172) asks which
/// signature is the value's, and a pair related one way is no answer for
/// the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastValue {
    /// The value's signature is the relation's source.
    Source,
    /// The value's signature is the relation's target (a parameter's or a
    /// `this` type's comparison, which runs against the value's flow).
    Target,
}

impl CastValue {
    /// The other side.
    fn flipped(self) -> Self {
        match self {
            Self::Source => Self::Target,
            Self::Target => Self::Source,
        }
    }
}

/// What a run of the strict check relates for: a site's relation, a
/// cast's value at its type (oriented by the value, D-907), or a cast's
/// proof (D-919).
#[derive(Clone, Copy, Debug)]
pub(super) enum RunOf {
    /// A relation of no cast.
    Plain,
    /// A cast's strict comparability, with the value at this side.
    Cast(CastValue),
    /// Whether a cast's value is proven of its type, so the lowering
    /// needs no check of it at run time (D-919): the strict assignability
    /// with only the hooks of a method's parameters (O-23), of a
    /// callback's results under one (O-24), as the strict variances
    /// measure them, of the depth (O-121), and of the members a cast adds
    /// (O-40, `cast_proofs`); the others keep the pin's answer, as a cast
    /// does (`n as E` of a number at a numeric enum, O-31).
    CastProof,
    /// Whether a value is of a type as it is read now, which a type
    /// predicate says of it (O-43, D-1268): the strict assignability with no
    /// invariance of a writable place (O-20, O-21, O-47), as those rows
    /// speak of what is written through the wider view, and not of what the
    /// value holds.
    Reading,
    /// The strict assignability with no invariance of an array, a container or
    /// a writable member (O-20, O-21): what row `guard-constraint-variance`
    /// (O-434) holds a constraint to. An index signature's (O-47) stays.
    ReadingMembers,
    /// The strict assignability at a parameter that its function only reads
    /// (D-1923, `only_read`), as at its deeply read-only form: that of
    /// [`RunOf::Reading`], where a read-only member may be of a writable one's
    /// place too (O-22).
    OnlyRead,
    /// Whether each value that a site's may be is an object where the site asks
    /// for one (O-26, `object_places`), by a type that tells them apart: as
    /// [`RunOf::OnlyRead`], where each object literal written there has its own
    /// type.
    Objects,
}

/// The writable places that a run of the strict check relates back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlacesHeld {
    /// Each one.
    All,
    /// An index signature's alone ([`RunOf::ReadingMembers`]).
    Indexes,
    /// None ([`RunOf::Reading`]).
    None,
    /// None, and none is asked to be writable ([`RunOf::OnlyRead`]).
    NoneWritten,
    /// As that ([`RunOf::Objects`]).
    NoneOfObjects,
}

impl From<Option<CastValue>> for RunOf {
    fn from(cast: Option<CastValue>) -> Self {
        cast.map_or(Self::Plain, Self::Cast)
    }
}

/// The strict check's state (D-906).
pub struct StrictCheck {
    /// The strict assignability's cache.
    assignable: Rc<RefCell<Relation>>,
    /// The strict comparability's cache: in a cast's check, a pair is held
    /// by a key of the cast's orientation ([`Checker::oriented_key`]), as
    /// the cast's hook answers by it, so a pair related one way is no
    /// answer for the other.
    comparable: Rc<RefCell<Relation>>,
    /// The cache of a cast's proof ([`RunOf::CastProof`]): its hooks are
    /// fewer than the strict assignability's, so a pair it relates is no
    /// answer for that.
    cast_proof: Rc<RefCell<Relation>>,
    /// While a cast's proof runs (and no other run of the strict check
    /// inside it): only the hooks of [`RunOf::CastProof`] run.
    pub(super) proving_cast: bool,
    /// The array literals of the cast that is being proven, where it is asked of
    /// one that holds some (`cast_proofs`).
    pub(super) written_arrays: Option<super::cast_proofs::WrittenArrays>,
    /// The cache of [`RunOf::Reading`]: it relates pairs that the strict
    /// assignability's invariances do not.
    reading_relation: Rc<RefCell<Relation>>,
    /// The cache of [`RunOf::ReadingMembers`], as that.
    reading_members_relation: Rc<RefCell<Relation>>,
    /// The cache of [`RunOf::OnlyRead`], as that.
    only_read_relation: Rc<RefCell<Relation>>,
    /// The cache of [`RunOf::Objects`], as that.
    objects_relation: Rc<RefCell<Relation>>,
    /// The writable places related back: fewer than all while a run of
    /// [`RunOf::Reading`], [`RunOf::ReadingMembers`], [`RunOf::OnlyRead`] or
    /// [`RunOf::Objects`] relates (and no other run of the strict check inside
    /// it).
    places_held: PlacesHeld,
    /// While an overload's compatibility with its implementation is
    /// related (`profile::overloads`), the pair of signatures: row O-35
    /// does not hold at the pair itself, as a call through the overload
    /// runs the implementation by its own signature's slots, with the
    /// arguments the overload's parameters take (D-936); a callback's
    /// signatures below it keep the row.
    pub(super) overload_pair: Option<(SignatureId, SignatureId)>,
    /// What the running strict check found so far (all clear outside
    /// one).
    run: RunState,
    /// While a cast's strict comparability runs (and no relation of the
    /// pin's inside it): which side of the signatures being compared is
    /// the cast's value's. A parameter's or a `this` type's
    /// comparison from source to target, and a callback's results from
    /// target to source, run against the value's flow, and flip it
    /// ([`Checker::flip_cast_value`]).
    cast_value: Option<CastValue>,
    /// The cast whose comparability of its value to its type the pin is
    /// checking, reported at it (the pin's second try,
    /// [`Checker::enter_cast_comparison`]): its strict check is oriented
    /// as a cast's.
    cast_node: Option<Node>,
    /// The relations of the last applicability check that held, which the
    /// strict check of the call it resolves relates again (D-907): the
    /// types the pin checked, so no argument is checked again.
    applicable: Option<Applicable>,
    /// While an overload is asked whether it takes a call's arguments
    /// ([`Checker::ask_overload`]): the rows of the errors, which are not
    /// reported.
    asked: Option<Vec<&'static str>>,
    /// The error node of the relation of an applicability check that is
    /// running (none outside one): its strict check is the call's (site
    /// 2), not site 1's. A check that relation starts (a return type it
    /// resolves first) is of other nodes, and is site 1's. (Also a class's
    /// static side whose instance side the strict check rejected,
    /// [`Checker::check_heritage_sides`].)
    applicability_node: Option<Node>,
    /// How many runs of the strict check are in progress, in which a
    /// relation keeps the hook that fired in it apart from its siblings'
    /// ([`Checker::enter_fired_scope`]).
    running: usize,
    /// While a site deferred by an undecided relation is checked again,
    /// or the absorbed sites are checked at the file's end (D-931; no
    /// resolution is in progress then): the hooks decide.
    pub(super) deciding: bool,
    /// How many relations a hook relates back are in progress
    /// (`relate_back`, PRF-020): such a relation resolves no members the
    /// pin's has not (I-788, D-933).
    pub(super) relating_back: usize,
    /// While a site's value is an aliased one's (D-933, I-766): an
    /// assignment's value is part of it, so no literal the run relates is
    /// held at the site alone; the run's pairs are held by keys of their
    /// own (`oriented_key`).
    pub(super) aliased: bool,
    /// While an aliased run is that of an assignment's value whose own
    /// value flows on into a larger value (D-933, I-766): the empty array
    /// literal's shortcut is taken, as the larger value's site relates
    /// the literal without it.
    pub(super) flowing: bool,
    /// While a site's value has an assignment's value as a part below it
    /// (`[(a = [])]`, I-809): the enclosing literals are held at the site
    /// alone, the literals below an assignment are held at its target
    /// too ([`Checker::is_below_assignment`]); the run's pairs are held by
    /// keys of their own (`oriented_key`).
    pub(super) below: bool,
    /// The nearest assignment whose value each literal met is part of
    /// ([`Checker::nearest_assignment`]), none for one of no assignment
    /// above it on its spine.
    pub(super) nearest_assignments: FxHashMap<Node, Option<Node>>,
    /// How far up each literal met, and each node a walk up from one met, is
    /// told from the other values there ([`Checker::is_told_within`]).
    pub(super) told_within: FxHashMap<Node, super::member_variance::ToldWithin>,
    /// The nodes of the spines met at or below which a value may have the
    /// type of a literal that it is not ([`Checker::note_mixing`]).
    pub(super) mixed: FxHashSet<Node>,
    /// The start of the last spread or computed name of each object literal
    /// met ([`Checker::last_override`]).
    pub(super) last_overrides: FxHashMap<Node, Option<i32>>,
    /// While a strict error is elaborated in its value (I-783): the pin's
    /// elaboration checks the value's parts again, for their types in the
    /// target's context; a site those checks meet that the program's
    /// check met is not checked again ([`Checker::skips_elaborated_site`]).
    pub(super) elaborating: bool,
    /// The sites (their nodes) the program's check met, outside an
    /// elaboration: the relations, calls, casts and comparisons.
    pub(super) program_sites: FxHashSet<Node>,
    /// The sites an elaboration met first (an arrow's body, which the
    /// program checks after its site; a return expression its inference
    /// reaches, checked once): checked there, deferred while a run is in
    /// progress, and dropped where the program's check meets them later.
    pub(super) elaboration_sites: FxHashSet<Node>,
    /// While a member's types are related with no member or container
    /// hook (D-933, `enter_member_hooks`): a method of an array literal
    /// held at its site alone, or a member a class redeclares over a base
    /// class's (O-163); the pairs are held by keys of their own
    /// (`oriented_key`).
    pub(super) unhooked: bool,
    /// While row `shared-type-parameter-assignment` relates a pair whose
    /// fresh instance failed by the pin's relation (D-935 (2),
    /// `enter_pin_signatures`): O-185's hook is inert, so a nested
    /// signature's pair is related as the pin relates it (once, not
    /// again each way), and the pairs are held by keys of their own
    /// (`oriented_key`).
    pub(super) pin_signatures: bool,
    /// While row `shared-type-parameter-assignment` relates a pair to a
    /// generic target's fresh instance (D-935 (2),
    /// `enter_fresh_instance`): a nested pair whose fresh instance fails
    /// asks no pin relation of its own, as the enclosing pair's, with
    /// O-185 inert, decides for every level (one pin relation, not one per
    /// level); the pairs are held by keys of their own (`oriented_key`).
    pub(super) in_fresh_instance: bool,
    /// While an operand that a union absorbed is related, whose value is
    /// held at its context's type alone (`context_places`, D-1012):
    /// [`Checker::hook_predicates`] is inert, as no one calls the value as
    /// the union's guard; the pairs are held by keys of their own
    /// (`oriented_key`).
    pub(super) trusts_guards: bool,
    /// While it is asked whether a cast's type tells what it is of
    /// (`cast_values`, D-1882), or a generic type's variances are measured: a
    /// cast that a function returns has the type it names, so no such question
    /// begins within another; the pairs are held by keys of their own
    /// (`oriented_key`).
    pub(super) names_casts: bool,
    /// The reference whose type before its tests is asked
    /// (`before_tests`, row `narrowed-reference-own-type`).
    pub(super) before_tests: Option<Node>,
    /// By the types before and after a test: what the test left of the first
    /// ([`Checker::hook_type_before_test`]).
    pub(super) tested_types: FxHashMap<(TypeId, TypeId), TypeId>,
    /// A type held at the site alone as a fresh literal's is, though the
    /// pin does not mark it fresh (D-933): an object literal's that a
    /// union absorbed, related at its operand, or a fresh literal's
    /// regular type, which the pin relates to a union's members
    /// (`held_literal_source`, `enter_held_regular`). The pairs of which
    /// it is the source are held by keys of their own (`oriented_key`).
    pub(super) held_source: Option<TypeId>,
    /// While the values of a site are related again (D-1006): the functions
    /// they surely are or hold ([`Checker::sure_functions`]). The pairs of
    /// such a run are held by keys of the set's own (`oriented_key`).
    pub(super) sure: Option<super::sure_functions::Sure>,
    /// While a member's types are related: its type, where the value there
    /// surely is the function a class declares
    /// ([`Checker::class_member_function`], D-1006). The pairs of which it
    /// is the source are held by keys of their own (`oriented_key`).
    pub(super) known_function: Option<TypeId>,
    /// The site's values, each with the top of its spine
    /// ([`Checker::site_spine`], D-933): a literal type the pin does not
    /// mark fresh is held at the site alone only where its literal is
    /// written there, on one of their spines
    /// ([`Checker::is_written_literal`]). The pairs of whose source it is
    /// the type are held by keys of their own (`oriented_key`).
    pub(super) written: Vec<(Node, Node)>,
    /// The top of the spine each node a site's walk met is part of
    /// (`spine_top`).
    pub(super) spine_tops: FxHashMap<Node, Node>,
    /// The facts of the spine below each site's value (`spine_facts`).
    pub(super) spine_facts: FxHashMap<Node, SpineEntry>,
    /// Whether the spine below each site's value holds a part held
    /// elsewhere too (`value_hold`).
    pub(super) spine_holds: FxHashMap<Node, super::member_variance::SpineHold>,
    /// Where the empty array literals of the site's value are written.
    pub(super) empty_arrays: EmptyArrays,
    /// By type: whether a part of it is an empty array literal's (`empty_arrays`).
    pub(super) holding_empty_arrays: FxHashMap<TypeId, bool>,
    /// Whether each function declaration's returns are all literals
    /// written there (`returns_only_literals`, D-933).
    pub(super) literal_returns: FxHashMap<Node, bool>,
    /// What the program's type nodes ask the checker for (`named_types`).
    pub(super) named: super::named_types::NamedTypes,
    /// The type of each assignment's target the strict check met, by the
    /// assignment (`note_assignment_target`), for a site whose value is
    /// the assignment's.
    pub(super) assignment_targets: FxHashMap<Node, TypeId>,
    /// Whether each function and class asked about makes what it gives back
    /// ([`Checker::makes_what_it_gives`]).
    pub(super) given_back: super::given_values::GivenBack,
    /// Whether each generic type met as a container is a mutable one of
    /// the prelude, invariant (O-20, `is_invariant_container`).
    pub(super) containers: FxHashMap<TypeId, bool>,
    /// Whether each class or interface met on a base chain to a prelude
    /// container declares an instance member of a name the container's
    /// declarations hold (I-805 and I-926, `prelude_container_base`): an
    /// override, which may make what the container's members give otherwise.
    /// Kept per class or interface, and container.
    pub(super) container_overrides: FxHashMap<(SymbolId, SymbolId), bool>,
    /// The members that the program's subclasses declare, once asked for
    /// ([`Checker::gives_made_entries`]), and whether each makes the entries it
    /// gives.
    pub(super) redeclared: Option<Redeclared>,
    /// The unions and intersections each of whose members' base types the
    /// strict check found resolved (`hook_unresolved_bases`), which stay
    /// resolved.
    pub(super) bases_resolved: FxHashSet<TypeId>,
    /// The sites whose relation a hook could not decide, or that a run of
    /// the strict check met (I-786), to check again when the source file's
    /// check ends ([`Checker::check_deferred_sites`]).
    pub(super) deferred: Vec<DeferredSite>,
    /// The nodes of the sites met by a run while deferred sites are checked
    /// again, each deferred once more at most ([`Checker::defers_nested`]).
    redeferred: FxHashSet<Node>,
    /// What made each pair the strict caches hold failed fail (D-907), so
    /// that a later run that meets the cached failure names its row
    /// without relating it again, or relates it again where the failure
    /// does not hold.
    failed_rows: FxHashMap<(StrictCache, RelationKey), FailedPair>,
    /// The `new Array(n)`s and `Array(n)`s whose element types are asked for
    /// ([`Checker::hook_filled_array`]).
    pub(super) fillings: super::filled_arrays::Fillings,
    /// Whether each source file met is a library file of the program (the
    /// prelude's, or a package's), for [`Checker::is_prelude_declaration`].
    library_files: FxHashMap<Node, bool>,
    /// The variances the strict assignability measured of each generic
    /// type or alias the program declares ([`Checker::strict_variances`]).
    variances: FxHashMap<SymbolId, MeasuredVariances>,
    /// The generic types and aliases whose variances are being measured,
    /// innermost last: one met again is circular.
    variance_stack: Vec<SymbolId>,
    /// Whether each interface met as a target of the nominal hooks (its
    /// declared type) has a method, own or inherited (O-32,
    /// [`Checker::hook_nominal_relation`]).
    method_interfaces: FxHashMap<TypeId, bool>,
    /// Whether each interface asked of is a class the global scope renders
    /// as an interface beside a value of its name (O-30,
    /// [`Checker::is_class_symbol`]).
    class_interfaces: FxHashMap<SymbolId, bool>,
    /// The pair of an interface's relation to a type it extends, while its
    /// heritage is checked (`checkInterfaceDeclaration`, D-924): an
    /// interface that extends a class declares a type, no value of the
    /// class, so O-30 leaves the pair alone (its values are the row's
    /// where they are held at the class).
    interface_heritage: Option<(TypeId, TypeId)>,
    /// The unions of subtype reduction that dropped members while the
    /// source file is checked, each with the node being checked
    /// (`profile::absorbed`, D-924): checked as the file's check ends.
    pub(super) absorbing: Vec<super::absorbed::AbsorbingUnion>,
    /// While a union that holds no value of the program is made (an
    /// evolving array's final type, an inference, a failed call's combined
    /// signature): the node being checked there and the depth of the type
    /// resolutions (`pushTypeResolution`) then, at which no union is noted
    /// (a check of another node it starts, of a declaration's initializer,
    /// and a resolution it starts, of a function's return type from its
    /// body, note their own).
    pub(super) absorbing_held: Option<(Node, usize)>,
    /// The node that the union being made is noted at, a function whose returns are
    /// united or the name of a pattern that has a default, with the node being
    /// checked and the depth of type resolutions where they are
    /// ([`Checker::uniting_at`]).
    pub(super) uniting_at: Option<(Node, (Node, usize))>,
    /// The join of a reference's types that is being made
    /// (`Checker::join_ways`, I-882).
    pub(super) joining: Option<super::absorbed::Joining>,
    /// By join: whether each value was held at its type before
    /// (`Checker::was_held_before`), which each read past the join asks.
    pub(super) joins_held: FxHashMap<super::absorbed::Join, bool>,
    /// The evolving arrays the flow walk made final at a read of a union
    /// element type, in `submilli` mode (`getFlowTypeOfReference`, D-924):
    /// by the read's source file, each read with its evolving array type,
    /// in the order met; checked as that file's check ends.
    pub(super) evolving_reads: FxHashMap<Node, Vec<(Node, TypeId)>>,
    /// The pairs of `evolving_reads`, each kept once.
    pub(super) evolving_seen: FxHashSet<(Node, TypeId)>,
    /// What the last subtype reduction dropped, in `submilli` mode
    /// (`profile::absorbed`): kept for `getUnionTypeEx`'s cache.
    pub(super) last_dropped: Option<super::absorbed::Dropped>,
    /// What the subtype reductions of the unions `getUnionTypeEx`'s cache
    /// of a union with another type keeps dropped, by the pair of types:
    /// noted at each of its answers.
    pub(super) cached_dropped: FxHashMap<(TypeId, TypeId), super::absorbed::Dropped>,
    /// Each list of members a subtype reduction dropped, once (the pin's
    /// cache of a reduction answers one set at many nodes), with its index:
    /// the notes of one list share it.
    pub(super) dropped_lists: FxHashMap<Rc<[TypeId]>, usize>,
    /// What the strict check of the dropped members keeps for the whole
    /// program (`profile::absorbed`): the pairs that held, the plans.
    pub(super) absorbed: super::absorbed::Shared,
    /// Each generic target signature's instance at fresh clones of its
    /// type parameters, which a source of none of its own is related to
    /// (O-185, `hook_shared_type_parameters`).
    pub(super) fresh_instances: FxHashMap<SignatureId, SignatureId>,
    /// The expressions of the value of the site whose strict check runs
    /// (D-933): an assignment's, an argument's.
    pub(super) site_values: Vec<Node>,
    /// The values (through parentheses) of each site where row
    /// `shared-type-parameter-assignment` (O-185) reported its error to
    /// the checker's diagnostics: row `generic-value-conversions` leaves
    /// a call there to it (I-814,
    /// [`Checker::is_shared_type_parameter_value`]).
    pub(super) shared_type_parameter_values: FxHashSet<Node>,
    /// The parts of each intersection met that is a brand, none of one
    /// that is not (O-28, `brand_parts`).
    pub(super) brands: FxHashMap<TypeId, Option<super::primitive_views::Brand>>,
    /// Row `primitive-weak-comparability`'s answer of a primitive and an
    /// object type, decided (`hook_primitive_weak_comparability`): whether
    /// the target is weak and shares no property with the primitive's
    /// apparent type, of the two types alone.
    pub(super) weak_comparisons: FxHashMap<(TypeId, TypeId), bool>,
    /// What `profile::fresh_values` found of the program's values.
    pub(super) fresh: super::fresh_values::FreshValues,
    /// The parts of values that patterns take (`pattern_values`).
    pub(super) pattern_values: super::pattern_values::PatternValues,
    /// Who else holds what the targets of patterns take (`shared_parts`).
    pub(super) shared_parts: super::shared_parts::SharedParts,
    /// Who holds the empty arrays that sites read (`held_empties`).
    pub(super) held_empties: super::held_empties::HeldEmpties,
    /// What the program assigns to members (`assigned_members`).
    pub(super) assigned_members: super::assigned_members::AssignedMembers,
    /// Which values the reads of variables meet (`met_values`).
    pub(super) met_values: super::met_values::MetValues,
    /// The names `profile::read_once` was asked of.
    pub(super) read_once: super::read_once::ReadOnce,
    /// The types that `profile::joint_types` found.
    pub(super) joint_types: super::joint_types::JointTypes,
    /// The parameters that `profile::only_read` told.
    pub(super) only_read: super::only_read::OnlyRead,
    /// The copies of the generic mapped types that are only read (`mapped_views`).
    pub(super) mapped_copies: super::mapped_views::MappedCopies,
    /// What `profile::sure_functions` found of the program's functions.
    pub(super) functions: super::sure_functions::SureFunctions,
    /// What the sites ask of the unions that dropped a member
    /// (`values_apart`).
    pub(super) apart: super::values_apart::ValuesApart,
    /// The object literals of no member whose type may be another value's too
    /// (`object_places`).
    pub(super) objects: super::object_places::ObjectPlaces,
    /// By object literal: the members of a name not known there, and the
    /// spreads, that it writes (`literal_members`).
    pub(super) unnamed_members: FxHashMap<Node, Rc<[Node]>>,
    /// By object literal and the type a member of it is seen at: which of
    /// its `unnamed_members` give a value that a hook refuses there.
    pub(super) later_values: FxHashMap<(Node, TypeId), Rc<[Node]>>,
    /// By an object literal's type (one of a generic function's has one at each
    /// instance): whether a member of it may keep it by its `this`
    /// ([`Checker::may_keep_its_object`]).
    pub(super) kept_by_a_member: FxHashMap<TypeId, bool>,
    /// By a value written elsewhere than in a literal that holds it: the member
    /// of another object that it is ([`Checker::member_that_it_is`]).
    pub(super) members_that_are: FxHashMap<Node, Read>,
    /// The values of those that a walk before the files are checked found to be a
    /// member of an object, whose type is asked then.
    pub(super) members_to_ask: FxHashSet<Node>,
}

/// What made a pair of a strict cache fail: the first hook that fired in
/// it; the depth of the relating stack where it was met, if the depth's
/// hook turned it false (it fails met as deep or deeper, and is related
/// again met with more depth left); whether a hook was undecided in it (it
/// is related again).
#[derive(Clone, Debug)]
struct FailedPair {
    fired: Option<Fired>,
    depth: Option<usize>,
    undecided: bool,
}

/// What a run of the strict check found so far. Each field but
/// `abandoned` is kept apart per relation ([`Checker::enter_fired_scope`]):
/// a relation that holds drops what its own relations found.
#[derive(Debug, Default)]
struct RunState {
    /// The first hook that turned a relation false.
    fired: Option<Fired>,
    /// The row of the first of those hooks that fired in a relation whose
    /// failure the run reports: on the path its error elaborates. (A
    /// reported run may fail alternatives unreported, as of a union, then
    /// elaborate the one that matches best.)
    reported_row: Option<&'static str>,
    /// Whether the depth's hook turned a relation false (its failure holds
    /// only as deep as it was met).
    depth_failed: bool,
    /// Whether a hook could not decide a relation without resolving a type
    /// while a resolution is in progress (D-907): the relation is taken as
    /// failed, and its site is checked again when the source file's check
    /// ends.
    undecided: bool,
    /// Whether a hook was undecided anywhere in the run (D-907): what it
    /// relates from then on fails, undecided, relating nothing, so that no
    /// other relation (a union's next alternative) resolves the members
    /// the hook left unresolved. Never kept apart per relation.
    abandoned: bool,
}

impl RunState {
    /// Takes what is kept apart per relation, leaving it clear.
    fn take_scoped(&mut self) -> Self {
        Self {
            fired: self.fired.take(),
            reported_row: self.reported_row.take(),
            depth_failed: std::mem::take(&mut self.depth_failed),
            undecided: std::mem::take(&mut self.undecided),
            abandoned: false,
        }
    }

    /// A relation ends, `held` or not, with `before` as what was found
    /// before it: what it found stands only if it failed.
    fn merge_scoped(&mut self, before: Self, held: bool) {
        let inner = self.take_scoped();
        let kept = !held;
        self.fired = before.fired.or(inner.fired.filter(|_| kept));
        self.reported_row = before.reported_row.or(inner.reported_row.filter(|_| kept));
        self.depth_failed = before.depth_failed || kept && inner.depth_failed;
        self.undecided = before.undecided || kept && inner.undecided;
    }
}

/// What a relation of a strict run held apart from the relations around
/// it ([`Checker::enter_fired_scope`]).
#[derive(Debug)]
pub(crate) struct FiredScope(RunState);

/// What a run of the strict check found: whether it relates; the first
/// hook that turned it false; whether a hook could not decide it.
pub(super) struct StrictRun {
    pub(super) related: bool,
    pub(super) fired: Option<Fired>,
    reported_row: Option<&'static str>,
    pub(super) undecided: bool,
}

/// What a site's strict check of a relation the pin's holds did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    /// The strict check relates it too (or reports nothing of it).
    Held,
    /// A hook turned it false: its error is reported.
    Reported,
    /// A hook could not decide it while a resolution was in progress.
    Undecided,
}

/// A hook could not decide a relation while a resolution was in progress.
#[derive(Clone, Copy, Debug)]
pub(super) struct Undecided;

/// The pair that a held value's site relates, and how its run holds the value
/// ([`Checker::decided_hold`]).
struct HeldPair {
    /// As [`Checker::enter_value_hold`]'s.
    aliased: bool,
    below: bool,
    source: TypeId,
    target: TypeId,
    /// The value that is related as if the assignments it is the value of did
    /// not hold it ([`Checker::unrelated_as_made`]); none where it is the site's.
    made: Option<Node>,
}

impl HeldPair {
    /// The pair of the site's own value.
    fn new(aliased: bool, source: TypeId, target: TypeId) -> Self {
        HeldPair {
            aliased,
            below: false,
            source,
            target,
            made: None,
        }
    }

    /// How the site of the expressions `values` holds the value for this pair.
    fn site(&self, values: Vec<Node>) -> HeldSite {
        HeldSite {
            source: self.source,
            values: self.made.map_or(values, |made| vec![made]),
            aliased: self.aliased,
            flowing: false,
            below: self.below,
            exempt: !self.aliased,
        }
    }
}

/// What the places between a site and its value say
/// ([`Checker::places_between`]).
enum Between {
    /// A place's type relates to the site's: what its own site let in, the
    /// site does.
    Vouched,
    /// A write through a place, or through the site's, is one that the other
    /// does not hold.
    Fails(HeldPair),
    /// None fails: the value of the last assignment.
    Value(Node),
}

/// A site's value and how it is held there ([`Checker::at_held_site`]).
struct HeldSite {
    /// Its type, the relation's source.
    source: TypeId,
    /// Its expressions.
    values: Vec<Node>,
    /// As [`Checker::enter_value_hold`]'s.
    aliased: bool,
    flowing: bool,
    below: bool,
    /// Whether a literal it is may be held there alone.
    exempt: bool,
}

/// A site of the strict check whose relation a hook could not decide
/// while a resolution was in progress, checked again when the source
/// file's check ends (D-907).
#[derive(Debug)]
pub(super) enum DeferredSite {
    /// A relation the pin's holds ([`Checker::strict_check_at`]).
    Related {
        source: TypeId,
        target: TypeId,
        kind: RelationKind,
        cast: Option<CastValue>,
        error_node: Node,
        /// The value the pin's error elaborates (none: no elaboration).
        expr: Node,
        head_message: Option<&'static Message>,
        /// The expressions of the relation's value (D-933).
        values: Vec<Node>,
        /// Whether an elaboration met it first (`elaboration_sites`).
        elaborated: bool,
    },
    /// A call ([`Checker::strict_check_applicable`]).
    Call {
        node: Node,
        args: Vec<Node>,
        type_arguments: Vec<Node>,
        signature: SignatureId,
        pairs: Vec<ApplicablePair>,
        /// Whether an elaboration met it first (`elaboration_sites`).
        elaborated: bool,
    },
    /// A heritage clause ([`Checker::strict_check_heritage_at`]), and its
    /// class's static side where the pin's relation of it holds, which
    /// site 1 checks where the heritage clause's check reports nothing.
    Heritage {
        node: Node,
        type_with_this: TypeId,
        base_with_this: TypeId,
        broad_diag: &'static Message,
        static_side: Option<StaticSide>,
    },
    /// A property's relation to an index signature's type
    /// ([`Checker::strict_check_index_constraint_at`], I-787).
    IndexConstraint(IndexConstraintSite),
    /// A comparison the pin accepts ([`Checker::strict_check_comparison`],
    /// O-29).
    Comparison {
        comparison: super::primitive_views::Comparison,
        /// Whether an elaboration met it first (`elaboration_sites`).
        elaborated: bool,
    },
    /// A cast of an empty array that a place holds
    /// ([`Checker::strict_check_cast_of_empties`]).
    Cast {
        node: Node,
        /// Whether an elaboration met it first (`elaboration_sites`).
        elaborated: bool,
    },
    /// The overloads of an implementation the pin finds compatible with it
    /// ([`Checker::strict_check_overloads_at`], I-793).
    Overloads {
        body: Node,
        implementation: SignatureId,
        overloads: Vec<SignatureId>,
    },
}

/// A generic type ([`Checker::hook_variances`]): the target of a
/// reference, or an alias's symbol.
#[derive(Clone, Copy)]
pub(crate) enum Generic {
    Reference(TypeId),
    Alias(SymbolId),
}

/// How the strict assignability relates two references to a generic type
/// or alias the program declares ([`Checker::hook_variances`]).
pub(crate) enum Variances {
    /// By the variances it measured (empty: circular, the pin's `Maybe`).
    Measured(MeasuredVariances),
    /// By their members: a hook could not decide a marker's relation.
    Structural,
}

/// The variances the strict assignability measured of a generic type
/// ([`Checker::strict_variances`]), and the row of the first hook that
/// failed a relation of its marker types (none where none did: they are
/// the pin's), which a relation they fail names
/// ([`Checker::note_variances_failed`]).
#[derive(Clone, Debug)]
pub(crate) struct MeasuredVariances {
    pub(crate) variances: SharedList<VarianceFlags>,
    pub(crate) row: Option<&'static str>,
}

/// The pin's relation of a member to an applicable index signature's
/// type: `source_type`, the member's (`of`), assignable to `value_type`,
/// the type of the signature of `key_type`, reported at `error_node`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct IndexConstraintSite {
    pub(crate) of: IndexConstrained,
    pub(crate) source_type: TypeId,
    pub(crate) key_type: TypeId,
    pub(crate) value_type: TypeId,
    pub(crate) error_node: Node,
}

/// What an index signature constrains.
#[derive(Clone, Copy, Debug)]
pub(crate) enum IndexConstrained {
    /// The property `prop` (`checkIndexConstraintForProperty`, TS2411),
    /// related to `declaration` where it is another node than the error's.
    Property { prop: SymbolId, declaration: Node },
    /// The index signature of `key_type`
    /// (`checkIndexConstraintForIndexSignature`, TS2413).
    IndexSignature { key_type: TypeId },
}

/// The pin's relation of a class's static side to its base's
/// (`checkClassLikeDeclaration`): `source` assignable to `target`, reported
/// at `error_node` by `head_message`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StaticSide {
    pub(crate) source: TypeId,
    pub(crate) target: TypeId,
    pub(crate) error_node: Node,
    pub(crate) head_message: &'static Message,
}

/// Which of the strict check's caches a relation's result is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum StrictCache {
    Assignable,
    Comparable,
    CastProof,
    Reading,
    ReadingMembers,
    OnlyRead,
    Objects,
}

/// The sites of a file's check that wait for its end
/// ([`StrictCheck::set_sites_aside`]).
pub(in crate::checker) struct SitesAside {
    deferred: Vec<DeferredSite>,
    absorbing: Vec<super::absorbed::AbsorbingUnion>,
}

impl StrictCheck {
    /// Takes the sites that wait for the end of a file's check, so that a
    /// check of a part of it again (`Checker::check_anew`) ends with its
    /// own alone.
    pub(in crate::checker) fn set_sites_aside(&mut self) -> SitesAside {
        SitesAside {
            deferred: std::mem::take(&mut self.deferred),
            absorbing: std::mem::take(&mut self.absorbing),
        }
    }

    /// Puts back what [`Self::set_sites_aside`] took.
    pub(in crate::checker) fn put_sites_back(&mut self, sites: SitesAside) {
        self.deferred = sites.deferred;
        self.absorbing = sites.absorbing;
    }

    /// Puts `proofs` in the place of the cache of a cast's proof, which it
    /// gives.
    pub(super) fn replace_cast_proofs(
        &mut self,
        proofs: Rc<RefCell<Relation>>,
    ) -> Rc<RefCell<Relation>> {
        std::mem::replace(&mut self.cast_proof, proofs)
    }

    /// Whether a cast's strict comparability is running (no relation of
    /// the pin's inside it).
    pub(super) fn in_cast(&self) -> bool {
        self.cast_value.is_some()
    }
}

impl Default for StrictCheck {
    fn default() -> Self {
        Self {
            given_back: super::given_values::GivenBack::default(),
            assignable: Rc::new(RefCell::new(Relation::default())),
            comparable: Rc::new(RefCell::new(Relation::default())),
            cast_proof: Rc::new(RefCell::new(Relation::default())),
            proving_cast: false,
            written_arrays: None,
            reading_relation: Rc::new(RefCell::new(Relation::default())),
            reading_members_relation: Rc::new(RefCell::new(Relation::default())),
            only_read_relation: Rc::new(RefCell::new(Relation::default())),
            objects_relation: Rc::new(RefCell::new(Relation::default())),
            places_held: PlacesHeld::All,
            overload_pair: None,
            run: RunState::default(),
            cast_value: None,
            cast_node: None,
            applicable: None,
            asked: None,
            applicability_node: None,
            running: 0,
            deciding: false,
            relating_back: 0,
            aliased: false,
            flowing: false,
            below: false,
            nearest_assignments: FxHashMap::default(),
            told_within: FxHashMap::default(),
            mixed: FxHashSet::default(),
            last_overrides: FxHashMap::default(),
            elaborating: false,
            program_sites: FxHashSet::default(),
            elaboration_sites: FxHashSet::default(),
            unhooked: false,
            pin_signatures: false,
            in_fresh_instance: false,
            trusts_guards: false,
            names_casts: false,
            before_tests: None,
            tested_types: FxHashMap::default(),
            held_source: None,
            sure: None,
            known_function: None,
            written: Vec::new(),
            spine_tops: FxHashMap::default(),
            spine_facts: FxHashMap::default(),
            spine_holds: FxHashMap::default(),
            empty_arrays: EmptyArrays::default(),
            holding_empty_arrays: FxHashMap::default(),
            literal_returns: FxHashMap::default(),
            named: super::named_types::NamedTypes::default(),
            assignment_targets: FxHashMap::default(),
            containers: FxHashMap::default(),
            container_overrides: FxHashMap::default(),
            redeclared: None,
            bases_resolved: FxHashSet::default(),
            deferred: Vec::new(),
            redeferred: FxHashSet::default(),
            failed_rows: FxHashMap::default(),
            fillings: super::filled_arrays::Fillings::default(),
            library_files: FxHashMap::default(),
            variances: FxHashMap::default(),
            variance_stack: Vec::new(),
            method_interfaces: FxHashMap::default(),
            class_interfaces: FxHashMap::default(),
            interface_heritage: None,
            absorbing: Vec::new(),
            absorbing_held: None,
            uniting_at: None,
            evolving_reads: FxHashMap::default(),
            joining: None,
            joins_held: FxHashMap::default(),
            evolving_seen: FxHashSet::default(),
            last_dropped: None,
            cached_dropped: FxHashMap::default(),
            dropped_lists: FxHashMap::default(),
            absorbed: super::absorbed::Shared::default(),
            fresh_instances: FxHashMap::default(),
            site_values: Vec::new(),
            shared_type_parameter_values: FxHashSet::default(),
            brands: FxHashMap::default(),
            weak_comparisons: FxHashMap::default(),
            read_once: super::read_once::ReadOnce::default(),
            joint_types: super::joint_types::JointTypes::default(),
            only_read: super::only_read::OnlyRead::default(),
            mapped_copies: super::mapped_views::MappedCopies::default(),
            fresh: super::fresh_values::FreshValues::default(),
            pattern_values: super::pattern_values::PatternValues::default(),
            shared_parts: super::shared_parts::SharedParts::default(),
            held_empties: super::held_empties::HeldEmpties::default(),
            assigned_members: super::assigned_members::AssignedMembers::default(),
            met_values: super::met_values::MetValues::default(),
            functions: super::sure_functions::SureFunctions::default(),
            apart: super::values_apart::ValuesApart::default(),
            objects: super::object_places::ObjectPlaces::default(),
            unnamed_members: FxHashMap::default(),
            later_values: FxHashMap::default(),
            kept_by_a_member: FxHashMap::default(),
            members_that_are: FxHashMap::default(),
            members_to_ask: FxHashSet::default(),
        }
    }
}

/// The value that the chain of assignments which is a site's one value
/// (`values`) assigns, `v` of `(a = b = v)`; the value itself where it is none,
/// nil where the site has none.
fn last_assigned(ast: &Ast, values: &[Node]) -> Node {
    let &[value] = values else {
        return Node::NIL;
    };
    let mut value = skip_parentheses(ast, value);
    while value.is_some()
        && value.kind(ast) == SyntaxKind::BinaryExpression
        && value.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
    {
        value = skip_parentheses(ast, value.right(ast));
    }
    value
}

/// The count of the tuple `tuple`'s leading required elements, as
/// `getMinArgumentCount` counts a rest of a tuple's.
fn tuple_required_count(checker: &Checker<'_>, tuple: TypeId) -> i32 {
    let target = checker.target_tuple_type(tuple);
    target
        .element_infos
        .iter()
        .position(|info| !info.flags.intersects(ElementFlags::REQUIRED))
        .map_or(target.fixed_length, |index| {
            i32::try_from(index).unwrap_or(i32::MAX)
        })
}

/// Whether a parameter of the type `t` may be left out of a call: its
/// type holds `undefined` (`undefined`, `void`, `unknown`, `any`, or a
/// union with one of them), as the lowering reads a parameter's slot
/// (`admits_undefined`).
fn holds_undefined(checker: &Checker<'_>, t: TypeId) -> bool {
    const HOLDS: TypeFlags = TypeFlags(
        TypeFlags::UNDEFINED.bits()
            | TypeFlags::VOID.bits()
            | TypeFlags::UNKNOWN.bits()
            | TypeFlags::ANY.bits(),
    );
    if t.is_nil() {
        return true;
    }
    let data = checker.ty(t);
    if data.flags.intersects(HOLDS) {
        return true;
    }
    match &data.data {
        TypeData::Union(union) => union
            .union_or_intersection
            .types
            .iter()
            .any(|member| checker.ty(*member).flags.intersects(HOLDS)),
        _ => false,
    }
}

impl Checker<'_> {
    /// Whether a strict error is being elaborated in its value (I-783,
    /// [`StrictCheck::elaborating`]).
    pub(crate) fn is_strict_check_elaborating(&self) -> bool {
        self.strict_check.elaborating
    }

    /// Whether `relation` is one of the strict check's (D-906).
    pub(crate) fn strictness_of(&self, relation: &Rc<RefCell<Relation>>) -> Strictness {
        if Rc::ptr_eq(relation, &self.strict_check.assignable)
            || Rc::ptr_eq(relation, &self.strict_check.comparable)
            || Rc::ptr_eq(relation, &self.strict_check.cast_proof)
            || Rc::ptr_eq(relation, &self.strict_check.reading_relation)
            || Rc::ptr_eq(relation, &self.strict_check.reading_members_relation)
            || Rc::ptr_eq(relation, &self.strict_check.only_read_relation)
            || Rc::ptr_eq(relation, &self.strict_check.objects_relation)
        {
            Strictness::Strict
        } else {
            Strictness::Pin
        }
    }

    /// The kind of the strict check's `relation`; `None` of the pin's.
    pub(crate) fn strict_relation_kind(
        &self,
        relation: &Rc<RefCell<Relation>>,
    ) -> Option<RelationKind> {
        if Rc::ptr_eq(relation, &self.strict_check.assignable)
            || Rc::ptr_eq(relation, &self.strict_check.cast_proof)
            || Rc::ptr_eq(relation, &self.strict_check.reading_relation)
            || Rc::ptr_eq(relation, &self.strict_check.reading_members_relation)
            || Rc::ptr_eq(relation, &self.strict_check.only_read_relation)
            || Rc::ptr_eq(relation, &self.strict_check.objects_relation)
        {
            Some(RelationKind::Assignable)
        } else if Rc::ptr_eq(relation, &self.strict_check.comparable) {
            Some(RelationKind::Comparable)
        } else {
            None
        }
    }

    /// The cache of a relater of `kind` and `strictness`: the pin's
    /// relation, or the strict check's of an assignability (a cast's
    /// proof's or a reading's, while one runs) or a comparability.
    pub(crate) fn relater_relation(
        &self,
        kind: RelationKind,
        strictness: Strictness,
    ) -> &Rc<RefCell<Relation>> {
        match (strictness, kind) {
            (Strictness::Strict, RelationKind::Assignable) if self.strict_check.proving_cast => {
                &self.strict_check.cast_proof
            }
            (Strictness::Strict, RelationKind::Assignable) => match self.strict_check.places_held {
                PlacesHeld::All => &self.strict_check.assignable,
                PlacesHeld::Indexes => &self.strict_check.reading_members_relation,
                PlacesHeld::None => &self.strict_check.reading_relation,
                PlacesHeld::NoneWritten => &self.strict_check.only_read_relation,
                PlacesHeld::NoneOfObjects => &self.strict_check.objects_relation,
            },
            (Strictness::Strict, RelationKind::Comparable) => &self.strict_check.comparable,
            _ => self.relation_of(kind),
        }
    }

    /// Records that a hook of `row` turned a strict relation false, by
    /// `message` of `args`, if no hook has since the check began; and,
    /// where the run reports the relation's failure (`reported`), its row,
    /// if no hook's has.
    pub(super) fn fire(
        &mut self,
        row: &'static str,
        message: &'static Message,
        args: FiredArgs,
        reported: bool,
    ) {
        let run = &mut self.strict_check.run;
        if run.fired.is_none() {
            run.fired = Some(Fired { row, message, args });
        }
        if reported && run.reported_row.is_none() {
            run.reported_row = Some(row);
        }
    }

    /// The texts of the arguments of `fired`'s message.
    fn fired_args(&mut self, fired: &Fired) -> Vec<String> {
        self.fired_texts(&fired.args)
    }

    /// The link of an error's chain that says why `fired`'s hook turned
    /// its relation false.
    pub(super) fn fired_reason(&mut self, fired: &Fired) -> ErrorChain {
        ErrorChain {
            next: None,
            message: fired.message,
            args: self.fired_args(fired),
        }
    }

    /// The texts of `args`.
    pub(super) fn fired_texts(&mut self, args: &FiredArgs) -> Vec<String> {
        match args {
            FiredArgs::Types(source, target) => {
                let source_text = self.type_to_string_exported(*source);
                let target_text = self.type_to_string_exported(*target);
                args![source_text, target_text]
            }
            FiredArgs::Texts(texts) => texts.clone(),
            FiredArgs::Symbol(symbol) => args![self.symbol_to_string(*symbol)],
            FiredArgs::MissingIn(symbol, source, target) => {
                let name = self.symbol_to_string(*symbol);
                let (source_text, _) = self.get_type_names_for_error_display(*source, *target);
                args![name, source_text]
            }
            FiredArgs::Type(t) => args![self.type_to_string_exported(*t)],
            FiredArgs::Signature(signature) => args![self.signature_to_string(*signature)],
            FiredArgs::Predicates(source, target) => {
                let source = self.type_predicate_to_string(*source);
                let target = self.type_predicate_to_string(*target);
                args![source, target]
            }
        }
    }

    /// A relation of the pin's starts: no hook of a cast runs in it. The
    /// state to give back to [`Checker::leave_pin_relation`].
    pub(crate) fn enter_pin_relation(&mut self) -> Option<CastValue> {
        self.strict_check.cast_value.take()
    }

    /// A relation of the pin's that [`Checker::enter_pin_relation`] began
    /// ends.
    pub(crate) fn leave_pin_relation(&mut self, saved: Option<CastValue>) {
        self.strict_check.cast_value = saved;
    }

    /// The pin's comparability of the cast `node`'s value to its type,
    /// reported at `node`, begins: its strict check (site 1) is oriented
    /// as a cast's. The state to give back to
    /// [`Checker::leave_cast_comparison`].
    pub(crate) fn enter_cast_comparison(&mut self, node: Node) -> Option<Node> {
        if !self.skips_elaborated_site(node) {
            self.defer_a_cast_of_empties(node);
        }
        std::mem::replace(&mut self.strict_check.cast_node, Some(node))
    }

    /// The comparison [`Checker::enter_cast_comparison`] began ends.
    pub(crate) fn leave_cast_comparison(&mut self, saved: Option<Node>) {
        self.strict_check.cast_node = saved;
    }

    /// A comparison against the value's flow begins or ends (see
    /// [`StrictCheck::cast_value`]); nothing outside a cast's
    /// strict check.
    pub(crate) fn flip_cast_value(&mut self) {
        if let Some(value) = self.strict_check.cast_value.as_mut() {
            *value = value.flipped();
        }
    }

    /// The key by which a relater of `strictness` holds the pair `key` (its
    /// cache entry and its place on the maybe stack): in a cast's strict
    /// check, a key of the cast's orientation in effect, so a pair related,
    /// or assumed related, in one orientation is no answer for the other
    /// nor outside a cast (D-907 (28)); in an aliased value's run, a key
    /// of its own, as it relates literals with no exemption, and where it
    /// runs no member hook, or exempts the empty array literal, or where `source`, the pair's source, is a type
    /// held at its site alone (D-933): the held source, or a literal the
    /// site writes; plain or generic (a function's return of `T[]`).
    pub(crate) fn oriented_key(
        &self,
        strictness: Strictness,
        key: RelationKey,
        source: TypeId,
    ) -> RelationKey {
        if strictness != Strictness::Strict {
            return key;
        }
        let key = if self.strict_check.aliased {
            Self::marked_key(key, ALIASED_VALUE)
        } else {
            key
        };
        let key = if self.strict_check.flowing {
            Self::marked_key(key, FLOWING_VALUE)
        } else {
            key
        };
        let key = if self.strict_check.below {
            Self::marked_key(key, BELOW_ASSIGNMENT)
        } else {
            key
        };
        let key = if self.strict_check.unhooked {
            Self::marked_key(key, UNHOOKED)
        } else {
            key
        };
        let key = if self.strict_check.pin_signatures {
            Self::marked_key(key, PIN_SIGNATURES)
        } else {
            key
        };
        let key = if self.strict_check.in_fresh_instance {
            Self::marked_key(key, IN_FRESH_INSTANCE)
        } else {
            key
        };
        let key = if self.strict_check.trusts_guards {
            Self::marked_key(key, TRUSTED_GUARDS)
        } else {
            key
        };
        let key = if self.strict_check.names_casts {
            Self::marked_key(key, NAMED_CASTS)
        } else {
            key
        };
        let key = match self.strict_check.empty_arrays {
            _ if self.strict_check.aliased => key,
            EmptyArrays::Here => Self::marked_key(key, WROTE_EMPTY_ARRAY),
            EmptyArrays::Unasked => Self::marked_key(key, NO_VALUE),
            EmptyArrays::Elsewhere | EmptyArrays::Both => key,
        };
        let held = self.is_of_held_source(source)
            || !self.strict_check.written.is_empty()
                && self
                    .object_literal_of(source)
                    .is_some_and(|literal| self.is_written_literal(literal));
        let key = if held {
            Self::marked_key(key, HELD_SOURCE)
        } else {
            key
        };
        let key = if self.strict_check.known_function == Some(source) {
            Self::marked_key(key, KNOWN_FUNCTION)
        } else {
            key
        };
        let key = match &self.strict_check.sure {
            Some(sure) => Self::marked_key(key, OrientationMark::of_set(sure.number())),
            None => key,
        };
        let mark = match self.strict_check.cast_value {
            Some(CastValue::Source) => VALUE_AT_SOURCE,
            Some(CastValue::Target) => VALUE_AT_TARGET,
            None => return key,
        };
        Self::marked_key(key, mark)
    }

    /// `key` with `mark`: its state bits for a plain key, its hash's high
    /// word changed for a generic one.
    fn marked_key(key: RelationKey, mark: OrientationMark) -> RelationKey {
        match key {
            RelationKey::Plain(plain) => RelationKey::Plain(PlainRelationKey {
                intersection_state: plain.intersection_state | mark.state,
                ..plain
            }),
            RelationKey::Generic(hash) => RelationKey::Generic(CacheHashKey {
                hi: hash.hi ^ mark.hash,
                ..hash
            }),
        }
    }

    /// A hook could not decide a relation without resolving members the
    /// pin's relation has not (D-907, I-788): the relation is undecided,
    /// and so is the run from then on (`RunState::abandoned`).
    pub(super) fn abandon_undecided(&mut self) {
        self.strict_check.run.undecided = true;
        self.strict_check.run.abandoned = true;
    }

    /// The strict assignability's relation of `view`, the type of a
    /// writable place of a target, back to `held`, the source's type
    /// there, which the pin related to `view` (PRF-020: a value written
    /// through the target's place is held at the source's): where it
    /// fails, the row `row` fired, as no relation of the pin's asks it
    /// (a hook that fired within it is not the cause, but the depth's,
    /// whose failure holds only as deep as it was met). Its relations
    /// resolve no members the pin's have not
    /// ([`Checker::hook_unresolved_members`]). A run of what a value holds
    /// now ([`RunOf::Reading`]), or at a place that writes none of it
    /// ([`RunOf::OnlyRead`]), relates no place back, and one of
    /// [`RunOf::ReadingMembers`] an index signature's alone.
    pub(super) fn relate_back(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        held: TypeId,
        view: TypeId,
        row: &'static str,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let is_held = match self.strict_check.places_held {
            PlacesHeld::All => true,
            PlacesHeld::Indexes => row == INDEX_VARIANCE,
            PlacesHeld::None | PlacesHeld::NoneWritten | PlacesHeld::NoneOfObjects => false,
        };
        if held == view || !is_held {
            return Ternary::TRUE;
        }
        let before = self.strict_check.run.take_scoped();
        self.strict_check.relating_back = self.strict_check.relating_back.saturating_add(1);
        let related = self.is_related_to_ex(
            r,
            view,
            held,
            RecursionFlags::BOTH,
            report_errors,
            None,
            intersection_state,
        );
        self.strict_check.relating_back = self.strict_check.relating_back.saturating_sub(1);
        let run = &mut self.strict_check.run;
        if related == Ternary::FALSE
            && !run.abandoned
            && run
                .fired
                .as_ref()
                .is_none_or(|fired| fired.row != RELATION_DEPTH)
        {
            run.fired = None;
            run.reported_row = None;
            self.fire(
                row,
                diag::Type_0_is_not_assignable_to_type_1,
                FiredArgs::Types(view, held),
                report_errors,
            );
        }
        self.strict_check
            .run
            .merge_scoped(before, related != Ternary::FALSE);
        related
    }

    /// Whether the running relation is of a place that writes nothing of the
    /// value ([`RunOf::OnlyRead`]).
    pub(super) fn is_only_read(&self) -> bool {
        matches!(
            self.strict_check.places_held,
            PlacesHeld::NoneWritten | PlacesHeld::NoneOfObjects
        )
    }

    /// Whether a relation of a relater of `strictness` fails at once: a
    /// strict one after a hook was undecided in the running check
    /// (`RunState::abandoned`), which marks the relation undecided.
    pub(crate) fn fail_if_abandoned(&mut self, strictness: Strictness) -> bool {
        let run = &mut self.strict_check.run;
        let abandoned = strictness == Strictness::Strict && run.abandoned;
        if abandoned {
            run.undecided = true;
        }
        abandoned
    }

    /// Runs the strict check of `kind` from `source` to `target`, for
    /// `of` (a cast's orientation, or proof), reporting
    /// into `output` at `error_node` (none: unreported): whether it
    /// relates, the first hook that fired, and whether a hook was
    /// undecided.
    pub(super) fn run_strict(
        &mut self,
        source: TypeId,
        target: TypeId,
        kind: RelationKind,
        of: RunOf,
        error_node: Option<Node>,
        head_message: Option<&'static Message>,
        output: Option<&mut Vec<Diagnostic>>,
    ) -> StrictRun {
        let relation = self.relater_relation(kind, Strictness::Strict).clone();
        self.run_strict_by(of, |c| {
            c.check_type_related_to_hooked(
                source,
                target,
                &relation,
                // (The pin's relation takes a nil node as unreported.)
                error_node.unwrap_or(Node::NIL),
                head_message,
                output,
            )
        })
    }

    /// A run of the strict check for `of`, whose relation `relate` relates
    /// (by a strict relater): as [`Checker::run_strict`].
    pub(super) fn run_strict_by(
        &mut self,
        of: RunOf,
        relate: impl FnOnce(&mut Self) -> bool,
    ) -> StrictRun {
        let cast = match of {
            RunOf::Cast(value) => Some(value),
            RunOf::Plain
            | RunOf::CastProof
            | RunOf::Reading
            | RunOf::ReadingMembers
            | RunOf::OnlyRead
            | RunOf::Objects => None,
        };
        let proving_cast = matches!(of, RunOf::CastProof);
        let places_held = match of {
            RunOf::Plain | RunOf::Cast(_) | RunOf::CastProof => PlacesHeld::All,
            RunOf::ReadingMembers => PlacesHeld::Indexes,
            RunOf::Reading => PlacesHeld::None,
            RunOf::OnlyRead => PlacesHeld::NoneWritten,
            RunOf::Objects => PlacesHeld::NoneOfObjects,
        };
        let saved_run = std::mem::take(&mut self.strict_check.run);
        let saved_cast = std::mem::replace(&mut self.strict_check.cast_value, cast);
        let saved_proving = std::mem::replace(&mut self.strict_check.proving_cast, proving_cast);
        let saved_places = std::mem::replace(&mut self.strict_check.places_held, places_held);
        self.strict_check.running = self.strict_check.running.saturating_add(1);
        let related = relate(self);
        self.strict_check.running = self.strict_check.running.saturating_sub(1);
        self.strict_check.cast_value = saved_cast;
        self.strict_check.proving_cast = saved_proving;
        self.strict_check.places_held = saved_places;
        let run = std::mem::replace(&mut self.strict_check.run, saved_run);
        // (A run a hook was undecided in is undecided, though it held: a
        // relation it gave up on may have held for it, as the type
        // arguments of a generic whose variances it could not measure do,
        // `hook_variances`.)
        StrictRun {
            related: related && !run.abandoned,
            fired: run.fired,
            reported_row: run.reported_row,
            undecided: run.abandoned || (!related && run.undecided),
        }
    }

    /// A relation of a strict run begins (`isRelatedToEx`, or a pair
    /// `recursiveTypeRelatedTo` relates): the hook that fired before it,
    /// and whether the depth's or an undecided one had, held apart while
    /// it runs; nothing outside a strict run. To give back to
    /// [`Checker::leave_fired_scope`].
    pub(crate) fn enter_fired_scope(&mut self) -> Option<FiredScope> {
        (self.strict_check.running > 0).then(|| FiredScope(self.strict_check.run.take_scoped()))
    }

    /// `relate`'s relation, apart from the relations around it, and whether
    /// a hook turned it false: what it found is dropped, as the caller
    /// relates again, or as it holds.
    pub(super) fn relate_apart(
        &mut self,
        relate: impl FnOnce(&mut Self) -> Ternary,
    ) -> (Ternary, bool) {
        let scope = self.enter_fired_scope();
        let related = relate(self);
        let by_hook = self.strict_check.run.fired.is_some();
        self.leave_fired_scope(scope, true);
        (related, by_hook)
    }

    /// The relation [`Checker::enter_fired_scope`] began ends, `held` or
    /// not: a hook that fired in a relation that holds (an alternative of
    /// a union another member satisfies) is no cause of the run's failure.
    pub(crate) fn leave_fired_scope(&mut self, scope: Option<FiredScope>, held: bool) {
        if let Some(FiredScope(before)) = scope {
            self.strict_check.run.merge_scoped(before, held);
        }
    }

    /// The pair `key` that a relater of `kind` and `strictness` related,
    /// met at the relating stack's `depth`, ends, `failed` or not, as
    /// [`Checker::leave_fired_scope`]: a strict failure keeps what caused
    /// it beside its cache entry.
    pub(crate) fn leave_pair_scope(
        &mut self,
        scope: Option<FiredScope>,
        kind: RelationKind,
        strictness: Strictness,
        key: RelationKey,
        failed: bool,
        depth: usize,
    ) {
        if failed
            && strictness == Strictness::Strict
            && let Some(cache) = self.strict_cache(kind)
        {
            // (What a failure records replaces what an earlier one did: a
            // failure of no cause stands as the cache's plain failure, so a
            // pair that a deciding check, or a shallower meeting, fails
            // again is not related again.)
            let check = &mut self.strict_check;
            let run = &check.run;
            if run.fired.is_some() || run.depth_failed || run.undecided {
                let failed_pair = FailedPair {
                    fired: run.fired.clone(),
                    depth: run.depth_failed.then_some(depth),
                    undecided: run.undecided,
                };
                check.failed_rows.insert((cache, key), failed_pair);
            } else {
                check.failed_rows.remove(&(cache, key));
            }
        }
        self.leave_fired_scope(scope, !failed);
    }

    /// Whether the failure of the pair `key` that a relater of `kind` and
    /// `strictness` found in its cache, met at the relating stack's
    /// `depth`, holds there (D-907): the pin's does, and a strict one
    /// unless the depth's hook caused it met deeper than `depth` (with
    /// more depth left, it may relate), or a hook was undecided in it and
    /// a deferred site's check is deciding it (outside one, it is
    /// undecided again: [`Checker::note_cached_failure`]).
    pub(crate) fn cached_failure_stands(
        &self,
        kind: RelationKind,
        strictness: Strictness,
        key: RelationKey,
        depth: usize,
    ) -> bool {
        if strictness != Strictness::Strict {
            return true;
        }
        let Some(cache) = self.strict_cache(kind) else {
            return true;
        };
        self.strict_check
            .failed_rows
            .get(&(cache, key))
            .is_none_or(|failed| {
                !(failed.undecided && self.strict_check.deciding)
                    && failed.depth.is_none_or(|failed_at| depth >= failed_at)
            })
    }

    /// A relater of `kind` and `strictness` found the pair `key` failed in
    /// its cache, and the failure stands: a strict failure a hook caused
    /// names that hook, as if it had fired again, one the depth's hook
    /// caused fails by the depth, and one a hook was undecided in is
    /// undecided.
    pub(crate) fn note_cached_failure(
        &mut self,
        kind: RelationKind,
        strictness: Strictness,
        key: RelationKey,
    ) {
        if strictness != Strictness::Strict {
            return;
        }
        let Some(cache) = self.strict_cache(kind) else {
            return;
        };
        let check = &mut self.strict_check;
        if let Some(failed) = check.failed_rows.get(&(cache, key)) {
            let run = &mut check.run;
            if failed.depth.is_some() {
                run.depth_failed = true;
            }
            if failed.undecided {
                run.undecided = true;
                run.abandoned = true;
            }
            if run.fired.is_none() {
                run.fired = failed.fired.clone();
            }
        }
    }

    /// The strict check's cache a strict relater of `kind` reads.
    fn strict_cache(&self, kind: RelationKind) -> Option<StrictCache> {
        match kind {
            RelationKind::Assignable if self.strict_check.proving_cast => {
                Some(StrictCache::CastProof)
            }
            RelationKind::Assignable => Some(match self.strict_check.places_held {
                PlacesHeld::All => StrictCache::Assignable,
                PlacesHeld::Indexes => StrictCache::ReadingMembers,
                PlacesHeld::None => StrictCache::Reading,
                PlacesHeld::NoneWritten => StrictCache::OnlyRead,
                PlacesHeld::NoneOfObjects => StrictCache::Objects,
            }),
            RelationKind::Comparable => Some(StrictCache::Comparable),
            _ => None,
        }
    }

    /// The program's assignability of `source` to `target`, as the
    /// product reports it: in `submilli` mode the pin's and the strict
    /// check's (D-906), which a hint's rewrite must meet to compile;
    /// otherwise the pin's.
    pub fn is_type_assignable_in_profile(&mut self, source: TypeId, target: TypeId) -> bool {
        if !self.is_type_assignable_to(source, target) {
            return false;
        }
        if self.compiler_options.submilli_scope().is_none() {
            return true;
        }
        // (Undecided, while a resolution is in progress, the pin's answer.)
        self.strict_assignable(source, target, RunOf::Plain)
            .unwrap_or(true)
    }

    /// Whether a place of the type `target` takes the value of the expression
    /// `value`, of the type `source`, as the check of a place that it is
    /// written at has it: [`Checker::is_type_assignable_in_profile`], but that
    /// a value which no other place holds (the array of a `split`) need not be
    /// of an invariant type. A query of the layer after the check, which
    /// reports nothing.
    pub fn is_value_taken_in_profile(
        &mut self,
        value: Node,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return self.is_type_assignable_to(source, target);
        }
        self.deciding(|c| c.is_taken_by((source, target), value))
    }

    /// Whether a value of the type `source` is, as it is read now, of the
    /// type `target` in the program's profile: as
    /// [`Checker::is_type_assignable_in_profile`], but for the rows that hold
    /// a writable place to its own type ([`RunOf::Reading`]). A `string[]` is
    /// an `unknown[]` so, though no variable of the one takes the other.
    pub fn is_read_as_in_profile(&mut self, source: TypeId, target: TypeId) -> bool {
        if !self.is_type_assignable_to(source, target) {
            return false;
        }
        if self.compiler_options.submilli_scope().is_none() {
            return true;
        }
        // (Undecided, while a resolution is in progress, the pin's answer.)
        self.strict_assignable(source, target, RunOf::Reading)
            .unwrap_or(true)
    }

    /// Whether a cast's value of type `source` is proven of its type
    /// `target`, so that the lowering checks nothing of it at run time
    /// (D-919): the pin's assignability, and in `submilli` mode the strict
    /// one by the hooks of a method's parameters (O-23) and a callback's
    /// results (O-24) only ([`RunOf::CastProof`]), which the runtime
    /// relies on where TypeScript's bivariance is unsound, the depth's
    /// (O-121), past which nothing is proven, and that of the members a cast
    /// adds to those its value's type declares (O-40, D-1892; O-992). The other
    /// rows leave a cast TypeScript's (`n as E`, O-31; `o as object` of a
    /// `{}`, O-26; a function at a rest parameter's type, O-35).
    pub fn is_cast_proven(&mut self, source: TypeId, target: TypeId) -> bool {
        if !self.is_type_assignable_to(source, target) {
            return false;
        }
        if self.compiler_options.submilli_scope().is_none() {
            return true;
        }
        // (Undecided, while a resolution is in progress, the pin's answer.)
        self.strict_assignable(source, target, RunOf::CastProof)
            .unwrap_or(true)
    }

    /// The strict check's assignability of `source` to `target` for `of`,
    /// unreported; `None` where a hook could not decide it.
    pub(super) fn strict_assignable(
        &mut self,
        source: TypeId,
        target: TypeId,
        of: RunOf,
    ) -> Option<bool> {
        let run = self.run_strict(
            source,
            target,
            RelationKind::Assignable,
            of,
            None,
            None,
            None,
        );
        (!run.undecided).then_some(run.related)
    }

    /// Runs `run` as the deferred sites are checked again, where the
    /// hooks decide (no resolution is in progress): the absorbed sites
    /// (D-924, D-931), checked as the file's check ends just before the
    /// deferred sites, so that a pair the strict caches hold undecided is
    /// decided once, not deferred at each site that meets it.
    pub(super) fn deciding<R>(&mut self, run: impl FnOnce(&mut Self) -> R) -> R {
        let saved = std::mem::replace(&mut self.strict_check.deciding, true);
        let result = run(self);
        self.strict_check.deciding = saved;
        result
    }

    /// The sites a hook could not decide while a resolution was in
    /// progress (D-907), checked again as the source file's check ends:
    /// none is in progress then, and the hooks decide. Reported into the
    /// checker's diagnostics (a caller's `output` is gone by then).
    pub(crate) fn check_deferred_sites(&mut self) {
        let saved = std::mem::replace(&mut self.strict_check.deciding, true);
        // (A deciding check defers no site for a hook, only one its runs
        // meet, each once at most, `defers_nested`: the rounds end.)
        loop {
            let sites = std::mem::take(&mut self.strict_check.deferred);
            if sites.is_empty() {
                break;
            }
            for site in sites {
                // (Each site has the pin's allowance of instantiations of
                // its own, as each expression has.)
                self.instantiation_count = 0;
                match site {
                    DeferredSite::Related {
                        source,
                        target,
                        kind,
                        cast,
                        error_node,
                        expr,
                        head_message,
                        values,
                        elaborated,
                    } => {
                        if self.met_by_the_program_since(elaborated, error_node) {
                            continue;
                        }
                        self.strict_check_site(
                            (source, target),
                            kind,
                            cast,
                            (error_node, expr, head_message),
                            None,
                            &values,
                        );
                    }
                    DeferredSite::Call {
                        node,
                        args,
                        type_arguments,
                        signature,
                        pairs,
                        elaborated,
                    } => {
                        if self.met_by_the_program_since(elaborated, node) {
                            continue;
                        }
                        self.strict_check_applicable(
                            node,
                            &args,
                            &type_arguments,
                            signature,
                            &pairs,
                        );
                    }
                    DeferredSite::IndexConstraint(site) => {
                        self.strict_check_index_constraint_at(site);
                    }
                    DeferredSite::Comparison {
                        comparison,
                        elaborated,
                    } => {
                        if self.met_by_the_program_since(elaborated, comparison.node()) {
                            continue;
                        }
                        self.strict_check_comparison(comparison);
                    }
                    DeferredSite::Cast { node, elaborated } => {
                        if !self.met_by_the_program_since(elaborated, node) {
                            self.strict_check_cast_of_empties(node);
                        }
                    }
                    DeferredSite::Overloads {
                        body,
                        implementation,
                        overloads,
                    } => {
                        self.strict_check_overloads_at(body, implementation, &overloads);
                    }
                    DeferredSite::Heritage {
                        node,
                        type_with_this,
                        base_with_this,
                        broad_diag,
                        static_side,
                    } => {
                        let outcome = self.strict_check_heritage_at(
                            node,
                            type_with_this,
                            base_with_this,
                            broad_diag,
                        );
                        if let Some(side) = static_side
                            && outcome != Outcome::Reported
                        {
                            self.strict_check_at(
                                side.source,
                                side.target,
                                RelationKind::Assignable,
                                RunOf::Plain,
                                (side.error_node, Node::NIL, Some(side.head_message)),
                                None,
                            );
                        }
                    }
                }
            }
        }
        self.strict_check.deciding = saved;
    }

    /// I-783: whether the site of `node`, met now, is not checked: in an
    /// error's elaboration, where the program's check met it (the
    /// elaboration checks the value's parts again, and their sites were
    /// checked where the program was); a site the elaboration meets first
    /// is checked, and noted (`elaboration_sites`). Outside one, the site
    /// is noted as the program's (`program_sites`).
    pub(super) fn skips_elaborated_site(&mut self, node: Node) -> bool {
        if !self.strict_check.elaborating {
            self.strict_check.program_sites.insert(node);
            return false;
        }
        if self.strict_check.program_sites.contains(&node) {
            return true;
        }
        self.strict_check.elaboration_sites.insert(node);
        false
    }

    /// Whether a deferred site of `node` that an elaboration met first
    /// (`elaborated`) was met by the program's check since: that check
    /// is the site's, and the elaboration's is dropped.
    fn met_by_the_program_since(&self, elaborated: bool, node: Node) -> bool {
        elaborated && self.strict_check.program_sites.contains(&node)
    }

    /// I-786: whether the site of `node` is met by a run of the strict
    /// check in progress (a declaration the run resolves lazily, whose
    /// check reports), and so is deferred to the source file's end: the
    /// strict check's runs follow one another, as the pin's resolutions
    /// do, and do not nest (each its own depth of instantiation). While
    /// the hooks decide (the deferred sites checked again, or the absorbed
    /// sites, D-931), a site is deferred once more at most, and run where
    /// it is met after that.
    pub(super) fn defers_nested(&mut self, node: Node) -> bool {
        if self.strict_check.only_read.walking {
            return true;
        }
        self.strict_check.running > 0
            && (!self.strict_check.deciding || self.strict_check.redeferred.insert(node))
    }

    /// Whether the relation reported at `error_node` with `head_message`
    /// is a type argument's at its constraint in a reference to a type
    /// alias (`Result<typeof parse>` of `type Result<T extends Fn>`): no
    /// site of the strict check (D-918), as an alias holds no code that
    /// calls or reads through its type parameter's constraint, and no value
    /// is related there; a value of the alias's type is related where it is
    /// made or passed. (Any other reference's type arguments are sites: a
    /// class's, whose code calls through the constraint, a heritage
    /// clause's, a call's.)
    fn is_alias_type_argument_constraint(
        &mut self,
        error_node: Node,
        head_message: Option<&'static Message>,
    ) -> bool {
        if !head_message.is_some_and(|message| {
            std::ptr::eq(message, diag::Type_0_does_not_satisfy_the_constraint_1)
        }) {
            return false;
        }
        let reference = error_node.parent(self.ast);
        if reference.is_nil() || reference.kind(self.ast) != SyntaxKind::TypeReference {
            return false;
        }
        let symbol = self.get_resolved_symbol_or_nil(reference);
        symbol.is_some() && self.sym(symbol).flags.intersects(SymbolFlags::TYPE_ALIAS)
    }

    /// Site (1) of the strict check (D-906): `source`, of the value `expr`
    /// (none where the error node is the value), is related to
    /// `target` by the pin's `relation`, reported at `error_node`. In
    /// `submilli` mode, an assignability or a comparability is checked
    /// again by the strict check, and its error, where a hook turned it
    /// false, is reported as the pin reports (into `output`, else the
    /// checker's diagnostics), naming the hook's row. The pin's answer
    /// stands: the caller goes on as the pin does. Where a hook is
    /// undecided, the check is deferred to the source file's end.
    pub(crate) fn strict_check_related(
        &mut self,
        (source, target): (TypeId, TypeId),
        relation: &Rc<RefCell<Relation>>,
        error_node: Node,
        expr: Node,
        head_message: Option<&'static Message>,
        output: Option<&mut Vec<Diagnostic>>,
    ) {
        if self.compiler_options.submilli_scope().is_none()
            || error_node.is_nil()
            || self.skips_elaborated_site(error_node)
            || Some(error_node) == self.strict_check.applicability_node
            || self.strictness_of(relation) == Strictness::Strict
            || self.is_alias_type_argument_constraint(error_node, head_message)
            // (An import's attributes are syntax whose object no place of
            // the program holds or writes, D-933.)
            || error_node.kind(self.ast) == SyntaxKind::ImportAttributes
        {
            return;
        }
        let kind = self.relation_kind(relation);
        if kind != RelationKind::Assignable && kind != RelationKind::Comparable {
            return;
        }
        // The pin's second try of a cast compares its value (`source`) to its
        // type.
        let cast = (kind == RelationKind::Comparable
            && Some(error_node) == self.strict_check.cast_node)
            .then_some(CastValue::Source);
        if kind == RelationKind::Assignable {
            self.note_assignment_target(error_node, target);
            if expr == error_node {
                self.note_pattern_target(error_node, target);
            }
            self.note_empty_given(error_node, source);
        }
        let values = [if expr.is_some() { expr } else { error_node }];
        let outcome = self.strict_check_site(
            (source, target),
            kind,
            cast,
            (error_node, expr, head_message),
            output,
            &values,
        );
        if outcome == Outcome::Undecided {
            self.strict_check.deferred.push(DeferredSite::Related {
                source,
                target,
                kind,
                cast,
                error_node,
                expr,
                head_message,
                values: values.to_vec(),
                elaborated: self.strict_check.elaborating,
            });
        }
    }

    /// The strict assignability of a value of `source` held at `target`
    /// with no relation of the pin's reported there (an operand a union
    /// absorbed, D-924), where the pin's relates them: an error at
    /// `error_node` (TS2322), into `output`, where a hook turns it false. Its caller runs
    /// it under `deciding` (D-931), so a hook decides; the undecided arm
    /// (the site checked again as the file's check ends) stays as a
    /// defence. What it did (whether it held is so at any site:
    /// `error_node` only places a report).
    pub(super) fn strict_check_value(
        &mut self,
        source: TypeId,
        target: TypeId,
        error_node: Node,
        output: &mut Vec<Diagnostic>,
    ) -> Outcome {
        let kind = RelationKind::Assignable;
        let values = [error_node];
        let outcome = self.strict_check_held_at(
            (source, target),
            kind,
            None,
            (error_node, Node::NIL, None),
            Some(output),
            &values,
        );
        if outcome == Outcome::Undecided {
            self.strict_check.deferred.push(DeferredSite::Related {
                source,
                target,
                kind,
                cast: None,
                error_node,
                expr: Node::NIL,
                head_message: None,
                values: values.to_vec(),
                elaborated: self.strict_check.elaborating,
            });
        }
        outcome
    }

    /// Whether [`Checker::strict_check_value`] holds of any value of `source`
    /// at `target`, by the two types alone: of one that other places hold too,
    /// of which nothing more is known.
    pub(super) fn holds_of_any_value(&mut self, source: TypeId, target: TypeId) -> bool {
        let site = HeldPair::new(true, source, target).site(Vec::new());
        let outcome = self.at_held_site(site, |c| {
            let run = c.run_strict(
                source,
                target,
                RelationKind::Assignable,
                RunOf::Plain,
                None,
                None,
                None,
            );
            if run.related || (run.fired.is_none() && !run.undecided) {
                Outcome::Held
            } else {
                Outcome::Undecided
            }
        });
        outcome == Outcome::Held
    }

    /// Reports `errors`, those [`Checker::strict_check_value`] gave of the
    /// operand `value`, as its site reports them: each naming its row, with
    /// `value` the site's (`note_shared_type_parameter_values`).
    pub(super) fn report_value_errors(&mut self, errors: Vec<Diagnostic>, value: Node) {
        let saved = std::mem::replace(&mut self.strict_check.site_values, vec![value]);
        for error in errors {
            match error.submilli_rule {
                Some(row) => self.report_strict(vec![error], row, None),
                None => self.report_diagnostic(error, None),
            }
        }
        self.strict_check.site_values = saved;
    }

    /// Whether `value` is what an arrow function gives as its body, or a branch of a
    /// conditional, within what the pin looks through: it is then a site's error node and its
    /// value both, as the target of a pattern is (I-3661, I-3662).
    fn is_a_body(&self, value: Node) -> bool {
        let ast = self.ast;
        let mut around = value.parent(ast);
        while around.is_some()
            && matches!(
                around.kind(ast),
                SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
            )
        {
            around = around.parent(ast);
        }
        around.is_some()
            && matches!(
                around.kind(ast),
                SyntaxKind::ArrowFunction | SyntaxKind::ConditionalExpression
            )
    }

    /// The strict check of a site of the program: [`Checker::strict_check_held_at`],
    /// then, where its error node is a target that takes a part of a value
    /// (`pattern_values`), of each part that another place holds.
    fn strict_check_site(
        &mut self,
        pair: (TypeId, TypeId),
        kind: RelationKind,
        cast: Option<CastValue>,
        place: (Node, Node, Option<&'static Message>),
        mut output: Option<&mut Vec<Diagnostic>>,
        values: &[Node],
    ) -> Outcome {
        if self.out_of_work() {
            return Outcome::Held;
        }
        let (error_node, expr, head_message) = place;
        // (The pin relates a pattern's target as its own value, and a loop's
        // variable by the value looped over. A target's default is an
        // assignment, whose site's value is no part of the pattern's.)
        let parent = error_node.parent(self.ast);
        let takes_a_part = kind == RelationKind::Assignable
            && (expr == error_node && !self.is_a_body(error_node)
                || parent.is_some() && parent.kind(self.ast) == SyntaxKind::ForOfStatement);
        if !takes_a_part {
            let outcome =
                self.strict_check_held_at(pair, kind, cast, place, output.as_deref_mut(), values);
            if outcome != Outcome::Held || kind != RelationKind::Assignable {
                return outcome;
            }
            // (The value of an assignment within a pattern's goes on by that one's.)
            match self.serves_what_is_given_on(pair, error_node) {
                Err(Undecided) => return Outcome::Undecided,
                Ok(true) => {}
                Ok(false) => {
                    let (by, known) = ((kind, cast), Some(ValueHold::Aliased));
                    let output = output.as_deref_mut();
                    let outcome = self.strict_check_held_by(pair, by, place, output, values, known);
                    if outcome != Outcome::Held {
                        return outcome;
                    }
                }
            }
            return match *values {
                [value] => {
                    let place = (error_node, head_message);
                    let target = (pair.1, RunOf::Plain);
                    let value = self.made_by_the_assignment(error_node).unwrap_or(value);
                    self.strict_check_empties(target, (value, &[]), place, output)
                }
                _ => Outcome::Held,
            };
        }
        // (The rest of an object pattern is a copy, `mapped_views`.)
        let pair = if parent.is_some() && parent.kind(self.ast) == SyntaxKind::SpreadAssignment {
            (self.copy_of_mapped(pair.0).unwrap_or(pair.0), pair.1)
        } else {
            pair
        };
        // (A part that another place holds is related by its own type first, then
        // by the type at which all that hold it do.)
        let known = match self.sharing_of(error_node) {
            Sharing::Alone => None,
            Sharing::Used | Sharing::Contested if !self.strict_check.deciding => {
                return Outcome::Undecided;
            }
            Sharing::Used | Sharing::Contested => Some(ValueHold::Aliased),
        };
        let mut errors = Vec::new();
        let by = (kind, cast);
        let mut outcome =
            self.strict_check_held_by(pair, by, place, Some(&mut errors), values, known);
        // (The pin's type of the part may be that of one of the values alone.)
        if outcome == Outcome::Held {
            let Ok(parts) = self.parts_apart_taken(error_node) else {
                return Outcome::Undecided;
            };
            // (Each by itself: an error is then of the one that fails.)
            let mut asked: FxHashSet<TypeId> = FxHashSet::default();
            for (value, part) in parts {
                // (A literal is told by the value it is written in, whoever else takes it at
                // the pin's type, which is related above.)
                let known = match self.value_hold(&[value]) {
                    ValueHold::Assigned(_) => ValueHold::Aliased,
                    hold => hold,
                };
                for part in self.union_members(part) {
                    // (An empty array is asked for where it is read.)
                    let Ok(filled) = self.with_empties_as(part, pair.1) else {
                        continue;
                    };
                    let part = filled.unwrap_or(part);
                    if outcome == Outcome::Held
                        && asked.insert(part)
                        && self.is_type_assignable_to(part, pair.1)
                    {
                        let (pair, values) = ((part, pair.1), [value]);
                        let (errors, known) = (Some(&mut errors), Some(known));
                        outcome =
                            self.strict_check_held_by(pair, by, place, errors, &values, known);
                    }
                }
            }
        }
        match outcome {
            Outcome::Held => {}
            Outcome::Undecided => return Outcome::Undecided,
            Outcome::Reported => match self.takes_each_value(pair.1, error_node) {
                Err(Undecided) => return Outcome::Undecided,
                Ok(true) => {}
                Ok(false) => {
                    match output {
                        Some(output) => output.append(&mut errors),
                        None => self.report_value_errors(errors, error_node),
                    }
                    return Outcome::Reported;
                }
            },
        }
        let place = (error_node, head_message);
        let outcome = self.strict_check_parts_taken(pair.1, place, output.as_deref_mut());
        if outcome != Outcome::Held {
            return outcome;
        }
        self.strict_check_empties_taken(pair.1, place, output)
    }

    /// The strict check of an assignability from `source` to `target`, those of
    /// `value` or a part of it, which a pattern's target or a loop's variable
    /// takes, held besides at the site as `hold` says.
    pub(super) fn strict_check_part_taken(
        &mut self,
        pair: (TypeId, TypeId),
        (error_node, head_message): (Node, Option<&'static Message>),
        output: Option<&mut Vec<Diagnostic>>,
        (value, hold): (Node, ValueHold),
    ) -> Outcome {
        self.strict_check_held_by(
            pair,
            (RelationKind::Assignable, None),
            (error_node, Node::NIL, head_message),
            output,
            &[value],
            Some(hold),
        )
    }

    /// Whether the second type of `pair` takes `value`, of the first, by TypeScript and by the
    /// hooks: nothing is reported.
    pub(super) fn is_taken_by(&mut self, pair: (TypeId, TypeId), value: Node) -> bool {
        self.is_type_assignable_to(pair.0, pair.1) && {
            let place = (value, Node::NIL, None);
            let kind = RelationKind::Assignable;
            let output = Some(&mut Vec::new());
            self.strict_check_held_at(pair, kind, None, place, output, &[value]) == Outcome::Held
        }
    }

    /// [`Checker::strict_check_at`] of a relation whose source is the
    /// type of the expressions `values`: an assignability relates by how
    /// they are held besides at the site (D-933, I-766,
    /// [`Checker::value_hold`]); a comparability (a cast's) relates the
    /// value's own type.
    fn strict_check_held_at(
        &mut self,
        pair: (TypeId, TypeId),
        kind: RelationKind,
        cast: Option<CastValue>,
        place: (Node, Node, Option<&'static Message>),
        output: Option<&mut Vec<Diagnostic>>,
        values: &[Node],
    ) -> Outcome {
        self.strict_check_held_by(pair, (kind, cast), place, output, values, None)
    }

    /// [`Checker::strict_check_held_at`], of a value held as `known` says (none:
    /// as its expressions do).
    fn strict_check_held_by(
        &mut self,
        (source, target): (TypeId, TypeId),
        (kind, cast): (RelationKind, Option<CastValue>),
        (error_node, expr, head_message): (Node, Node, Option<&'static Message>),
        output: Option<&mut Vec<Diagnostic>>,
        values: &[Node],
        known: Option<ValueHold>,
    ) -> Outcome {
        // (A site met inside another's run is checked after it, before the
        // hold's own relation runs, I-786: `strict_check_at` asks again,
        // with the same answer.)
        if self.defers_nested(error_node) {
            return Outcome::Undecided;
        }
        // (An assignment's value whose own value flows on into a larger
        // value, as an element, is held at both, I-766: its run is an
        // aliased one, but for the empty array literal's shortcut.)
        let mut flowing = false;
        let pair = if kind == RelationKind::Assignable {
            let mut hold = known.unwrap_or_else(|| self.value_hold(values));
            if known.is_none()
                && matches!(hold, ValueHold::Here)
                && self.is_flowing_assignment_value(values)
            {
                hold = ValueHold::Aliased;
                flowing = true;
            }
            match self.decided_hold(source, target, hold, values) {
                Ok(decided) => decided,
                Err(Undecided) => return Outcome::Undecided,
            }
        } else {
            HeldPair::new(false, source, target)
        };
        let site = pair.site(values.to_vec());
        let site = HeldSite {
            flowing: site.aliased && flowing,
            exempt: site.exempt && kind == RelationKind::Assignable,
            ..site
        };
        let HeldPair { source, target, .. } = pair;
        // (A declaration of no written type is the pin's widening of its
        // value; a `satisfies` holds its value at no place, O-67, but where a
        // pattern's target is written with one.)
        let unheld = kind == RelationKind::Assignable
            && (self.is_widening_site(error_node)
                || self.is_satisfies_site(error_node) && !is_in_a_pattern(self.ast, error_node));
        self.at_held_site(site, |c| {
            let saved_unhooked = c.strict_check.unhooked;
            c.strict_check.unhooked |= unheld;
            let place = (error_node, expr, head_message);
            let outcome = c.strict_check_at(source, target, kind, cast.into(), place, output);
            c.strict_check.unhooked = saved_unhooked;
            outcome
        })
    }

    /// Runs `check`, the strict check of a value held as `site` says, with
    /// that hold, the literal it is, its spine and its expressions the strict
    /// check's; undecided where the spine is ([`Checker::enter_written`]).
    fn at_held_site(
        &mut self,
        site: HeldSite,
        check: impl FnOnce(&mut Self) -> Outcome,
    ) -> Outcome {
        let HeldSite {
            source,
            values,
            aliased,
            flowing,
            below,
            exempt,
        } = site;
        let saved = self.enter_value_hold(aliased, flowing, below);
        // (A value written as an object literal or a function expression is
        // held there alone, as is an array literal beside an assignment.)
        let held = if exempt {
            self.held_literal_source(&values, source).or_else(|| {
                below
                    .then(|| self.held_array_literal_source(&values, source))
                    .flatten()
            })
        } else {
            None
        };
        let saved_held = std::mem::replace(&mut self.strict_check.held_source, held);
        let (saved_written, decided) = self.enter_written(&values);
        let saved_values = std::mem::replace(&mut self.strict_check.site_values, values);
        let outcome = match decided {
            Ok(()) => check(self),
            Err(Undecided) => Outcome::Undecided,
        };
        self.strict_check.site_values = saved_values;
        self.leave_written(saved_written);
        self.strict_check.held_source = saved_held;
        self.leave_value_hold(saved);
        outcome
    }

    /// The strict check of `kind`, for `of`, of a
    /// relation from `source` to `target` that the pin's holds, reported
    /// at `place`'s error node by its head message, elaborated in its value
    /// where it has one (as `checkTypeRelatedToAndOptionallyElaborate`
    /// elaborates, I-783), into `output` (else the checker's diagnostics),
    /// where a hook turned it false.
    fn strict_check_at(
        &mut self,
        source: TypeId,
        target: TypeId,
        kind: RelationKind,
        of: RunOf,
        place: (Node, Node, Option<&'static Message>),
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        let (error_node, _, head_message) = place;
        if self.defers_nested(error_node) {
            return Outcome::Undecided;
        }
        // (An interface's relation to a type it extends is a declaration's:
        // O-30 leaves its pair alone, D-924.)
        let heritage = head_message
            .is_some_and(|head| {
                std::ptr::eq(head, diag::Interface_0_incorrectly_extends_interface_1)
            })
            .then_some((source, target));
        let Some(heritage) = heritage else {
            return self.strict_check_runs(source, target, kind, of, place, output);
        };
        // (A class with no `this` in its members, as the global scope renders
        // `Error` beside its value, is the same type in its heritage pair as
        // anywhere else. What the pair left alone relates is no answer for
        // the values, and what they failed at is none for it: a cache of its
        // own. The other classes beside a value share one: I-4445.)
        let apart = self.is_global_error(target).then(|| {
            (
                std::mem::take(&mut self.strict_check.assignable),
                std::mem::take(&mut self.strict_check.failed_rows),
            )
        });
        let saved = self.strict_check.interface_heritage.replace(heritage);
        let outcome = self.strict_check_runs(source, target, kind, of, place, output);
        self.strict_check.interface_heritage = saved;
        if let Some((assignable, failed_rows)) = apart {
            self.strict_check.assignable = assignable;
            self.strict_check.failed_rows = failed_rows;
        }
        outcome
    }

    /// [`Checker::strict_check_at`]'s runs: unreported, then, where a hook
    /// turned the relation false, the pin's elaboration of its value, else
    /// a reported run.
    fn strict_check_runs(
        &mut self,
        source: TypeId,
        target: TypeId,
        kind: RelationKind,
        of: RunOf,
        (error_node, expr, head_message): (Node, Node, Option<&'static Message>),
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        // Unreported first, as most hold: a reported run writes out the
        // types of each level it fails at.
        let is_cast = matches!(of, RunOf::Cast(_));
        let stated = source;
        let mut source = source;
        let mut run = self.run_strict(source, target, kind, of, None, None, None);
        // (The pin's type may leave out a value of the site's for another's
        // of the same shape, `values_apart`.)
        let mut apart = None;
        if kind == RelationKind::Assignable && !is_cast && !run.undecided {
            apart = match self.site_type_apart(stated) {
                Err(Undecided) => return Outcome::Undecided,
                Ok(apart) => apart,
            };
        }
        if run.related
            && let Some(apart) = apart
        {
            if self.strict_check.held_source == Some(stated) {
                self.strict_check.held_source = Some(apart);
            }
            source = apart;
            run = self.run_strict(source, target, kind, of, None, None, None);
        }
        let place = (error_node, expr, head_message);
        if run.related {
            if kind == RelationKind::Assignable && !is_cast {
                return self.check_objects(stated, target, place, output);
            }
            return Outcome::Held;
        }
        if run.undecided {
            return Outcome::Undecided;
        }
        // (A failure the strict caches held names the hook that caused it,
        // `note_cached_failure`.)
        let Some(mut fired) = run.fired else {
            return if apart.is_some() {
                self.check_objects(stated, target, place, output)
            } else {
                Outcome::Held
            };
        };
        // D-1006: what the type of the value does not tell, where a hook made
        // the failure: the functions the value surely is or holds, and the
        // parts of it that a call makes (`fresh_values`). The pair is asked
        // again with them, and its own failure by a hook is then the site's.
        let mut sure = None;
        if kind == RelationKind::Assignable && !is_cast && fired.row != RELATION_DEPTH {
            let mut again = match self.fresh_site_sources(stated) {
                Err(Undecided) => return Outcome::Undecided,
                Ok(fresh) => fresh,
            };
            if self.strict_check.deciding {
                sure = self.sure_functions(target);
            }
            if again.is_empty() && sure.is_some() {
                let kept = apart.unwrap_or(stated);
                if self.strict_check.held_source == Some(stated) {
                    self.strict_check.held_source = Some(kept);
                }
                again.push(kept);
            }
            // (The error is of the first type whose failure a hook made.)
            let mut failed = None;
            let is_asked = !again.is_empty();
            for again in again {
                let around = std::mem::replace(&mut self.strict_check.sure, sure.clone());
                let run = self.run_strict(again, target, kind, of, None, None, None);
                self.strict_check.sure = around;
                if run.related {
                    return self.check_objects(stated, target, place, output);
                }
                if run.undecided {
                    return Outcome::Undecided;
                }
                let fired = run.fired.filter(|fired| fired.row != RELATION_DEPTH);
                failed = failed.or(fired.map(|fired| (again, fired)));
            }
            match failed {
                Some(failed) => (source, fired) = failed,
                None if is_asked => sure = None,
                None => {}
            }
        }
        // (The type built of the value may name twice what the pin's names
        // once, a part made there beside one held elsewhere: the error then
        // names the pin's.)
        if source != stated
            && self.type_to_string_exported(source) != self.type_to_string_exported(stated)
        {
            let around = std::mem::replace(&mut self.strict_check.sure, sure.clone());
            let run = self.run_strict(stated, target, kind, of, None, None, None);
            self.strict_check.sure = around;
            if let Some(again) = run.fired.filter(|again| again.row != RELATION_DEPTH) {
                source = stated;
                fired = again;
            }
        }
        let around = std::mem::replace(&mut self.strict_check.sure, sure);
        let outcome =
            self.report_strict_failure((source, target), (kind, of), place, &fired, output);
        self.strict_check.sure = around;
        outcome
    }

    /// Reports the relation from `source` to `target` that the hook `fired`
    /// made fail ([`Checker::strict_check_runs`]).
    pub(super) fn report_strict_failure(
        &mut self,
        (source, target): (TypeId, TypeId),
        (kind, of): (RelationKind, RunOf),
        (error_node, expr, head_message): (Node, Node, Option<&'static Message>),
        fired: &Fired,
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        if fired.row == RELATION_DEPTH {
            // A reported run would elaborate a link per level of the
            // relation, each with the types of its level: the error is its
            // head and the depth's reason.
            self.report_fired_reason(
                (source, target),
                kind,
                (error_node, head_message),
                &fired,
                output,
            );
            return Outcome::Reported;
        }
        // I-783: the pin's elaboration of the value (an object literal's
        // member, an array literal's element, an arrow's result) by the
        // strict relation, where it reports an error on a path a hook
        // fired on; else the relation's own error. Not of row
        // `shared-type-parameter-assignment` (O-185), first or at a part:
        // its error is of the value the target's own type parameters
        // typed, which its site reports, and the lowering covers whole.
        if expr.is_some() && fired.row != SHARED_TYPE_PARAMETER_ASSIGNMENT {
            let mut elaborated = Vec::new();
            let relation = self.relater_relation(kind, Strictness::Strict).clone();
            let saved = std::mem::replace(&mut self.strict_check.elaborating, true);
            let run_elaborated = self.run_strict_by(of, |c| {
                c.elaborating_quietly(|c| {
                    c.elaborate_error(
                        expr,
                        source,
                        target,
                        &relation,
                        head_message,
                        Some(&mut elaborated),
                    )
                })
            });
            self.strict_check.elaborating = saved;
            // (Only the parts a hook fired on: a part whose path met none
            // fails by another's failure, the strict inference's fallback
            // to a constraint, which is no error of its own.)
            elaborated.retain(|diagnostic| diagnostic.submilli_rule.is_some());
            if run_elaborated.related
                && !elaborated.is_empty()
                && elaborated.iter().all(|diagnostic| {
                    diagnostic.submilli_rule != Some(SHARED_TYPE_PARAMETER_ASSIGNMENT)
                })
            {
                self.report_strict_parts(elaborated, output);
                return Outcome::Reported;
            }
        }
        // (A reported run relates again each pair whose failure the caches
        // hold, so its hooks fire again; the row is of the first that fired
        // on the path its error elaborates.)
        let mut reported = Vec::new();
        let run_reported = self.run_strict(
            source,
            target,
            kind,
            of,
            Some(error_node),
            head_message,
            Some(&mut reported),
        );
        if run_reported.related {
            return Outcome::Held;
        }
        if run_reported.undecided {
            return Outcome::Undecided;
        }
        match run_reported.reported_row {
            Some(row) => self.report_strict(reported, row, output),
            // I-783: no hook fired on the path the reported error
            // elaborates (a union's last member, a source's first
            // signature, where the pin's elaboration goes and the hook's
            // pair is not): the error is its head and the hook's reason.
            None => self.report_fired_reason(
                (source, target),
                kind,
                (error_node, head_message),
                &fired,
                output,
            ),
        }
        Outcome::Reported
    }

    /// Reports the strict check's error of the relation from `source` to
    /// `target` of `kind` at `error_node`: `head_message` (else the
    /// relation's own head) over the reason `fired`'s hook gave, naming its
    /// row. A literal source at a target of no literal is named by its
    /// base type, as the pin's `reportRelationError` names it.
    fn report_fired_reason(
        &mut self,
        (source, target): (TypeId, TypeId),
        kind: RelationKind,
        (error_node, head_message): (Node, Option<&'static Message>),
        fired: &Fired,
        output: Option<&mut Vec<Diagnostic>>,
    ) {
        let head = head_message.unwrap_or(if kind == RelationKind::Comparable {
            diag::Type_0_is_not_comparable_to_type_1
        } else {
            diag::Type_0_is_not_assignable_to_type_1
        });
        // (Not `getTypeNamesForErrorDisplay`'s second, fully qualified
        // rendering of types that read alike: the depth's types are
        // hundreds of levels deep, and that rendering is not truncated.)
        let shown = if !self.ty(target).flags.intersects(TypeFlags::NEVER)
            && self.is_literal_type(source)
            && !self.type_could_have_top_level_singleton_types(target)
        {
            self.get_base_type_of_literal_type(source)
        } else {
            source
        };
        let source_text = self.type_to_string_exported(shown);
        let target_text = self.type_to_string_exported(target);
        let chain = ErrorChain {
            next: Some(Rc::new(self.fired_reason(fired))),
            message: head,
            args: args![source_text, target_text],
        };
        let reported =
            create_diagnostic_chain_from_error_chain(self.ast, Some(&chain), error_node, &[]);
        self.report_strict(reported.into_iter().collect(), fired.row, output);
    }

    /// The heritage clause of the class `node` (D-907): its instance type
    /// `type_with_this` extends or implements `base_with_this`, which the
    /// pin relates unreported and, where it holds, reports nothing of
    /// (`checkClassLikeDeclaration`), and then relates its static side,
    /// `static_side`, reporting its error. In `submilli` mode, where the
    /// strict check does not relate the instance side, its error is
    /// reported as the pin's `issueMemberSpecificError` reports one: at
    /// each member whose type the strict check rejects at its base's
    /// (TS2416 over the relation's error), else at the class with
    /// `broad_diag`; and as the pin reports one side's error, site 1 does
    /// not check the static side there. Where a hook is undecided, both
    /// are checked when the source file's check ends.
    pub(crate) fn check_heritage_sides(
        &mut self,
        node: Node,
        type_with_this: TypeId,
        base_with_this: TypeId,
        broad_diag: &'static Message,
        static_side: StaticSide,
    ) {
        let outcome = if self.compiler_options.submilli_scope().is_none() {
            Outcome::Held
        } else {
            self.strict_check_heritage_at(node, type_with_this, base_with_this, broad_diag)
        };
        let relate = |c: &mut Self| {
            c.check_type_assignable_to(
                static_side.source,
                static_side.target,
                static_side.error_node,
                Some(static_side.head_message),
            )
        };
        match outcome {
            Outcome::Held => {
                relate(self);
            }
            Outcome::Reported => {
                self.in_applicability(static_side.error_node, relate);
            }
            Outcome::Undecided => {
                let related = self.in_applicability(static_side.error_node, relate);
                self.strict_check.deferred.push(DeferredSite::Heritage {
                    node,
                    type_with_this,
                    base_with_this,
                    broad_diag,
                    static_side: related.then_some(static_side),
                });
            }
        }
    }

    /// The heritage clause of the class `node` that implements
    /// `base_with_this`, as [`Checker::check_heritage_sides`] checks one it
    /// extends, of no static side.
    pub(crate) fn strict_check_heritage(
        &mut self,
        node: Node,
        type_with_this: TypeId,
        base_with_this: TypeId,
        broad_diag: &'static Message,
    ) {
        if self.compiler_options.submilli_scope().is_none() {
            return;
        }
        let outcome =
            self.strict_check_heritage_at(node, type_with_this, base_with_this, broad_diag);
        if outcome == Outcome::Undecided {
            self.strict_check.deferred.push(DeferredSite::Heritage {
                node,
                type_with_this,
                base_with_this,
                broad_diag,
                static_side: None,
            });
        }
    }

    /// The strict check of the heritage clause [`Checker::check_heritage_sides`]
    /// checks: nothing is reported where a hook is undecided.
    fn strict_check_heritage_at(
        &mut self,
        node: Node,
        type_with_this: TypeId,
        base_with_this: TypeId,
        broad_diag: &'static Message,
    ) -> Outcome {
        if self.defers_nested(node) {
            return Outcome::Undecided;
        }
        let run = self.run_strict(
            type_with_this,
            base_with_this,
            RelationKind::Assignable,
            RunOf::Plain,
            None,
            None,
            None,
        );
        if run.related {
            return Outcome::Held;
        }
        if run.undecided {
            return Outcome::Undecided;
        }
        // The pin's `issueMemberSpecificError` loop
        // (`classes/heritage.rs`), copied over the strict check so that
        // the pin's function stays the pin's.
        let mut member_errors = Vec::new();
        for member in node.members(self.ast) {
            if is_static(self.ast, member) {
                continue;
            }
            let declared_prop = self.get_symbol_of_declaration(member);
            if declared_prop.is_nil() || self.sym(declared_prop).name == Name::INTERNAL_COMPUTED {
                continue;
            }
            let declared_name = self.sym(declared_prop).name.clone();
            let prop = self.get_property_of_type(type_with_this, &declared_name);
            let base_prop = self.get_property_of_type(base_with_this, &declared_name);
            if prop.is_nil() || base_prop.is_nil() {
                continue;
            }
            let prop_type = self.get_type_of_symbol(prop);
            let base_prop_type = self.get_type_of_symbol(base_prop);
            let mut diags = Vec::new();
            match self.strict_check_at(
                prop_type,
                base_prop_type,
                RelationKind::Assignable,
                RunOf::Plain,
                (or_else_node(member.name(self.ast), member), Node::NIL, None),
                Some(&mut diags),
            ) {
                Outcome::Held => continue,
                // (Nothing is reported yet: the clause is checked again.)
                Outcome::Undecided => return Outcome::Undecided,
                Outcome::Reported => {}
            }
            let Some(first) = diags.into_iter().next() else {
                continue;
            };
            let row = first.submilli_rule;
            let prop_name = self.symbol_to_string(declared_prop);
            let type_name = self.type_to_string_exported(type_with_this);
            let base_name = self.type_to_string_exported(base_with_this);
            let mut diagnostic = new_diagnostic_chain(
                Some(first),
                diag::Property_0_in_type_1_is_not_assignable_to_the_same_property_in_base_type_2,
                args![prop_name, type_name, base_name],
            );
            diagnostic.submilli_rule = row;
            member_errors.push(diagnostic);
        }
        if member_errors.is_empty() {
            return self.strict_check_at(
                type_with_this,
                base_with_this,
                RelationKind::Assignable,
                RunOf::Plain,
                (
                    or_else_node(node.name(self.ast), node),
                    Node::NIL,
                    Some(broad_diag),
                ),
                None,
            );
        }
        for diagnostic in member_errors {
            self.add_diagnostic(diagnostic);
        }
        Outcome::Reported
    }

    /// I-787: in `submilli` mode, the strict check of a property's relation
    /// to an index signature's type that the pin's holds
    /// (`checkIndexConstraintForProperty`); where a hook is undecided,
    /// checked again when the file's check ends.
    pub(crate) fn strict_check_index_constraint(&mut self, site: IndexConstraintSite) {
        if self.compiler_options.submilli_scope().is_none() {
            return;
        }
        if self.strict_check_index_constraint_at(site) == Outcome::Undecided {
            self.strict_check
                .deferred
                .push(DeferredSite::IndexConstraint(site));
        }
    }

    /// The strict check of `site`: where it fails, the pin's TS2411 or
    /// TS2413 (its diagnostic of `checkIndexConstraintForProperty` or
    /// `checkIndexConstraintForIndexSignature`, copied over the strict
    /// check so that the pin's functions stay the pin's) naming the row of
    /// the hook that failed it; nothing is reported where a hook is
    /// undecided.
    fn strict_check_index_constraint_at(&mut self, site: IndexConstraintSite) -> Outcome {
        let mut reported = Vec::new();
        let outcome = self.strict_check_at(
            site.source_type,
            site.value_type,
            RelationKind::Assignable,
            RunOf::Plain,
            (site.error_node, Node::NIL, None),
            Some(&mut reported),
        );
        if outcome != Outcome::Reported {
            return outcome;
        }
        let row = reported
            .into_iter()
            .next()
            .and_then(|first| first.submilli_rule);
        let mut diagnostic = match site.of {
            IndexConstrained::Property { prop, declaration } => {
                let mut diagnostic = new_diagnostic_for_node(
                    self.ast,
                    site.error_node,
                    diag::Property_0_of_type_1_is_not_assignable_to_2_index_type_3,
                    args![
                        self.symbol_to_string(prop),
                        self.type_to_string(site.source_type),
                        self.type_to_string(site.key_type),
                        self.type_to_string(site.value_type)
                    ],
                );
                if declaration.is_some() && site.error_node != declaration {
                    diagnostic.add_related_info(Some(new_diagnostic_for_node(
                        self.ast,
                        declaration,
                        diag::X_0_is_declared_here,
                        args![self.symbol_to_string(prop)],
                    )));
                }
                diagnostic
            }
            IndexConstrained::IndexSignature { key_type } => new_diagnostic_for_node(
                self.ast,
                site.error_node,
                diag::X_0_index_type_1_is_not_assignable_to_2_index_type_3,
                args![
                    self.type_to_string(key_type),
                    self.type_to_string(site.source_type),
                    self.type_to_string(site.key_type),
                    self.type_to_string(site.value_type)
                ],
            ),
        };
        diagnostic.submilli_rule = row;
        self.add_diagnostic(diagnostic);
        outcome
    }

    /// Reports the strict check's elaborated errors `reported` (I-783),
    /// each naming the row of the hook that fired on its own path
    /// ([`Checker::leave_elaborated_part`]). (None is O-185's, whose
    /// errors are not elaborated, so no site value is noted.)
    fn report_strict_parts(
        &mut self,
        reported: Vec<Diagnostic>,
        mut output: Option<&mut Vec<Diagnostic>>,
    ) {
        if output.is_none()
            && let Some(asked) = &mut self.strict_check.asked
        {
            asked.extend(reported.iter().filter_map(|part| part.submilli_rule));
            return;
        }
        for diagnostic in reported {
            self.report_diagnostic(diagnostic, output.as_deref_mut());
        }
    }

    /// I-783: a part's relation of the strict check's elaboration starts
    /// (`checkTypeRelatedToEx` of the strict relation while
    /// [`StrictCheck::elaborating`], its errors into `output`): its path's
    /// row starts unset, and the count of `output`'s errors before it is
    /// kept.
    pub(crate) fn enter_elaborated_part(
        &mut self,
        relation: &Rc<RefCell<Relation>>,
        output: Option<&Vec<Diagnostic>>,
    ) -> Option<usize> {
        if !self.strict_check.elaborating || self.strictness_of(relation) != Strictness::Strict {
            return None;
        }
        let start = output?.len();
        self.strict_check.run.reported_row = None;
        Some(start)
    }

    /// I-783: the part's relation of [`Checker::enter_elaborated_part`]
    /// ends: the errors it added to `output` name the row of the first
    /// hook that fired on its reported path, where one did.
    pub(crate) fn leave_elaborated_part(
        &mut self,
        part: Option<usize>,
        output: Option<&mut Vec<Diagnostic>>,
    ) {
        let (Some(start), Some(output)) = (part, output) else {
            return;
        };
        let Some(row) = self.strict_check.run.reported_row.take() else {
            return;
        };
        for diagnostic in output.iter_mut().skip(start) {
            diagnostic.submilli_rule.get_or_insert(row);
        }
    }

    /// Reports each of `reported`, the strict check's errors, naming `row`,
    /// into `output`, else the checker's diagnostics.
    pub(super) fn report_strict(
        &mut self,
        reported: Vec<Diagnostic>,
        row: &'static str,
        mut output: Option<&mut Vec<Diagnostic>>,
    ) {
        if output.is_none() && !reported.is_empty() {
            if let Some(asked) = &mut self.strict_check.asked {
                asked.push(row);
                return;
            }
            self.note_shared_type_parameter_values(row);
        }
        for mut diagnostic in reported {
            diagnostic.submilli_rule = Some(row);
            // (The pin's advice to bound the type parameter repairs nothing
            // of a function that has none of its own, I-812.)
            if row == SHARED_TYPE_PARAMETER_ASSIGNMENT {
                let advice = diag::This_type_parameter_might_need_an_extends_0_constraint.code();
                diagnostic
                    .related_information
                    .retain(|related| i64::from(related.code) != i64::from(advice));
            }
            self.report_diagnostic(diagnostic, output.as_deref_mut());
        }
    }

    /// The relations of an applicability check against `relation` start:
    /// in `submilli` mode, a check of the pin's keeps those that hold, for
    /// the strict check of the call ([`Checker::note_applicable`]).
    pub(crate) fn applicable_pairs(
        &self,
        relation: &Rc<RefCell<Relation>>,
    ) -> Option<Vec<ApplicablePair>> {
        (self.compiler_options.submilli_scope().is_some()
            && self.strictness_of(relation) == Strictness::Pin)
            .then(Vec::new)
    }

    /// Keeps, in `pairs`, the relation from `source` to `target` at
    /// `place`, of the head `head`, which held.
    pub(crate) fn keep_pair(
        pairs: &mut Option<Vec<ApplicablePair>>,
        source: TypeId,
        target: TypeId,
        place: PairPlace,
        head: &'static Message,
    ) {
        if let Some(pairs) = pairs.as_mut() {
            pairs.push(ApplicablePair {
                source,
                target,
                place,
                head,
            });
        }
    }

    /// Runs `relate`, a relation of an applicability check reported at
    /// `error_node` (none where the check reports nothing): site 1 does not
    /// check it (a call whose check holds is checked as a whole, site 2;
    /// one that fails is the pin's error).
    pub(crate) fn in_applicability<T>(
        &mut self,
        error_node: Node,
        relate: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let node = Some(error_node).filter(|node| node.is_some());
        let saved = std::mem::replace(&mut self.strict_check.applicability_node, node);
        let result = relate(self);
        self.strict_check.applicability_node = saved;
        result
    }

    /// The applicability check of `signature` at the call `node` held, by
    /// the relations `pairs` (none outside `submilli` mode): they are the
    /// last check's, which [`Checker::strict_check_call`] takes.
    pub(crate) fn note_applicable(
        &mut self,
        node: Node,
        signature: SignatureId,
        pairs: Option<Vec<ApplicablePair>>,
    ) {
        if let Some(pairs) = pairs {
            self.strict_check.applicable = Some(Applicable {
                node,
                signature,
                pairs,
            });
        }
    }

    /// The last applicability check that held, where it is of the call `node`
    /// at `signature`: taken, for the strict check not to relate it
    /// ([`Checker::keep_applicable`] gives one back).
    pub(super) fn take_applicable(
        &mut self,
        node: Node,
        signature: SignatureId,
    ) -> Option<Applicable> {
        let applicable = self.strict_check.applicable.take();
        applicable.filter(|kept| kept.node == node && kept.signature == signature)
    }

    /// Makes `applicable` the check that [`Checker::strict_check_call`] takes.
    pub(super) fn keep_applicable(&mut self, applicable: Applicable) {
        self.strict_check.applicable = Some(applicable);
    }

    /// Whether a run of the strict check is in progress, which no other is to
    /// nest in ([`Checker::defers_nested`]).
    pub(super) fn is_in_strict_run(&self) -> bool {
        self.strict_check.only_read.walking || self.strict_check.running > 0
    }

    /// What the strict check of the call `s` at the overload of `applicable`
    /// finds, with the row of its first error, of which nothing is reported.
    pub(super) fn ask_overload(
        &mut self,
        s: &CallState,
        applicable: &Applicable,
    ) -> (Outcome, Option<&'static str>) {
        let around = self.strict_check.asked.replace(Vec::new());
        let outcome = self.strict_check_applicable(
            s.node,
            &s.args,
            &s.type_arguments,
            applicable.signature,
            &applicable.pairs,
        );
        let rows = std::mem::replace(&mut self.strict_check.asked, around);
        (outcome, rows.and_then(|rows| rows.first().copied()))
    }

    /// Site (2) of the strict check (D-906, D-907): the call `node`, of the
    /// type arguments `type_arguments` as written, resolved to
    /// `signature`, which the pin found applicable. In `submilli` mode:
    /// a written type argument is related to its constraint (TS2344, as
    /// the pin's `checkTypeArguments`); an inferred one that the strict
    /// check does not relate to its constraint is its constraint, as the
    /// pin's inference takes a type argument that fails it
    /// (`getInferredType`); and each relation of the applicability check
    /// that chose `signature` (the types it checked, so no argument is
    /// checked again) is related again, at the signature so instantiated,
    /// up to the first that reports. The pin's choice of the signature,
    /// and its inference, stand.
    pub(crate) fn strict_check_call(
        &mut self,
        node: Node,
        args: &[Node],
        type_arguments: &[Node],
        signature: SignatureId,
    ) {
        let applicable = self.strict_check.applicable.take();
        if self.compiler_options.submilli_scope().is_none()
            || signature.is_nil()
            || self.skips_elaborated_site(node)
        {
            return;
        }
        let Some(applicable) =
            applicable.filter(|kept| kept.node == node && kept.signature == signature)
        else {
            return;
        };
        let outcome =
            self.strict_check_applicable(node, args, type_arguments, signature, &applicable.pairs);
        if outcome == Outcome::Undecided {
            self.strict_check.deferred.push(DeferredSite::Call {
                node,
                args: args.to_vec(),
                type_arguments: type_arguments.to_vec(),
                signature,
                pairs: applicable.pairs,
                elaborated: self.strict_check.elaborating,
            });
        }
    }

    /// The strict check of the call [`Checker::strict_check_call`]
    /// checks, of the relations `pairs` its applicability check kept:
    /// nothing is reported where a hook is undecided.
    fn strict_check_applicable(
        &mut self,
        node: Node,
        args: &[Node],
        type_arguments: &[Node],
        signature: SignatureId,
        pairs: &[ApplicablePair],
    ) -> Outcome {
        if self.defers_nested(node) {
            return Outcome::Undecided;
        }
        let generic = self.sig(signature).target;
        let mapper = self.sig(signature).mapper;
        let mut at = signature;
        if generic.is_some() && mapper.is_some() {
            if !type_arguments.is_empty() {
                let outcome =
                    self.strict_check_type_arguments((node, generic), mapper, type_arguments);
                if outcome != Outcome::Held {
                    return outcome;
                }
            } else {
                match self.strict_inferred_instance((node, generic), mapper) {
                    Err(Undecided) => return Outcome::Undecided,
                    Ok(Some(instance)) => at = instance,
                    Ok(None) => {}
                }
            }
        }
        let mut targets = Vec::with_capacity(pairs.len());
        for &pair in pairs {
            let target = if at == signature {
                pair.target
            } else {
                match pair.place {
                    PairPlace::This => self.get_this_type_of_signature(at),
                    PairPlace::Argument(position) => self.get_type_at_position(at, position),
                    // (At the instance, an array's rest as well as a
                    // tuple's: the pin relates each argument from the
                    // position to the rest's element.)
                    PairPlace::Rest(position) => {
                        self.get_rest_type_at_position(at, position, false)
                    }
                }
            };
            targets.push((pair, target));
        }
        // (Where an inferred type argument fails its constraint, an
        // argument of a parameter of its type is held at the constraint,
        // as the body sees it, and at the pin's inferred type where the
        // call's result keeps that type, or where a parameter the pin's
        // relation does not relate to the instance (a callback's, which
        // the body calls with values of the type) gives it back: aliased,
        // as at an assignment's two places, D-933 (9). Where neither, the
        // body's view is the only one: another parameter's value that the
        // pin relates to the instance is held there by its own pair, its
        // own strict check (I-808). A rest's arguments are one
        // parameter's.)
        let receives = targets.iter().any(|&(pair, target)| {
            target.is_some()
                && target != pair.target
                && !self.is_type_assignable_to(pair.source, target)
        });
        let escapes = at != signature
            && (receives
                || self.get_return_type_of_signature(at)
                    != self.get_return_type_of_signature(signature));
        // (A rest parameter of a type parameter's type, which the pin
        // instantiated to a tuple of fixed length or to an array, is
        // related argument by argument, `isSignatureApplicable`: the array
        // the call packs them into, held at the instance by the body and at
        // the pin's type by the result or another parameter, is related as
        // a rest's.)
        if escapes
            && !pairs
                .iter()
                .any(|pair| matches!(pair.place, PairPlace::Rest(_)))
            && let Some((packed, target)) = self.packed_rest_pair(signature, at, pairs)
        {
            targets.push((packed, target));
        }
        for (pair, target) in targets {
            if target.is_nil() {
                continue;
            }
            // (A rest's arguments are packed into an array of the call's
            // own, held there alone, as an array literal's, D-933; their
            // elements are the arguments' values.)
            let values = self.pair_values(node, args, pair);
            let mut hold = self.value_hold(&values);
            // (An argument the pin's relation does not relate to the
            // instance is held by the parameter at the pin's inferred type
            // too, as a callback the parameter gives it: aliased, as each
            // argument of a differing parameter, `escapes`.)
            let mut source = pair.source;
            if target != pair.target && escapes {
                let (held, aliased) = match self.held_elsewhere_too(&values, source) {
                    Ok(held) => held,
                    Err(Undecided) => return Outcome::Undecided,
                };
                source = held;
                if aliased {
                    hold = ValueHold::Aliased;
                }
            }
            if let PairPlace::Rest(_) = pair.place {
                if let ValueHold::Assigned(_) = hold {
                    hold = ValueHold::Aliased;
                }
                // (A spread of a union of tuples packs one of them: each
                // is the call's own array.)
                source = self.map_type(source, &mut |c, t| c.create_array_literal_type(t));
            }
            let is_alone = matches!(hold, ValueHold::Here | ValueHold::Below);
            let decided = match self.decided_hold(source, target, hold, &values) {
                Ok(decided) => decided,
                Err(Undecided) => return Outcome::Undecided,
            };
            let outcome = self.at_held_site(decided.site(values), |c| {
                c.strict_check_pair((node, args), pair, is_alone, decided.source, decided.target)
            });
            if outcome != Outcome::Held {
                return outcome;
            }
            let outcome = self.strict_check_empty_arguments(node, args, pair, target);
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        self.strict_check_callbacks(node, args)
    }

    /// [`Checker::strict_check_empties`] of each argument that the relation `pair` of the call
    /// `node` relates to `target`.
    fn strict_check_empty_arguments(
        &mut self,
        node: Node,
        args: &[Node],
        pair: ApplicablePair,
        target: TypeId,
    ) -> Outcome {
        let is_a_rest = matches!(pair.place, PairPlace::Rest(_));
        for (position, value) in self.pair_values(node, args, pair).into_iter().enumerate() {
            let slot = if is_a_rest {
                self.element_type(target, Some(position))
            } else {
                target
            };
            if value.is_nil() || slot.is_nil() {
                continue;
            }
            let error_node = self.get_effective_check_node(value);
            let place = (error_node, Some(pair.head));
            // (Each element of a spread is an argument.)
            let is_spread = is_spread_element(self.ast, value);
            let value = if is_spread {
                value.expression(self.ast)
            } else {
                value
            };
            // (A parameter that its function only reads takes what the place holds as such,
            // where no assignment is the argument.)
            let is_alone = matches!(
                self.value_hold(&[value]),
                ValueHold::Here | ValueHold::Below
            );
            let of = if is_alone && self.may_hold_an_empty_array(value) {
                match self.run_of_argument(node, pair.place) {
                    Err(Undecided) => return Outcome::Undecided,
                    Ok(of) => of,
                }
            } else {
                RunOf::Plain
            };
            let steps: &[Step] = if is_spread { &[Step::Each] } else { &[] };
            let at = args.iter().position(|&each| each == value);
            let at = at.and_then(|at| Some((node, i32::try_from(at).ok()?)));
            let value = (value, steps, at.filter(|_| !is_spread));
            let outcome = self.strict_check_empties_given((slot, of), value, place, None);
            if outcome != Outcome::Held {
                return outcome;
            }
            let outcome = self.strict_check_empties_assigned((value.0, place.0));
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
    }

    /// The relation of the array a call packs its rest arguments into, at
    /// the instance `at` of the pin's `signature`, where the pin related
    /// them argument by argument (no rest pair: a tuple of fixed length, an
    /// array, a variadic tuple whose rest is an array,
    /// [`Checker::strict_check_applicable`]): the rest parameter's type, as
    /// the pin's instance types it, related at the pin's as at itself (an
    /// applicability pair), and the instance's rest parameter's type;
    /// `None` where either has no rest parameter or the instance's is the
    /// same.
    fn packed_rest_pair(
        &mut self,
        signature: SignatureId,
        at: SignatureId,
        pairs: &[ApplicablePair],
    ) -> Option<(ApplicablePair, TypeId)> {
        if !self.signature_has_rest_parameter(signature) || !self.signature_has_rest_parameter(at) {
            return None;
        }
        let packed = *self.sig(signature).parameters.last()?;
        let held = *self.sig(at).parameters.last()?;
        let position = i32::try_from(self.sig(signature).parameters.len().checked_sub(1)?).ok()?;
        let source = self.get_type_of_symbol(packed);
        let target = self.get_type_of_symbol(held);
        let head = pairs.first().map_or(
            diag::Argument_of_type_0_is_not_assignable_to_parameter_of_type_1,
            |pair| pair.head,
        );
        (target != source).then_some((
            ApplicablePair {
                source,
                target: source,
                place: PairPlace::Rest(position),
                head,
            },
            target,
        ))
    }

    /// How a site's value of `source`, that of the expressions `values`,
    /// held at `target` and besides as `hold` says ([`Checker::value_hold`]),
    /// is related (D-933): whether the run is aliased, and the pair it relates.
    /// A value of primitives only is held by no other place (it is copied): the
    /// pair as is. An assignment's value is held at the assignment's target type
    /// too: that type is related to `target`, where the pin's relation relates
    /// them, else `target` to it (`let a: number[] | string`, whose `string` the
    /// value is not), so a write through either place is one the other holds.
    /// But the assignment's place may say less than the value's type does (a
    /// read-only view, an `Iterable`): where `target` is related to it, or a
    /// hook fails it at `target` where the pin's relation fails too, the value
    /// is related to `target` as at a site with no assignment
    /// ([`Checker::unrelated_as_made`]), and the pair that fails there is the
    /// site's (D-1291). Where neither type relates to the other (two
    /// unions each with a member the other lacks), the value's own type,
    /// aliased; there, and where the site's place narrows on assignment to the
    /// value's own type (`unknown`), the value's own type is related at the
    /// assignment's target too, aliased, as that pair's failure. Undecided where
    /// a strict run of theirs is.
    fn decided_hold(
        &mut self,
        source: TypeId,
        target: TypeId,
        hold: ValueHold,
        values: &[Node],
    ) -> Result<HeldPair, Undecided> {
        let own = HeldPair {
            below: hold == ValueHold::Below,
            ..HeldPair::new(false, source, target)
        };
        let assigned = match hold {
            ValueHold::Here | ValueHold::Below => return Ok(own),
            _ if self.every_type(source, &mut |c: &mut Checker, t: TypeId| {
                c.ty(t).flags.intersects(TypeFlags::PRIMITIVE)
            }) =>
            {
                return Ok(own);
            }
            ValueHold::Aliased => {
                let (source, aliased) = self.held_elsewhere_too(values, source)?;
                return Ok(HeldPair::new(aliased, source, target));
            }
            // (The value is none of the members it is not of: the `null` of a
            // `let cache: V[] | null`; of two that it may be, which one holds it
            // is the place's to say.)
            ValueHold::Assigned(assigned) => {
                let of_the_value = self.members_of_a_value(assigned, source);
                if self.union_members(of_the_value).len() == 1 {
                    of_the_value
                } else {
                    assigned
                }
            }
        };
        // (Where neither type relates to the other, or the site's place
        // takes the value's own type by its narrowing on assignment,
        // `unknown`'s (a union's narrows to its own members), the value's
        // own type is seen there: the
        // assignment's place holds the value at its own type no wider, as
        // an aliased value, the relation of the assignment's own site,
        // whose literal is exempt where its value is held at a site.)
        let narrows = self.ty(target).flags.intersects(TypeFlags::UNKNOWN);
        let mut decided = None;
        // (What a place gives as the value makes it is held by none, I-1704.)
        let last = last_assigned(self.ast, values);
        let place = self.as_given_by(last, source, assigned)?;
        let site = self.as_given_by(last, source, target)?;
        for (held, view, by_the_site) in [(place, target, false), (site, assigned, true)] {
            let saved = self.enter_value_hold(false, false, false);
            let run = self.run_strict(
                held,
                view,
                RelationKind::Assignable,
                RunOf::Plain,
                None,
                None,
                None,
            );
            self.leave_value_hold(saved);
            if run.undecided {
                return Err(Undecided);
            }
            if run.related {
                // (Where it is the site's type that relates, the
                // assignment's place may be a view that says less than the
                // value's type does, an `Iterable` or a read-only array of
                // a mutable one: the value is related at the site too, as
                // with no run. One that the assignment's place takes no
                // more is the assignment's own error, D-1291.)
                // (`unknown` is the value's own type there, by its narrowing.)
                let there = if self.ty(assigned).flags.intersects(TypeFlags::UNKNOWN) {
                    source
                } else {
                    assigned
                };
                if by_the_site
                    && self.unrelated_as_made(values, source, there)?.is_none()
                    && let Some(pair) = self.unrelated_as_made(values, source, target)?
                {
                    return Ok(pair);
                }
                decided = Some(HeldPair::new(false, held, view));
                break;
            }
            if run.fired.is_none() {
                continue;
            }
            if self.is_type_assignable_to(held, view) {
                decided = Some(HeldPair::new(false, held, view));
                break;
            }
            // (A hook may fire in a relation that the pin's does not hold
            // either, a `ReadonlyMap` at a `Map`, which says nothing of the
            // value: the value itself then answers, as with no run, D-1291.)
            if let Some(pair) = self.unrelated_as_made(values, source, target)? {
                return Ok(pair);
            }
        }
        // (Neither says anything of the places beyond the assignment's.)
        if decided.is_none()
            && let Between::Fails(pair) = self.places_between(values, source, target)?
        {
            return Ok(pair);
        }
        if decided.is_none() || narrows {
            let (held, aliased) = self.held_elsewhere_too(values, source)?;
            let saved = self.enter_value_hold(aliased, false, false);
            let run = self.run_strict(
                held,
                assigned,
                RelationKind::Assignable,
                RunOf::Plain,
                None,
                None,
                None,
            );
            self.leave_value_hold(saved);
            if run.undecided {
                return Err(Undecided);
            }
            if !run.related && run.fired.is_some() {
                return Ok(HeldPair::new(aliased, held, assigned));
            }
            return Ok(decided.unwrap_or_else(|| HeldPair::new(aliased, held, target)));
        }
        Ok(decided.unwrap_or_else(|| HeldPair::new(true, source, target)))
    }

    /// How a run relates the value of the type `source`, that of the
    /// expressions `values`, which another place holds at its own type too: its
    /// type and whether the run is aliased. An iterator that makes each entry it
    /// gives holds nothing that a write through either place reaches, but what
    /// its entries hold (I-1704).
    fn held_elsewhere_too(
        &mut self,
        values: &[Node],
        source: TypeId,
    ) -> Result<(TypeId, bool), Undecided> {
        let value = last_assigned(self.ast, values);
        let given = self.as_given_by(value, source, source)?;
        Ok((given, given == source))
    }

    /// The pair that fails, held as it is here, where the value of
    /// the assignment that is a site's one value (`values`), of the type
    /// `source`, is related to `target` as if the assignment's place did not
    /// hold it: a value that is made there, as
    /// [`Checker::strict_check_held_at`] relates one; none where it relates.
    /// Of a chain of assignments, the value of the last, beside the places
    /// between, which hold it too ([`Checker::places_between`]).
    fn unrelated_as_made(
        &mut self,
        values: &[Node],
        source: TypeId,
        target: TypeId,
    ) -> Result<Option<HeldPair>, Undecided> {
        let value = match self.places_between(values, source, target)? {
            Between::Vouched => return Ok(None),
            Between::Fails(pair) => return Ok(Some(pair)),
            Between::Value(value) => value,
        };
        // (What the value makes is made here, whatever its parts read or
        // assign: a run below an assignment finds those that another place
        // holds.)
        let hold = match self.value_hold(&[value]) {
            ValueHold::Aliased => ValueHold::Below,
            hold => hold,
        };
        let pair = HeldPair {
            aliased: matches!(hold, ValueHold::Aliased | ValueHold::Assigned(_)),
            below: hold == ValueHold::Below,
            source,
            target,
            made: Some(value),
        };
        // (Its error is the site's to report, by the pair it decides.)
        let mut unreported = Vec::new();
        let outcome = self.at_held_site(pair.site(Vec::new()), |c| {
            c.strict_check_runs(
                source,
                target,
                RelationKind::Assignable,
                RunOf::Plain,
                (value, Node::NIL, None),
                Some(&mut unreported),
            )
        });
        match outcome {
            Outcome::Undecided => Err(Undecided),
            Outcome::Held => Ok(None),
            Outcome::Reported => Ok(Some(pair)),
        }
    }

    /// The places that hold a site's value between the site and the value,
    /// where the site's one value (`values`), of the type `source`, is a chain
    /// of assignments (`(a = b = v)`, of which `b`'s), each related to `target`,
    /// the site's type, as [`Checker::decided_hold`] relates the first
    /// assignment's: up to one whose type relates to the site's, for what its
    /// own site let in, the site does. The members of a union that the value is
    /// none of are left out. Each type is asked of once.
    fn places_between(
        &mut self,
        values: &[Node],
        source: TypeId,
        target: TypeId,
    ) -> Result<Between, Undecided> {
        let ast = self.ast;
        let Some(&first) = values.first() else {
            return Ok(Between::Vouched);
        };
        let target = self.members_of_a_value(target, source);
        let last = last_assigned(ast, values);
        let seen = self.as_given_by(last, source, target)?;
        let mut met: FxHashSet<TypeId> = FxHashSet::default();
        let mut value = skip_parentheses(ast, first);
        while value.kind(ast) == SyntaxKind::BinaryExpression
            && value.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        {
            value = skip_parentheses(ast, value.right(ast));
            let place = match self.value_hold(&[value]) {
                ValueHold::Assigned(place) => place,
                // (A variable of the pin's automatic type, or a pattern: the
                // value is held at its own type.)
                ValueHold::Aliased if self.is_aliasing_assignment(value) => {
                    let (held, aliased) = self.held_elsewhere_too(values, source)?;
                    if self.relates_held(held, target, aliased)? {
                        continue;
                    }
                    return Ok(Between::Fails(HeldPair::new(aliased, held, target)));
                }
                _ => continue,
            };
            if !met.insert(place) {
                continue;
            }
            let place = self.members_of_a_value(place, source);
            let given = self.as_given_by(last, source, place)?;
            if self.relates_held(given, target, false)? {
                return Ok(Between::Vouched);
            }
            // (A place of a view that says less: a write through the site's
            // is one that it holds.)
            if self.relates_held(seen, place, false)? {
                continue;
            }
            for (held, view) in [(place, target), (target, place)] {
                if self.is_type_assignable_to(held, view) {
                    return Ok(Between::Fails(HeldPair::new(false, held, view)));
                }
            }
            for view in [target, place] {
                if !self.relates_held(source, view, true)? {
                    return Ok(Between::Fails(HeldPair::new(true, source, view)));
                }
            }
        }
        Ok(Between::Value(value))
    }

    /// The members of the union `ty` that a value of the type `source` may be
    /// of, by the pin's relation; `ty` itself where it is no union, or where
    /// `source` is a union that no one member takes.
    pub(super) fn members_of_a_value(&mut self, ty: TypeId, source: TypeId) -> TypeId {
        if !self.ty(ty).flags.intersects(TypeFlags::UNION) {
            return ty;
        }
        let members = self.filter_type(ty, &mut |c: &mut Checker, member: TypeId| {
            c.is_type_assignable_to(source, member)
        });
        if self.ty(members).flags.intersects(TypeFlags::NEVER) {
            ty
        } else {
            members
        }
    }

    /// Whether the strict assignability relates `source` to `target`; of an
    /// aliased run, also where the pin's own relation alone fails.
    fn relates_held(
        &mut self,
        source: TypeId,
        target: TypeId,
        aliased: bool,
    ) -> Result<bool, Undecided> {
        let saved = self.enter_value_hold(aliased, false, false);
        let run = self.run_strict(
            source,
            target,
            RelationKind::Assignable,
            RunOf::Plain,
            None,
            None,
            None,
        );
        self.leave_value_hold(saved);
        if run.undecided {
            return Err(Undecided);
        }
        Ok(run.related || aliased && run.fired.is_none())
    }

    /// The strict check of the relation `pair` of the call `node` of the
    /// arguments `args`, from `source` to `target`, the parameter's own type
    /// where `is_alone`: no assignment's place holds the value too. A parameter
    /// that its function only reads takes it as such (`only_read`).
    fn strict_check_pair(
        &mut self,
        (node, args): (Node, &[Node]),
        pair: ApplicablePair,
        is_alone: bool,
        source: TypeId,
        target: TypeId,
    ) -> Outcome {
        // Unreported first: the error node (a synthetic expression of a
        // rest's arguments) is made only for a relation that fails.
        let run = self.run_strict(
            source,
            target,
            RelationKind::Assignable,
            RunOf::Plain,
            None,
            None,
            None,
        );
        if run.undecided {
            return Outcome::Undecided;
        }
        if run.related {
            // (Asked again with what the pin's type leaves out,
            // `values_apart`, and what it takes for an object, `object_places`.)
            match self.site_type_apart(source) {
                Err(Undecided) => return Outcome::Undecided,
                Ok(None) if !self.may_share_a_literal(source, target) => return Outcome::Held,
                Ok(_) => {}
            }
        }
        let is_of_depth = run.fired.is_some_and(|fired| fired.row == RELATION_DEPTH);
        let of = if !is_alone || is_of_depth {
            RunOf::Plain
        } else {
            match self.run_of_argument(node, pair.place) {
                Err(Undecided) => return Outcome::Undecided,
                Ok(of) => of,
            }
        };
        let error_node = self.pair_error_node(node, args, pair);
        if Some(error_node) == self.strict_check.applicability_node {
            return Outcome::Held;
        }
        // (The pin elaborates an argument's error in the argument,
        // `getSignatureApplicabilityError`; a rest's spread or `this`, no.)
        let expr = if matches!(pair.place, PairPlace::Argument(_)) {
            error_node
        } else {
            Node::NIL
        };
        let position = match pair.place {
            PairPlace::Argument(position) => usize::try_from(position)
                .ok()
                .and_then(|position| self.position_in_a_spread(args, position)),
            PairPlace::This | PairPlace::Rest(_) => None,
        };
        let objects = &mut self.strict_check.objects;
        let around = std::mem::replace(&mut objects.position_in_a_spread, position);
        let outcome = self.strict_check_at(
            source,
            target,
            RelationKind::Assignable,
            of,
            (error_node, expr, Some(pair.head)),
            None,
        );
        self.strict_check.objects.position_in_a_spread = around;
        outcome
    }

    /// The expressions whose values the relation `pair` of the call `node`
    /// of the arguments `args` relates: the `this` argument, an argument,
    /// or a rest's.
    fn pair_values(&mut self, node: Node, args: &[Node], pair: ApplicablePair) -> Vec<Node> {
        match pair.place {
            PairPlace::This => vec![self.get_this_argument_of_call(node)],
            PairPlace::Argument(position) => usize::try_from(position)
                .ok()
                .and_then(|position| args.get(position).copied())
                .into_iter()
                .collect(),
            PairPlace::Rest(first) => usize::try_from(first)
                .ok()
                .and_then(|first| args.get(first..))
                .unwrap_or_default()
                .to_vec(),
        }
    }

    /// Where the pin reports the relation `pair` of the call `node` of the
    /// arguments `args` (`isSignatureApplicable`'s error node).
    fn pair_error_node(&mut self, node: Node, args: &[Node], pair: ApplicablePair) -> Node {
        match pair.place {
            PairPlace::This => {
                let this_argument = self.get_this_argument_of_call(node);
                if this_argument.is_nil() {
                    node
                } else {
                    this_argument
                }
            }
            PairPlace::Argument(position) => usize::try_from(position)
                .ok()
                .and_then(|position| args.get(position).copied())
                .map_or(node, |arg| self.get_effective_check_node(arg)),
            PairPlace::Rest(first) => {
                let rest = usize::try_from(first)
                    .ok()
                    .and_then(|first| args.get(first..))
                    .unwrap_or_default();
                match rest {
                    [] => node,
                    [only] => self.get_effective_check_node(*only),
                    [first, .., last] => {
                        let synthetic =
                            self.create_synthetic_expression(node, pair.source, false, Node::NIL);
                        set_node_loc(
                            self.ast,
                            synthetic,
                            TextRange::new(first.pos(self.ast), last.end(self.ast)),
                        );
                        synthetic
                    }
                }
            }
        }
    }

    /// The written type arguments `type_arguments` of an instance (by
    /// `mapper`) of the generic signature `generic` that `call` calls, each
    /// related to its constraint by the strict check, reported at it as the pin's
    /// `checkTypeArguments` reports (TS2344), up to the first that
    /// reports or is undecided.
    fn strict_check_type_arguments(
        &mut self,
        (call, generic): (Node, SignatureId),
        mapper: MapperId,
        type_arguments: &[Node],
    ) -> Outcome {
        let type_parameters = self.sig(generic).type_parameters.clone();
        for (&type_parameter, &written) in type_parameters.iter().zip(type_arguments) {
            let constraint = self.get_constraint_of_type_parameter(type_parameter);
            if constraint.is_nil() {
                continue;
            }
            let type_argument = self.instantiate_type(type_parameter, mapper);
            let instantiated = self.instantiate_type(constraint, mapper);
            let target = self.get_type_with_this_argument(instantiated, type_argument, false);
            if self.strict_assignable(type_argument, target, RunOf::Plain) == Some(false) {
                let given = (type_argument, target);
                match self.is_given_within((call, generic), type_parameter, given) {
                    Err(Undecided) => return Outcome::Undecided,
                    Ok(true) => continue,
                    Ok(false) => {}
                }
            }
            let outcome = self.strict_check_at(
                type_argument,
                target,
                RelationKind::Assignable,
                RunOf::Plain,
                (
                    written,
                    Node::NIL,
                    Some(diag::Type_0_does_not_satisfy_the_constraint_1),
                ),
                None,
            );
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
    }

    /// Whether the pin's assignability relates `source` to `target` with
    /// nothing to resolve: their relation is the simple relation's (no
    /// structured type), or the pin's cache holds it related (its
    /// inference compared them, `getInferredType`). A relation asked
    /// afresh here, after the inference, would resolve what the inference
    /// left unresolved (a getter's type that reads the variable being
    /// inferred) and report a circularity the pin does not (D-907). Where
    /// the pin keeps no answer for the pair, it related their members
    /// (`isRelatedTo`'s `skipCaching`): a union of fewer than four members
    /// at a type that is no union, each member; a type that is not
    /// structured at a union of fewer than four, one member.
    fn is_related_by_the_pin_already(&mut self, source: TypeId, target: TypeId) -> bool {
        if self.is_known_related_by_the_pin(source, target) {
            return true;
        }
        let few_members = |checker: &Self, t: TypeId| match &checker.ty(t).data {
            TypeData::Union(union) if union.union_or_intersection.types.len() < 4 => {
                Some(union.union_or_intersection.types.clone())
            }
            _ => None,
        };
        let is_union = |checker: &Self, t: TypeId| checker.ty(t).flags.intersects(TypeFlags::UNION);
        if !is_union(self, target)
            && let Some(members) = few_members(self, source)
        {
            return members
                .iter()
                .all(|&member| self.is_known_related_by_the_pin(member, target));
        }
        let structured = TypeFlags::STRUCTURED_OR_INSTANTIABLE;
        if !self.ty(source).flags.intersects(structured)
            && let Some(members) = few_members(self, target)
        {
            return members
                .iter()
                .any(|&member| self.is_known_related_by_the_pin(source, member));
        }
        false
    }

    /// [`Checker::is_related_by_the_pin_already`] for a pair the pin
    /// relates as a whole.
    fn is_known_related_by_the_pin(&mut self, source: TypeId, target: TypeId) -> bool {
        // (The simple relation resolves no member: a primitive at a
        // primitive or an enum, an object at `object`, where hooks
        // `nominal-enums` and `empty-object-type` fire.)
        if self.is_simple_type_related_to_kind(source, target, RelationKind::Assignable, None) {
            return true;
        }
        let structured = TypeFlags::OBJECT | TypeFlags::INTERSECTION | TypeFlags::INSTANTIABLE;
        let primitive_union = |checker: &Self, t: TypeId| match &checker.ty(t).data {
            TypeData::Union(union) => union
                .union_or_intersection
                .types
                .iter()
                .all(|member| !checker.ty(*member).flags.intersects(structured)),
            _ => !checker.ty(t).flags.intersects(structured),
        };
        if primitive_union(self, source) && primitive_union(self, target) {
            return self.is_type_assignable_to(source, target);
        }
        let (key, _) = self.get_relation_key(source, target, IntersectionState::NONE, false, false);
        // A cache borrowed elsewhere (none is, here) answers "not known".
        self.assignable_relation.try_borrow().is_ok_and(|relation| {
            relation
                .get(key)
                .intersects(RelationComparisonResult::SUCCEEDED)
        })
    }

    /// The instance of the generic signature `generic` whose inferred type
    /// arguments (by `mapper`) the strict check does not relate to their
    /// constraints are their constraints, as the pin's inference takes an
    /// inferred type argument that fails its constraint
    /// (`getInferredType`); `None` where each relates; `Undecided` where
    /// a hook is. `call` is what calls it; nil of none.
    pub(super) fn strict_inferred_instance(
        &mut self,
        (call, generic): (Node, SignatureId),
        mapper: MapperId,
    ) -> Result<Option<SignatureId>, Undecided> {
        let type_parameters = self.sig(generic).type_parameters.clone();
        let mut type_arguments = Vec::with_capacity(type_parameters.len());
        let mut replaced = false;
        for &type_parameter in &type_parameters {
            let type_argument = self.instantiate_type(type_parameter, mapper);
            let constraint = self.get_constraint_of_type_parameter(type_parameter);
            if constraint.is_some() {
                let instantiated = self.instantiate_type(constraint, mapper);
                let target = self.get_type_with_this_argument(instantiated, type_argument, false);
                if self.is_related_by_the_pin_already(type_argument, target) {
                    // (The pin's relation holds: the strict check's decides.)
                    let holds = self
                        .strict_assignable(type_argument, target, RunOf::Plain)
                        .ok_or(Undecided)?;
                    if !holds
                        && !self.is_given_within(
                            (call, generic),
                            type_parameter,
                            (type_argument, target),
                        )?
                    {
                        type_arguments.push(instantiated);
                        replaced = true;
                        continue;
                    }
                }
            }
            type_arguments.push(type_argument);
        }
        Ok(replaced.then(|| self.get_signature_instantiation(generic, &type_arguments, &[], 0)))
    }

    /// Site (3) of the strict check (D-906): the cast `node` of a value of
    /// `expr_type` (`widened_type` widened) to `target_type`, which the
    /// pin accepts by its first try (`target_type` comparable to
    /// `widened_type`; its second try, reported, is site 1's, oriented as a
    /// cast's by [`Checker::enter_cast_comparison`]). In
    /// `submilli` mode the strict comparability runs as the pin's does
    /// (from the cast's type to the value's, else from the value's to the
    /// cast's), each oriented by which side is the value; where both fail
    /// and a hook fired, the pin's error of a cast (TS2352) is reported
    /// with the hook's reason, naming its row.
    pub(crate) fn strict_check_assertion(
        &mut self,
        node: Node,
        expr_type: TypeId,
        widened_type: TypeId,
        target_type: TypeId,
    ) {
        if self.compiler_options.submilli_scope().is_none() || self.skips_elaborated_site(node) {
            return;
        }
        // (A cast is checked at once, deferred by no run: one an
        // elaboration met first is not checked again where the program's
        // check meets it.)
        if !self.strict_check.elaborating && self.strict_check.elaboration_sites.contains(&node) {
            return;
        }
        // (No hook of a comparability is undecided: the undecided one,
        // O-26's, is an assignability's.)
        let first = self.run_strict(
            target_type,
            widened_type,
            RelationKind::Comparable,
            RunOf::Cast(CastValue::Target),
            None,
            None,
            None,
        );
        if first.related {
            self.defer_a_cast_of_empties(node);
            return;
        }
        let second = self.run_strict(
            expr_type,
            target_type,
            RelationKind::Comparable,
            RunOf::Cast(CastValue::Source),
            None,
            None,
            None,
        );
        if second.related {
            self.defer_a_cast_of_empties(node);
            return;
        }
        let Some(fired) = first.fired.or(second.fired) else {
            return;
        };
        let head = diag::Conversion_of_type_0_to_type_1_may_be_a_mistake_because_neither_type_sufficiently_overlaps_with_the_other_If_this_was_intentional_convert_the_expression_to_unknown_first;
        // The pin's second try's form, elaborated along the path to the
        // hook (a member's, a callback's), where that try's own run finds
        // it (not the depth's, whose elaboration writes out each level).
        if fired.row != RELATION_DEPTH {
            let mut reported = Vec::new();
            let run = self.run_strict(
                expr_type,
                target_type,
                RelationKind::Comparable,
                RunOf::Cast(CastValue::Source),
                Some(node),
                Some(head),
                Some(&mut reported),
            );
            if let (false, Some(fired_reported)) = (run.related, run.fired)
                && !reported.is_empty()
            {
                self.report_strict(reported, fired_reported.row, None);
                return;
            }
        }
        let expr_text = self.type_to_string_exported(expr_type);
        let target_text = self.type_to_string_exported(target_type);
        let chain = ErrorChain {
            next: Some(Rc::new(self.fired_reason(&fired))),
            message: head,
            args: args![expr_text, target_text],
        };
        if let Some(diagnostic) =
            create_diagnostic_chain_from_error_chain(self.ast, Some(&chain), node, &[])
        {
            self.report_strict(vec![diagnostic], fired.row, None);
        }
    }

    /// Leaves the cast `node` to the end of the file's check, where it may be of an empty array
    /// that a place holds.
    fn defer_a_cast_of_empties(&mut self, node: Node) {
        if self.may_hold_an_empty_array(node.expression(self.ast)) {
            self.strict_check.deferred.push(DeferredSite::Cast {
                node,
                elaborated: self.strict_check.elaborating,
            });
        }
    }

    /// Rows `nominal-enums` (O-31) and `empty-object-type` (O-26): whether
    /// a strict assignability turns false where the pin's simple relation
    /// relates `source` to `target`. A number of no enum (`number`, or a
    /// number literal that is no enum member) is not assignable to a
    /// numeric enum or its member, which the pin relates for bit flags;
    /// an empty object type (`{}`, an empty literal or interface or class,
    /// a type parameter whose constraint is one), which a primitive may
    /// hold, is not assignable to `object`. An object literal's own fresh
    /// type (`s in {}`, `const o: object = {}`) is the type of an object,
    /// which holds no primitive (D-907), at a union too
    /// ([`Checker::is_object_literals_own_type`]).
    pub(crate) fn hook_simple_relation(
        &mut self,
        strictness: Strictness,
        kind: RelationKind,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> bool {
        if strictness != Strictness::Strict
            || kind != RelationKind::Assignable
            || self.strict_check.proving_cast
        {
            return false;
        }
        let (s, t) = (self.ty(source).flags, self.ty(target).flags);
        let row = if s.intersects(TypeFlags::NUMBER | TypeFlags::NUMBER_LITERAL)
            && !s.intersects(TypeFlags::ENUM | TypeFlags::ENUM_LITERAL)
            && (t.intersects(TypeFlags::ENUM)
                || t.intersects(TypeFlags::NUMBER_LITERAL) && t.intersects(TypeFlags::ENUM_LITERAL))
        {
            NOMINAL_ENUMS
        } else if s.intersects(TypeFlags::OBJECT)
            && t.intersects(TypeFlags::NON_PRIMITIVE)
            && !self.is_object_literals_own_type(source)
        {
            // The pin's simple relation resolves no member. Resolving the
            // source's members while a resolution is in progress may
            // re-enter it (a class's base expression that relates the
            // class), which would change the pin's types (D-907), and
            // outside one may move the pin's report of a circularity
            // (I-788, D-933): the relation is undecided, and its site
            // checked again when the source file's check ends.
            if self.emptiness_is_undecided(source) {
                self.abandon_undecided();
                return true;
            }
            // (An empty class's instance holds no primitive: a class's
            // instance type relates only from an instance, O-30, D-924.)
            let declared = self.get_target_type(source);
            if self.is_class_type(declared) || !self.is_empty_object_type(source) {
                return false;
            }
            EMPTY_OBJECT_TYPE
        } else {
            return false;
        };
        self.fire(
            row,
            diag::Type_0_is_not_assignable_to_type_1,
            FiredArgs::Types(source, target),
            report_errors,
        );
        true
    }

    /// Whether `source` is the own type of an object literal, an object's
    /// (O-26, D-907, D-1955):
    ///
    /// - its fresh type, though the pin gives that to a value beside the literal,
    ///   or in its place, too: where it may, the site asks again
    ///   ([`Checker::note_object_literal`], D-1977);
    /// - the type the pin has not widened but no longer marks fresh, as it
    ///   relates the regular type of a literal, and of each literal in it, to
    ///   a union's members: where the literal is written in the site's value,
    ///   and no other value there may have its type
    ///   ([`Checker::is_told_from_others`]);
    /// - the widened type of what a function whose every return is a literal
    ///   gives, held at the site alone ([`Checker::enter_held_return`]).
    ///
    /// (The pairs of a written or held literal are held by keys of their own,
    /// [`Checker::oriented_key`].)
    fn is_object_literals_own_type(&mut self, source: TypeId) -> bool {
        let flags = self.ty(source).object_flags;
        if flags.intersects(ObjectFlags::FRESH_LITERAL) {
            self.note_object_literal(source);
            return true;
        }
        if !flags.contains(UNWIDENED_LITERAL) {
            return self.is_of_held_source(source);
        }
        self.object_literal_of(source).is_some_and(|literal| {
            self.strict_check.places_held == PlacesHeld::NoneOfObjects
                || self.is_written_literal(literal) && self.is_told_from_others(literal)
        })
    }

    /// Whether the emptiness of the object type `source` (O-26) would
    /// resolve its members, which the pin's simple relation does not,
    /// outside a deferred site's check: while a resolution of types or
    /// members is in progress that may change the pin's types (D-907), and
    /// outside one it may move where the pin first resolves them, and so
    /// what it reports of a circularity (I-788, D-933).
    fn emptiness_is_undecided(&self, source: TypeId) -> bool {
        !self.strict_check.deciding
            && !self
                .ty(source)
                .object_flags
                .intersects(ObjectFlags::MEMBERS_RESOLVED)
    }

    /// Whether a resolution of types or members is in progress, outside a
    /// deferred site's check: a hook that would resolve types the pin's
    /// relation does not is undecided then.
    fn resolving_outside_a_deciding_check(&self) -> bool {
        !self.strict_check.deciding
            && (!self.type_resolutions.is_empty() || !self.members_resolving.is_empty())
    }

    /// Row `nominal-classes` (O-30, D-924): the source and target a strict
    /// assignability relates, of the normalized pair (each `(original,
    /// normalized)`): where the normalization took a class's instance type
    /// that adds no member for its base class's
    /// (`getSingleBaseForNonAugmentingSubtype`), the class is kept, on
    /// either side: as a target, since an instance of the base is no
    /// instance of the class; as a source, whatever the target, since the
    /// relation may go on to a target's member that is the class (a union,
    /// a type argument) and the base is no instance of it. The class has
    /// its base's members, so the pin's structural answer is the same.
    /// Else the normalized pair, an interface that adds no member to an error
    /// class as that class ([`Checker::error_class_extended_alone`]). The
    /// pair of an interface's heritage is kept as it is declared where the two
    /// differ, so that O-30 leaves it alone.
    pub(crate) fn hook_normalized_classes(
        &mut self,
        strictness: Strictness,
        kind: RelationKind,
        (original_source, source): (TypeId, TypeId),
        (original_target, target): (TypeId, TypeId),
    ) -> (TypeId, TypeId) {
        if strictness != Strictness::Strict || kind != RelationKind::Assignable {
            return (source, target);
        }
        let kept = (
            self.kept_normalized_class(original_source, source),
            self.kept_normalized_class(original_target, target),
        );
        // (Equal ones hold at once, as the pin has them.)
        let declared = (original_source, original_target);
        if kept.0 != kept.1 && self.strict_check.interface_heritage == Some(declared) {
            return declared;
        }
        kept
    }

    /// `original` where `normalized`, its normalized type, took its class's
    /// instance type for a base class's; else `normalized`, or the error
    /// class it adds nothing to ([`Checker::error_class_extended_alone`]).
    fn kept_normalized_class(&mut self, original: TypeId, normalized: TypeId) -> TypeId {
        if normalized != original && self.ty(original).flags.intersects(TypeFlags::OBJECT) {
            let declared = self.get_target_type(original);
            if declared != self.get_target_type(normalized) && self.is_class_type(declared) {
                return original;
            }
        }
        self.error_class_extended_alone(normalized)
            .unwrap_or(normalized)
    }

    /// The class of the global scope's errors that the interface `t` extends
    /// and adds no member to: `TypeError`, of `interface NetError extends
    /// TypeError {}`. Where those classes stand alone the pin's normalization
    /// finds it, and ends there, as each declares its constructor. It does not
    /// where the class is rendered as an interface beside its value: it walks
    /// no interface of no type parameter whose bases have no `this`. `None`
    /// for any other type: an interface over `RegExp` or a `Temporal` type
    /// relates by its members (I-4445).
    fn error_class_extended_alone(&mut self, t: TypeId) -> Option<TypeId> {
        let mut current = t;
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        loop {
            let data = self.ty(current);
            let symbol = data.symbol;
            if !data.object_flags.intersects(ObjectFlags::INTERFACE)
                || data.object_flags.intersects(ObjectFlags::REFERENCE)
                || !seen.insert(current)
                || self.is_class_type(current)
            {
                break;
            }
            let members = self.get_members_of_symbol(symbol);
            if self.symbols.len(members) != 0 {
                break;
            }
            let bases = self.get_base_types_shared(current);
            let [base] = bases.iter().as_slice() else {
                break;
            };
            current = self.get_normalized_type(*base, false);
        }
        (current != t && self.is_global_error(current)).then_some(current)
    }

    /// Whether `t` is an instance of the global scope's `Error` or of a class
    /// over it.
    fn is_global_error(&mut self, t: TypeId) -> bool {
        self.global_error_class()
            .is_some_and(|error| self.is_instance_of_class(t, error))
    }

    /// Rows `nominal-classes` (O-30) and `nominal-method-interfaces`
    /// (O-32, D-924): whether the strict assignability of the relater `r`
    /// turns false where the pin relates `source` (an object type or an
    /// intersection, the source's apparent type) to the object type
    /// `target` by their members (`structuredTypeRelatedTo`'s structural
    /// comparison, which resolves the same members this reads):
    ///
    /// - a class's instance type relates only from an instance of its own
    ///   class or a subclass, by the chain of the classes' bases
    ///   ([`Checker::is_instance_of_class`]), the prelude's classes among
    ///   them; the pair of an interface's relation to a class it extends
    ///   is a declaration's, left alone (`interface_heritage`);
    /// - an interface with a method, own or inherited, does not relate
    ///   from a plain object type ([`Checker::is_plain_object_type`]); an
    ///   object literal's own type is written for it: as the runtime, a
    ///   class's instance, another interface's value and a primitive
    ///   relate by their members. `Object`, whose members every object's
    ///   apparent type has, is left alone.
    ///
    /// A cast's comparability keeps the pin's answer (a cast stays
    /// TypeScript's); a cast's proof runs O-30 alone, as the back end
    /// holds a class's type only of its instances (D-924).
    pub(crate) fn hook_nominal_relation(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> bool {
        let Ok((kind, strictness)) = r
            .try_borrow()
            .map(|relater| (relater.kind, relater.strictness))
        else {
            return false;
        };
        if strictness != Strictness::Strict || kind != RelationKind::Assignable {
            return false;
        }
        let declared = self.get_target_type(target);
        let declared_flags = self.ty(declared).object_flags;
        let row = if self.is_class_type(declared) {
            if self.strict_check.interface_heritage == Some((source, target))
                || self.is_instance_of_class(source, declared)
            {
                return false;
            }
            NOMINAL_CLASSES
        } else if declared_flags.intersects(ObjectFlags::INTERFACE)
            && !self.strict_check.proving_cast
            // (`Object`'s members are those of every object's apparent
            // type, which no value declares: D-924.)
            && declared != self.global_object_type
            && self.is_plain_object_type(source)
            && self.has_method(target, declared)
        {
            NOMINAL_METHOD_INTERFACES
        } else {
            return false;
        };
        self.fire(
            row,
            diag::Type_0_is_not_assignable_to_type_1,
            FiredArgs::Types(source, target),
            report_errors,
        );
        true
    }

    /// Whether `source` (or a member of an intersection `source`) is an
    /// instance of the class whose declared type is `class`: of the class
    /// itself, or of a class whose chain of base classes reaches it (O-30).
    /// The walk follows classes only, each once: an interface that extends
    /// the class, or a class whose base is such an interface, is no
    /// subclass, as its values may be plain objects.
    fn is_instance_of_class(&mut self, source: TypeId, class: TypeId) -> bool {
        let mut pending = vec![source];
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        while let Some(t) = pending.pop() {
            let data = self.ty(t);
            if let TypeData::Intersection(intersection) = &data.data {
                pending.extend(intersection.union_or_intersection.types.iter().copied());
                continue;
            }
            if !data
                .object_flags
                .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE)
            {
                continue;
            }
            let declared = self.get_target_type(t);
            if declared == class {
                return true;
            }
            if !self.is_class_type(declared) || !seen.insert(declared) {
                continue;
            }
            pending.extend(self.get_base_types_shared(declared).iter().copied());
        }
        false
    }

    /// Whether `declared`, the declared type of an object type, is a
    /// class's instance type (O-30): a class's, or of a class the global
    /// scope renders as an interface beside a value of its name (D-703:
    /// `RegExp`, `TextEncoder`, the `Temporal` types, a package's class
    /// beside a value of its name), which `SubmilliScope::class_interfaces`
    /// names by its file and its path of names. No interface is one in
    /// `pin` mode.
    pub fn is_class_type(&mut self, declared: TypeId) -> bool {
        let data = self.ty(declared);
        if data.object_flags.intersects(ObjectFlags::CLASS) {
            return true;
        }
        let symbol = data.symbol;
        data.object_flags.intersects(ObjectFlags::INTERFACE) && self.is_class_symbol(symbol)
    }

    /// Whether `symbol` is a class: one declared as a class, or one that the
    /// global scope renders as an interface beside a value of its name
    /// ([`Checker::is_class_type`]), whose value constructs it. Kept per
    /// symbol.
    pub fn is_class_symbol(&mut self, symbol: SymbolId) -> bool {
        if symbol.is_nil() {
            return false;
        }
        let data = self.sym(symbol);
        if data.flags.intersects(SymbolFlags::CLASS) {
            return true;
        }
        if !data.flags.intersects(SymbolFlags::INTERFACE) {
            return false;
        }
        if let Some(&known) = self.strict_check.class_interfaces.get(&symbol) {
            return known;
        }
        let known = data
            .declarations
            .iter()
            .any(|&declaration| self.class_interface(declaration).is_some());
        self.strict_check.class_interfaces.insert(symbol, known);
        known
    }

    /// The instance that `constructor_type`, of the construct signatures
    /// `signatures`, constructs where it is the type of the value beside a
    /// class that the global scope renders as an interface
    /// ([`Checker::is_class_type`]). `RangeErrorConstructor` extends
    /// `ErrorConstructor`, so by its signatures alone `x instanceof
    /// RangeError` would narrow to `RangeError | Error`. TypeScript's library
    /// declares a `prototype: RangeError` there, which the contract's
    /// interface has not (D-2244). `None` for any other type.
    pub(crate) fn hook_constructed_class(
        &mut self,
        constructor_type: TypeId,
        signatures: &[SignatureId],
    ) -> Option<TypeId> {
        // (One signature constructs one class, as the pin reads it.)
        if signatures.len() < 2 {
            return None;
        }
        self.constructed_class(constructor_type, signatures)
    }

    /// [`Checker::hook_constructed_class`] of any number of signatures.
    fn constructed_class(
        &mut self,
        constructor_type: TypeId,
        signatures: &[SignatureId],
    ) -> Option<TypeId> {
        self.compiler_options.submilli_scope()?;
        signatures.iter().find_map(|&signature| {
            let erased = self.get_erased_signature(signature);
            let instance = self.get_return_type_of_signature(erased);
            let class = self.ty(instance).symbol;
            (self.is_class_symbol(class)
                && self.sym(class).flags.intersects(SymbolFlags::VARIABLE)
                && self.get_type_of_symbol(class) == constructor_type)
                .then_some(instance)
        })
    }

    /// Whether the subtype reduction keeps `t` beside another such type that
    /// it does not derive from, whatever their members: a class's instance
    /// ([`Checker::is_class_type`]), or the constructor of a class that the
    /// global scope renders as an interface beside it, whose instances differ
    /// by that class alone (`[RangeError, TypeError]`, whose interfaces have
    /// the same members).
    pub(crate) fn is_kept_beside_classes(&mut self, t: TypeId) -> bool {
        let declared = self.get_target_type(t);
        if self.is_class_type(declared) {
            return true;
        }
        if self.compiler_options.submilli_scope().is_none()
            || !self.ty(t).object_flags.intersects(ObjectFlags::INTERFACE)
        {
            return false;
        }
        // (Such a constructor is the library's. A program's own interface is
        // told by its declaration, with no signature of it resolved: one may
        // be of the type of the value whose union is being reduced.)
        let symbol = self.ty(t).symbol;
        let declaration = self.sym(symbol).declarations.iter().next().copied();
        if !declaration.is_some_and(|declaration| self.is_library_declaration(declaration)) {
            return false;
        }
        let signatures = self.get_signatures_of_type(t, SignatureKind::CONSTRUCT);
        self.constructed_class(t, &signatures).is_some()
    }

    /// Whether `property` is a data field of a class that the global scope
    /// renders as an interface beside a value of its name (`Error`'s
    /// `message`): a property signature there, as a class's accessor is
    /// ([`Checker::class_interface_accessor`]).
    pub fn is_class_interface_field(&mut self, property: SymbolId) -> bool {
        let ast = self.ast;
        let data = self.sym(property);
        let holder = data.parent;
        data.declarations
            .iter()
            .any(|declaration| declaration.kind(ast) == SyntaxKind::PropertySignature)
            && self.is_class_symbol(holder)
            && self.class_interface_accessor(property).is_none()
    }

    /// The class that the interface declaration `declaration` is rendered
    /// for by the global scope ([`Checker::is_class_type`]).
    fn class_interface(&self, declaration: Node) -> Option<&ClassInterface> {
        let scope = self.compiler_options.submilli_scope()?;
        let ast = self.ast;
        if scope.class_interfaces.is_empty()
            || declaration.kind(ast) != SyntaxKind::InterfaceDeclaration
        {
            return None;
        }
        let name = declaration.name(ast);
        if name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        // (Its path of names, as the global scope's entries read it: the
        // namespaces around it and its own; an ambient module's name is its
        // file's.)
        let mut path = vec![name.text(ast).to_string()];
        let mut node = declaration.parent(ast);
        while node.is_some() && node.kind(ast) != SyntaxKind::SourceFile {
            if node.kind(ast) == SyntaxKind::ModuleDeclaration {
                let name = node.name(ast);
                if name.kind(ast) == SyntaxKind::Identifier {
                    path.push(name.text(ast).to_string());
                }
            }
            node = node.parent(ast);
        }
        path.reverse();
        let file = get_source_file_of_node(ast, declaration);
        let file_path = source_file_info(ast, file).path.clone();
        scope.class_interfaces.get(&(file_path, path))
    }

    /// The accessor of a class that `property`, a property of the interface
    /// the global scope renders for the class, stands for
    /// ([`Checker::is_class_type`]; `RegExp`'s `source`): the interface
    /// writes it as a property, and the class's prototype has it. `None`
    /// for any other property.
    #[must_use]
    pub fn class_interface_accessor(&self, property: SymbolId) -> Option<ClassAccessor> {
        if property.is_nil() {
            return None;
        }
        let data = self.sym(property);
        if !data.flags.intersects(SymbolFlags::PROPERTY) {
            return None;
        }
        let name = self.ast.names.text(&data.name);
        data.declarations.iter().find_map(|&declaration| {
            let class = self.class_interface(declaration.parent(self.ast))?;
            class.accessors.get(name).copied()
        })
    }

    /// Whether `source` is a plain object type (O-32): an object type of
    /// no class or interface (a type literal, a widened object literal's
    /// type, a function's, a mapped type), or an intersection of only
    /// such. An object literal's own type is no plain one: the literal is
    /// written at the place (its fresh type; the regular type the pin
    /// relates in its place at a union, `isRelatedTo`; a literal with a
    /// spread's, which is never fresh), and is typed as the interface it is
    /// written for (D17, D-924); so is the widened type of a literal a
    /// function expression or an arrow returns, written for the place of
    /// the function ([`Checker::is_returned_literal`]). A value held at a
    /// variable first, or returned by a function declaration or a method,
    /// has the literal's widened type, which is plain
    /// (`getWidenedTypeOfObjectLiteral` keeps no `ObjectLiteral` flag). A
    /// class's static side is a class's, no plain object.
    fn is_plain_object_type(&self, source: TypeId) -> bool {
        let data = self.ty(source);
        match &data.data {
            TypeData::Intersection(intersection) => intersection
                .union_or_intersection
                .types
                .iter()
                .all(|&member| self.is_plain_object_member(member)),
            _ => self.is_plain_object_member(source),
        }
    }

    /// Whether the type `ty`, no intersection, is a plain object type
    /// ([`Checker::is_plain_object_type`]).
    fn is_plain_object_member(&self, ty: TypeId) -> bool {
        let data = self.ty(ty);
        // (The type built of what a call makes tells who holds it, not that
        // the literal is written at the place: `fresh_values`, D-1006.)
        let written = if data.object_flags.intersects(ObjectFlags::HELD_HERE) {
            ObjectFlags::NONE
        } else {
            ObjectFlags::OBJECT_LITERAL
        };
        if !data.flags.intersects(TypeFlags::OBJECT)
            || data
                .object_flags
                .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE | written)
        {
            return false;
        }
        let symbol = data.symbol;
        if symbol.is_nil() {
            return true;
        }
        let flags = self.sym(symbol).flags;
        if flags.intersects(SymbolFlags::CLASS) {
            return false;
        }
        !(flags.intersects(SymbolFlags::OBJECT_LITERAL)
            && self.is_returned_literal(self.sym(symbol).value_declaration))
    }

    /// Whether the object literal `literal` is returned by a function
    /// expression or an arrow (its expression body, or a `return`'s value,
    /// through parentheses and a conditional's branches): written for the
    /// place of the function, whose contextual return type it takes
    /// (O-32, D-924).
    fn is_returned_literal(&self, literal: Node) -> bool {
        let ast = self.ast;
        if literal.is_nil() || literal.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return false;
        }
        let mut node = literal;
        let mut parent = node.parent(ast);
        while !parent.is_nil()
            && (parent.kind(ast) == SyntaxKind::ParenthesizedExpression
                || parent.kind(ast) == SyntaxKind::ConditionalExpression
                    && parent.condition(ast) != node)
        {
            node = parent;
            parent = node.parent(ast);
        }
        let function = if parent.kind(ast) == SyntaxKind::ArrowFunction && parent.body(ast) == node
        {
            parent
        } else if parent.kind(ast) == SyntaxKind::ReturnStatement {
            get_containing_function(ast, parent)
        } else {
            return false;
        };
        is_function_expression_or_arrow_function(ast, function)
    }

    /// Whether the interface `target`, of the declared type `declared`, has
    /// a method, own or inherited (O-32): a property of its members
    /// declared as a method. Kept per declared type, as its type arguments
    /// change no declaration.
    fn has_method(&mut self, target: TypeId, declared: TypeId) -> bool {
        if let Some(&known) = self.strict_check.method_interfaces.get(&declared) {
            return known;
        }
        let properties = self.get_properties_of_type(target);
        let has = properties
            .iter()
            .any(|&property| self.sym(property).flags.intersects(SymbolFlags::METHOD));
        self.strict_check.method_interfaces.insert(declared, has);
        has
    }

    /// Row `relation-depth` (O-121): the answer of a relater of
    /// `strictness` at the backstop of 100 levels of nesting, from `source`
    /// to `target`: the pin's assumption (`Maybe`), or in the strict check
    /// a failure, reported as the pin reports a stack overflow (TS2321).
    pub(crate) fn hook_relation_depth(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        strictness: Strictness,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> Ternary {
        // (In a cast's proof too, D-919: a cast whose types relate past 100
        // levels is no proof, as the cast's comparability fails there.)
        if strictness != Strictness::Strict {
            return Ternary::MAYBE;
        }
        if report_errors {
            let source_text = self.type_to_string_exported(source);
            let target_text = self.type_to_string_exported(target);
            self.report_error(
                r,
                diag::Excessive_stack_depth_comparing_types_0_and_1,
                args![source_text, target_text],
            );
        }
        self.fire(
            RELATION_DEPTH,
            diag::Excessive_stack_depth_comparing_types_0_and_1,
            FiredArgs::Types(source, target),
            report_errors,
        );
        self.strict_check.run.depth_failed = true;
        Ternary::FALSE
    }

    /// The hooks of the signature comparisons a relater of `kind` and
    /// `strictness` runs (`signatureRelatedTo`): the strict
    /// assignability's, or none. (`signature_related_to` reads both in the
    /// one borrow it reads the kind in.)
    pub(crate) fn signature_hooks_of(kind: RelationKind, strictness: Strictness) -> SignatureHooks {
        if strictness == Strictness::Strict && kind == RelationKind::Assignable {
            SignatureHooks::Assignable
        } else {
            SignatureHooks::Pin
        }
    }

    /// [`Checker::signature_hooks_of`] the relater `r`, for the relater's
    /// generic references (`hook_variances`), whose callers in
    /// `structured.rs` hold no borrow of it across the call: a relater
    /// borrowed mutably there would be a defect of that code, and then its
    /// variances are the pin's.
    pub(crate) fn signature_hooks(&self, r: &Rc<RefCell<Relater>>) -> SignatureHooks {
        r.try_borrow().map_or(SignatureHooks::Pin, |relater| {
            Self::signature_hooks_of(relater.kind, relater.strictness)
        })
    }

    /// Whether the declaration `node` is in a library file: the prelude's, or
    /// a package's. Each file's answer is kept.
    fn is_library_declaration(&mut self, node: Node) -> bool {
        if node.is_nil() {
            return false;
        }
        let file = get_source_file_of_node(self.ast, node);
        if let Some(&library) = self.strict_check.library_files.get(&file) {
            return library;
        }
        let path = &source_file_info(self.ast, file).path;
        let library = is_source_file_default_library(self.program, path);
        self.strict_check.library_files.insert(file, library);
        library
    }

    /// Whether the declaration `node` is the prelude's: a library file's
    /// (the runtime's declarations, or the harness's `lib.*.d.ts`) at its
    /// global scope, outside a package's ambient module (`declare module
    /// "name"`, the packages' files are library files too). The walk up is
    /// bounded by the declaration's depth.
    pub fn is_prelude_declaration(&mut self, node: Node) -> bool {
        if !self.is_library_declaration(node) {
            return false;
        }
        let ast = self.ast;
        let file = get_source_file_of_node(ast, node);
        let mut current = node.parent(ast);
        while current.is_some() && current != file {
            if current.kind(ast) == SyntaxKind::ModuleDeclaration
                && current.name(ast).kind(ast) == SyntaxKind::StringLiteral
            {
                return false;
            }
            current = current.parent(ast);
        }
        true
    }

    /// Row `method-parameter-variance` (O-23, D-918): of a comparison of
    /// signatures with `hooks`, in `check_mode`, of a target declared by
    /// `target_declaration` whose parameters the pin relates bivariantly
    /// (`strict_variance` false: a method's, a method signature's or a
    /// constructor's), whether they and its `this` relate contravariantly,
    /// as a function's: in the strict assignability, where the program
    /// declares it, or the source's, `source_declaration` (the prelude's
    /// methods compared with the prelude's keep TypeScript's bivariance,
    /// as the variance of its containers is row `array-invariance`'s,
    /// O-20, PRF-020; a method the program writes, at a method of the
    /// prelude it overrides or implements, `set(k, v: Dog)` of a class
    /// extending `Map<string, Animal>`, is called through the prelude's
    /// type with what it takes). With the hooks a callback parameter's
    /// comparison runs (O-24 only under such a method).
    pub(crate) fn hook_method_variance(
        &mut self,
        hooks: SignatureHooks,
        check_mode: SignatureCheckMode,
        strict_variance: bool,
        target_declaration: Node,
        source_declaration: Node,
    ) -> (bool, SignatureHooks) {
        if hooks != SignatureHooks::Assignable
            || strict_variance
            || check_mode.intersects(SignatureCheckMode::CALLBACK)
            || !self.strict_function_types
            || target_declaration.is_nil()
        {
            return (false, hooks);
        }
        // (A source of no declaration is the checker's own, no method the
        // program wrote.)
        if self.is_prelude_declaration(target_declaration)
            && (source_declaration.is_nil() || self.is_prelude_declaration(source_declaration))
        {
            return (false, SignatureHooks::AssignableUnderPreludeMethod);
        }
        (true, hooks)
    }

    /// A parameter (or `this`) of a method that relates contravariantly
    /// (O-23) failed, from `target_type` to `source_type`: the row's
    /// where the pin's other try, from `source_type` to `target_type`,
    /// holds in the pin's relation ([`Checker::pin_try_holds`]), so the
    /// pin's bivariant relation holds there.
    pub(crate) fn note_method_variance(
        &mut self,
        source_type: TypeId,
        target_type: TypeId,
        report_errors: bool,
    ) {
        if self.pin_try_holds(source_type, target_type) {
            self.fire(
                METHOD_PARAMETER_VARIANCE,
                diag::Type_0_is_not_assignable_to_type_1,
                FiredArgs::Types(target_type, source_type),
                report_errors,
            );
        }
    }

    /// Row `callback-return-variance` (O-24, D-918): whether, of a
    /// callback's comparison with `hooks` in `check_mode`, the results
    /// relate covariantly only: a callback parameter of a method of the
    /// program (`BIVARIANT_CALLBACK`, which the pin relates both ways), in
    /// the strict assignability.
    pub(crate) fn hook_callback_return_variance(
        &self,
        hooks: SignatureHooks,
        check_mode: SignatureCheckMode,
    ) -> bool {
        hooks == SignatureHooks::Assignable
            && check_mode.intersects(SignatureCheckMode::BIVARIANT_CALLBACK)
    }

    /// A callback's results under a method (O-24) failed, from
    /// `source_return` to `target_return`: the row's where the pin's first
    /// try, from `target_return` to `source_return`, holds in the pin's
    /// relation ([`Checker::pin_try_holds`]).
    pub(crate) fn note_callback_return_variance(
        &mut self,
        source_return: TypeId,
        target_return: TypeId,
        report_errors: bool,
    ) {
        if self.pin_try_holds(target_return, source_return) {
            self.fire(
                CALLBACK_RETURN_VARIANCE,
                diag::Type_0_is_not_assignable_to_type_1,
                FiredArgs::Types(source_return, target_return),
                report_errors,
            );
        }
    }

    /// Whether the pin's assignability relates `source` to `target`, as
    /// the pin's try of a bivariant comparison that the strict
    /// assignability drops does (O-23, O-24: only in an assignability,
    /// never a cast's). The pin's relation, not the strict one: where the
    /// strict try would fail only by a hook nested in it (a method's
    /// parameter again, an enum), the pin's bivariant relation still holds,
    /// so the failure is still the row's. A relation of the pin's fires no
    /// hook.
    fn pin_try_holds(&mut self, source: TypeId, target: TypeId) -> bool {
        self.is_type_assignable_to(source, target)
    }

    /// Row `rest-and-overrides` (O-35, D-918) at a top signature `target`
    /// (TypeScript's type of any function, `(...a: never[]) => unknown`),
    /// which the pin relates before it compares parameters: as
    /// [`Checker::hook_rest_function`] where the program declares it; one
    /// the prelude declares (the constraint of `ReturnType` and
    /// `Parameters`, which no call is made through), or none does, keeps
    /// the pin's answer.
    pub(crate) fn hook_top_rest_function(
        &mut self,
        hooks: SignatureHooks,
        source: SignatureId,
        target: SignatureId,
        report_errors: bool,
    ) -> Option<(&'static Message, Vec<String>)> {
        let declaration = self.sig(target).declaration;
        // (A signature of no declaration is the checker's own, no type a
        // program wrote.)
        if hooks == SignatureHooks::Pin
            || declaration.is_nil()
            || self.is_prelude_declaration(declaration)
        {
            return None;
        }
        self.hook_rest_function(hooks, source, target, report_errors)
    }

    /// Row `rest-and-overrides` (O-35, D-918): in the strict
    /// assignability (`hooks`), whether the signature `target`, of a rest
    /// parameter, is not satisfied by `source` (of a generic source, its
    /// instance in the target's context): a function type of a rest
    /// parameter is satisfied only by a function of a rest parameter of the
    /// same arity: as many declared parameters (`this` aside), the last
    /// one each's rest, whatever its type (an array's, a tuple's, a type
    /// parameter's), as the runtime gives a function one slot of each
    /// declared parameter and packs a rest's arguments into its slot by
    /// the type a call is made through (SUB-1828). The reason,
    /// the pin's message of a tuple's variadic element, where it is not.
    pub(crate) fn hook_rest_function(
        &mut self,
        hooks: SignatureHooks,
        source: SignatureId,
        target: SignatureId,
        report_errors: bool,
    ) -> Option<(&'static Message, Vec<String>)> {
        // (A cast's proof keeps the pin's answer, D-919: no call is made
        // through the cast's type that a check at run time could guard.)
        if hooks == SignatureHooks::Pin
            || self.strict_check.proving_cast
            || self.strict_check.overload_pair == Some((source, target))
            || !self.signature_has_rest_parameter(target)
        {
            return None;
        }
        let source_rest = self.signature_has_rest_parameter(source);
        let source_count = self.sig(source).parameters.len();
        let target_count = self.sig(target).parameters.len();
        if source_rest && source_count == target_count {
            return None;
        }
        let target_position = target_count.saturating_sub(1);
        let (message, args) = if source_rest {
            let source_position = source_count.saturating_sub(1);
            (
                diag::Variadic_element_at_position_0_in_source_does_not_match_element_at_position_1_in_target,
                args![source_position, target_position],
            )
        } else {
            (
                diag::Source_provides_no_match_for_variadic_element_at_position_0_in_target,
                args![target_position],
            )
        };
        self.fire(
            REST_AND_OVERRIDES,
            message,
            FiredArgs::Texts(args.clone()),
            report_errors,
        );
        Some((message, args))
    }

    /// Rows `guard-false-branch` (O-138) and `assertion-predicates` (O-139,
    /// PRF-006): in the strict assignability (`hooks`), why the signature
    /// `source` does not satisfy the predicate of the signature `target`,
    /// where the pin's comparison lets it (`compare_types` is the
    /// relation's own):
    ///
    /// - a type guard's (`x is T`, `this is T`) type relates both ways: a
    ///   call that returns `false` takes the target's type out of the
    ///   value's, and a guard of a narrower type returns `false` for other
    ///   values of it. A source of no guard, or of a type the target's
    ///   does not hold, the pin rejects itself;
    /// - an assertion's (`asserts x is T`, `asserts x`) is satisfied by an
    ///   assertion of the same parameter (or `this`) alone, of a type the
    ///   target's holds (a narrower one asserts more; `asserts x` is
    ///   satisfied by a type that holds no falsy value too). The pin
    ///   compares none of it: such a target returns `void`, which any
    ///   result satisfies.
    ///
    /// Two signatures of the prelude (`Array` at `ReadonlyArray`, whose
    /// `every` guards `this`) keep the pin's answer: a declaration of the
    /// prelude is trusted (D-296). So does an overload's compatibility with
    /// its implementation, whose body the rule after the check holds to the
    /// overload's predicate. A cast's proof asks the hook too: nothing
    /// tests a function's predicate at run time.
    ///
    /// It asks what the pin asks next, in its order: the return types first,
    /// none that is being resolved, as a predicate inferred from a body in
    /// flight would be an error of the body (TS7023). An assertion is never
    /// inferred, so no function's body is asked for one. The message's
    /// arguments are written where it is reported alone.
    pub(crate) fn hook_predicates(
        &mut self,
        hooks: SignatureHooks,
        source: SignatureId,
        target: SignatureId,
        report_errors: bool,
        compare_types: &TypeComparer,
    ) -> Option<(&'static Message, Vec<String>)> {
        if hooks == SignatureHooks::Pin
            || self.strict_check.trusts_guards
            || self.strict_check.overload_pair == Some((source, target))
        {
            return None;
        }
        let returned = self.get_non_circular_return_type_of_signature(target);
        if returned == self.any_type {
            return None;
        }
        if returned != self.void_type {
            self.get_non_circular_return_type_of_signature(source);
        }
        let at = self.get_type_predicate_of_signature(target);
        if at.is_nil() {
            return None;
        }
        let (source_declaration, target_declaration) =
            (self.sig(source).declaration, self.sig(target).declaration);
        if self.is_prelude_declaration(target_declaration)
            && (source_declaration.is_nil() || self.is_prelude_declaration(source_declaration))
        {
            return None;
        }
        let (at_kind, at_index, at_type) = {
            let at = self.pred(at);
            (at.kind, at.parameter_index, at.t)
        };
        let asserts = matches!(
            at_kind,
            TypePredicateKind::ASSERTS_IDENTIFIER | TypePredicateKind::ASSERTS_THIS
        );
        let own = if asserts && !self.writes_predicate(source) {
            TypePredicateId::NIL
        } else {
            self.get_type_predicate_of_signature(source)
        };
        if own.is_nil() {
            if !asserts {
                // (The pin's own failure.)
                return None;
            }
            let args = FiredArgs::Signature(source);
            return Some(self.fire_predicate(
                ASSERTION_PREDICATES,
                diag::Signature_0_must_be_a_type_predicate,
                args,
                report_errors,
            ));
        }
        let (own_kind, own_index, own_type) = {
            let own = self.pred(own);
            (own.kind, own.parameter_index, own.t)
        };
        let same_subject = own_kind == at_kind && own_index == at_index;
        let (row, holds) = if asserts {
            let holds = same_subject
                && match (own_type.is_some(), at_type.is_some()) {
                    (true, true) => self.relate_predicate_types(compare_types, own_type, at_type),
                    // (What a predicate says is without row
                    // `empty-object-route-truthiness`, D-1209.)
                    (true, false) => !self
                        .has_type_facts(own_type, TypeFacts::FALSY.union(TypeFacts::OF_PREDICATE)),
                    (false, true) => false,
                    (false, false) => true,
                };
            (ASSERTION_PREDICATES, holds)
        } else {
            // (Another subject, and a type the target's does not hold, the
            // pin rejects.)
            let holds =
                !same_subject || self.relate_predicate_types(compare_types, at_type, own_type);
            (GUARD_FALSE_BRANCH, holds)
        };
        if holds {
            return None;
        }
        Some(self.fire_predicate(
            row,
            diag::Type_predicate_0_is_not_assignable_to_1,
            FiredArgs::Predicates(own, at),
            report_errors,
        ))
    }

    /// Whether [`Checker::hook_predicates`] is what an error of the strict
    /// check names as its row.
    pub(super) fn is_of_predicates(diagnostic: &Diagnostic) -> bool {
        matches!(
            diagnostic.submilli_rule,
            Some(GUARD_FALSE_BRANCH | ASSERTION_PREDICATES)
        )
    }

    /// Fires `row` for [`Checker::hook_predicates`]: its message, with the
    /// arguments written where it is reported.
    fn fire_predicate(
        &mut self,
        row: &'static str,
        message: &'static Message,
        args: FiredArgs,
        report_errors: bool,
    ) -> (&'static Message, Vec<String>) {
        let texts = if report_errors {
            self.fired_texts(&args)
        } else {
            Vec::new()
        };
        self.fire(row, message, args, report_errors);
        (message, texts)
    }

    /// Whether the declaration of `signature`, or of one it is composed of,
    /// writes a predicate as its result.
    fn writes_predicate(&self, signature: SignatureId) -> bool {
        let mut pending = vec![signature];
        while let Some(signature) = pending.pop() {
            let data = self.sig(signature);
            if data.target.is_some() {
                pending.push(data.target);
            } else if let Some(composite) = &data.composite {
                pending.extend(composite.signatures.iter().copied());
            } else if data.declaration.is_some() {
                let written = data.declaration.type_(self.ast);
                if written.is_some() && is_type_predicate_node(self.ast, written) {
                    return true;
                }
            }
        }
        false
    }

    /// Whether the type `source` of a predicate relates to `target`, by the
    /// relation's own comparison, unreported. Where it does not, the row of
    /// [`Checker::hook_predicates`] is the cause, not a hook that fired
    /// within the comparison, which the pin does not make (but the depth's,
    /// whose failure holds only as deep as it was met, as in
    /// [`Checker::relate_back`]).
    fn relate_predicate_types(
        &mut self,
        compare_types: &TypeComparer,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        if source == target {
            return true;
        }
        let before = self.strict_check.run.take_scoped();
        let related = compare_types(self, source, target, false) != Ternary::FALSE;
        let run = &mut self.strict_check.run;
        if run
            .fired
            .as_ref()
            .is_none_or(|fired| fired.row != RELATION_DEPTH)
        {
            run.fired = None;
            run.reported_row = None;
        }
        run.merge_scoped(before, related);
        related
    }

    /// The variances by which the strict assignability, the relater `r`,
    /// relates two references to the generic type or alias `generic`
    /// (D-918): of a type the program declares, the
    /// variances the strict assignability itself measures
    /// ([`Checker::strict_variances`]), as the pin's measured by its own
    /// hold a method's parameters bivariant (O-23) and a callback's results
    /// under one (O-24); `None` otherwise (any other relation, a type the
    /// prelude declares, which keeps the pin's variances: row
    /// `array-invariance`, O-20, PRF-020), so the pin's apply.
    pub(crate) fn hook_variances(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        generic: Generic,
    ) -> Option<Variances> {
        if self.signature_hooks(r) != SignatureHooks::Assignable {
            return None;
        }
        let symbol = match generic {
            // (Arrays and tuples keep the pin's variances, as
            // `getVariances` gives them before any symbol: O-20's hook
            // relates a mutable one's elements back, D-933.)
            Generic::Reference(target) => {
                let data = self.ty(target);
                if target == self.global_array_type
                    || target == self.global_readonly_array_type
                    || data.object_flags.intersects(ObjectFlags::TUPLE)
                {
                    return None;
                }
                data.symbol
            }
            Generic::Alias(symbol) => symbol,
        };
        if symbol.is_nil() {
            return None;
        }
        // (Measured already: only a generic the program declares is, so the
        // declarations and type parameters need not be read again.)
        if let Some(measured) = self.strict_check.variances.get(&symbol) {
            let measured = measured.clone();
            return Some(self.measured_for(r, measured));
        }
        // (By position: the declarations are not copied per relation.)
        let count = self.sym(symbol).declarations.len();
        if (0..count).all(|index| {
            let declaration = self
                .sym(symbol)
                .declarations
                .get(index)
                .copied()
                .unwrap_or(Node::NIL);
            self.is_prelude_declaration(declaration)
        }) {
            // (A prelude alias's variances are the pin's measure, whose
            // relation has none of the member hooks: their runs relate
            // its references structurally, D-933.)
            return (matches!(generic, Generic::Alias(_)) && self.member_hooks_run(r))
                .then_some(Variances::Structural);
        }
        let type_parameters = match generic {
            Generic::Reference(target) => self
                .ty(target)
                .data
                .as_interface_type()?
                .type_parameters()
                .to_vec(),
            Generic::Alias(symbol) => self.type_alias_links.get(symbol).type_parameters.clone(),
        };
        // A measure relates the generic's members, resolving their types,
        // which the pin's relation by its own variances does not: while a
        // resolution is in progress, it may re-enter one (a class's property
        // whose initializer the relation reaches, TypeScript's #52813) and
        // change the pin's types. The run is undecided, and its site checked
        // again when the source file's check ends (D-907), as O-26's
        // emptiness is.
        if self.resolving_outside_a_deciding_check() {
            self.strict_check.run.undecided = true;
            self.strict_check.run.abandoned = true;
            return Some(Variances::Measured(MeasuredVariances {
                variances: SharedList::default(),
                row: None,
            }));
        }
        Some(match self.strict_variances(symbol, &type_parameters) {
            Some(variances) => self.measured_for(r, variances),
            // (A marker relation a hook could not decide: a measure begun
            // inside a relation back, whose members no resolution has
            // reached (I-788). The run is undecided, as above, and its site
            // checked again when the source file's check ends, where no
            // such hook is.)
            None => {
                self.abandon_undecided();
                Variances::Measured(MeasuredVariances {
                    variances: SharedList::default(),
                    row: None,
                })
            }
        })
    }

    /// The variances `measured` (with every hook) as a relation of the
    /// relater `r` takes them: where it runs no member or container hook
    /// (a `satisfies`, a widening site, a cast's proof, a redeclared
    /// member), or does not relate every place back ([`RunOf::Reading`],
    /// [`RunOf::ReadingMembers`]), and a hook made them stricter than the
    /// pin's, the references are related by their members, as the relater's
    /// hooks relate them.
    fn measured_for(&self, r: &Rc<RefCell<Relater>>, measured: MeasuredVariances) -> Variances {
        let holds_all = self.strict_check.places_held == PlacesHeld::All;
        if measured.row.is_some() && (!self.member_hooks_run(r) || !holds_all) {
            Variances::Structural
        } else {
            Variances::Measured(measured)
        }
    }

    /// The variance of each of `type_parameters` of the generic type or
    /// alias `symbol`, as the pin's `getVariancesWorker` measures them
    /// with marker types but by the strict assignability (and with no
    /// variance annotation taken on trust: `out T` of a method's parameter
    /// is measured), kept for the program; empty where it is met again
    /// while measured (circular: the pin's `Maybe` for the reference, as
    /// for its own); `None` where a hook could not decide a marker's
    /// relation (a resolution in progress), measured again when met again.
    fn strict_variances(
        &mut self,
        symbol: SymbolId,
        type_parameters: &[TypeId],
    ) -> Option<MeasuredVariances> {
        if let Some(measured) = self.strict_check.variances.get(&symbol) {
            return Some(measured.clone());
        }
        if self.strict_check.variance_stack.contains(&symbol) {
            return Some(MeasuredVariances {
                variances: SharedList::default(),
                row: None,
            });
        }
        // As the pin's measure (`getVariancesWorker`): the outermost one
        // sees as circular only the resolutions it starts, not one in
        // progress around it (a class's property whose initializer the
        // relation reaches, TypeScript's #52813).
        let saved_resolution_start = self.resolution_start;
        let outermost =
            self.variance_stack.is_empty() && self.strict_check.variance_stack.is_empty();
        if outermost {
            self.resolution_start = i32::try_from(self.type_resolutions.len()).unwrap_or(i32::MAX);
        }
        self.strict_check.variance_stack.push(symbol);
        // (The measure is the program's, kept for every run: its marker
        // relations run as no site's, every hook on and no value held.)
        let saved_site = self.enter_no_site();
        self.strict_check.names_casts = true;
        let saved_reliability = self.reliability_flags;
        let mut variances = Vec::with_capacity(type_parameters.len());
        let mut row = None;
        let mut decided = true;
        for &type_parameter in type_parameters {
            self.reliability_flags = RelationComparisonResult::NONE;
            let marker_super = self.marker_super_type;
            let marker_sub = self.marker_sub_type;
            let with_super = self.create_marker_type(symbol, type_parameter, marker_super);
            let with_sub = self.create_marker_type(symbol, type_parameter, marker_sub);
            let (Some(covariant), Some(contravariant)) = (
                self.marker_assignable(with_sub, with_super, &mut row),
                self.marker_assignable(with_super, with_sub, &mut row),
            ) else {
                decided = false;
                break;
            };
            let mut variance = VarianceFlags::default();
            if covariant {
                variance |= VarianceFlags::COVARIANT;
            }
            if contravariant {
                variance |= VarianceFlags::CONTRAVARIANT;
            }
            if variance == VarianceFlags::BIVARIANT {
                let marker_other = self.marker_other_type;
                let with_other = self.create_marker_type(symbol, type_parameter, marker_other);
                match self.marker_assignable(with_other, with_super, &mut row) {
                    Some(true) => variance = VarianceFlags::INDEPENDENT,
                    Some(false) => {}
                    None => {
                        decided = false;
                        break;
                    }
                }
            }
            if self
                .reliability_flags
                .intersects(RelationComparisonResult::REPORTS_UNMEASURABLE)
            {
                variance |= VarianceFlags::UNMEASURABLE;
            }
            if self
                .reliability_flags
                .intersects(RelationComparisonResult::REPORTS_UNRELIABLE)
            {
                variance |= VarianceFlags::UNRELIABLE;
            }
            variances.push(variance);
        }
        self.reliability_flags = saved_reliability;
        self.leave_no_site(saved_site);
        self.strict_check.variance_stack.pop();
        if outermost {
            self.resolution_start = saved_resolution_start;
        }
        if !decided {
            return None;
        }
        let measured = MeasuredVariances {
            variances: variances.into(),
            row,
        };
        self.strict_check.variances.insert(symbol, measured.clone());
        Some(measured)
    }

    /// A relation of no site's begins (a variance measure's,
    /// [`Checker::strict_variances`]): no value is held, aliased or
    /// flowing, no literal written, and every hook runs. The site's state,
    /// to give back to [`Checker::leave_no_site`].
    pub(super) fn enter_no_site(&mut self) -> SavedSite {
        let check = &mut self.strict_check;
        SavedSite {
            aliased: std::mem::take(&mut check.aliased),
            flowing: std::mem::take(&mut check.flowing),
            below: std::mem::take(&mut check.below),
            unhooked: std::mem::take(&mut check.unhooked),
            pin_signatures: std::mem::take(&mut check.pin_signatures),
            in_fresh_instance: std::mem::take(&mut check.in_fresh_instance),
            trusts_guards: std::mem::take(&mut check.trusts_guards),
            names_casts: std::mem::take(&mut check.names_casts),
            held_source: check.held_source.take(),
            sure: check.sure.take(),
            known_function: check.known_function.take(),
            written: std::mem::take(&mut check.written),
            empty_arrays: std::mem::take(&mut check.empty_arrays),
        }
    }

    /// After [`Checker::enter_no_site`].
    pub(super) fn leave_no_site(&mut self, saved: SavedSite) {
        let check = &mut self.strict_check;
        check.aliased = saved.aliased;
        check.flowing = saved.flowing;
        check.below = saved.below;
        check.unhooked = saved.unhooked;
        check.pin_signatures = saved.pin_signatures;
        check.in_fresh_instance = saved.in_fresh_instance;
        check.trusts_guards = saved.trusts_guards;
        check.names_casts = saved.names_casts;
        check.held_source = saved.held_source;
        check.sure = saved.sure;
        check.known_function = saved.known_function;
        check.written = saved.written;
        check.empty_arrays = saved.empty_arrays;
    }

    /// Whether the strict check measures a generic type's variances
    /// ([`Checker::strict_variances`]), in which an unreliable variance
    /// propagates as in the pin's measure.
    pub(crate) fn in_strict_variance_measure(&self) -> bool {
        !self.strict_check.variance_stack.is_empty()
    }

    /// The strict assignability of the marker type `source` to `target`
    /// ([`Checker::strict_variances`]), unreported; where it fails, the row
    /// of the hook that failed it kept in `row` if none is; `None` where a
    /// hook could not decide it.
    /// (With every hook, in a cast's proof too: the program's variances are
    /// one measure, kept for every run.)
    fn marker_assignable(
        &mut self,
        source: TypeId,
        target: TypeId,
        row: &mut Option<&'static str>,
    ) -> Option<bool> {
        let run = self.run_strict(
            source,
            target,
            RelationKind::Assignable,
            RunOf::Plain,
            None,
            None,
            None,
        );
        if run.undecided {
            return None;
        }
        if !run.related
            && row.is_none()
            && let Some(fired) = run.fired
        {
            *row = Some(fired.row);
        }
        Some(run.related)
    }

    /// Two references to a generic type the program declares failed by
    /// the variances the strict assignability measured (`source` at
    /// `target`): the row whose hook made them stricter than the pin's
    /// (`row`) fires, as a hook does in the relation it fails.
    pub(crate) fn note_variances_failed(
        &mut self,
        row: Option<&'static str>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) {
        if let Some(row) = row {
            // (The variance is the cause, not a hook a type argument's
            // relation met under it: a writable member's invariance fails
            // a type argument by another row's hook, D-933; the depth's
            // failure holds only as deep as it was met.)
            let run = &mut self.strict_check.run;
            if run
                .fired
                .as_ref()
                .is_some_and(|fired| fired.row != RELATION_DEPTH)
            {
                run.fired = None;
                run.reported_row = None;
            }
            self.fire(
                row,
                diag::Type_0_is_not_assignable_to_type_1,
                FiredArgs::Types(source, target),
                report_errors,
            );
        }
    }

    /// I-791: where the signature `signature`'s rest parameter is of a
    /// type parameter whose base constraint is a tuple (`<T extends
    /// [number, string]>(...args: T)`), the count of the parameters before
    /// it and that tuple; `None` otherwise.
    fn tuple_constrained_rest(&mut self, signature: SignatureId) -> Option<(i32, TypeId)> {
        if !self.signature_has_rest_parameter(signature) {
            return None;
        }
        let parameters = &self.sig(signature).parameters;
        let fixed = i32::try_from(parameters.len().checked_sub(1)?).ok()?;
        let rest = *parameters.last()?;
        let rest_type = self.get_type_of_symbol(rest);
        if !self
            .ty(rest_type)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return None;
        }
        let constraint = self.get_base_constraint_of_type(rest_type);
        (constraint.is_some() && self.is_tuple_type(constraint)).then_some((fixed, constraint))
    }

    /// The generic signature `signature` erases (`getErasedSignature`),
    /// or `signature` where it is no erasure.
    fn unerased_signature(&mut self, signature: SignatureId) -> SignatureId {
        let target = self.sig(signature).target;
        // (A target of no type parameter is its own erasure, never
        // `signature`.)
        if target.is_some() && self.get_erased_signature(target) == signature {
            target
        } else {
            signature
        }
    }

    /// Row `cast-call-missing-argument` (O-172, D-907): in a cast's strict
    /// comparability, whether the signatures `source` and `target` (one
    /// the value's, the other the cast's, by the orientation) let a call
    /// through the cast leave out an argument the value's signature
    /// requires, of a type that holds no `undefined`: a required parameter
    /// at a position where the cast's signature is optional or a rest; and
    /// row `cast-call-absent-argument` (O-189, D-935): one at a position
    /// past the cast's parameters (`(C.n as () => number)()`), which the
    /// pin's comparability takes as a target of fewer parameters. The
    /// first such position names the row. The reason, the pin's message of
    /// an arity, where it does.
    pub(crate) fn hook_cast_call_missing_argument(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        report_errors: bool,
    ) -> Option<(&'static Message, Vec<String>)> {
        let (value, view) = match self.strict_check.cast_value? {
            CastValue::Source => (source, target),
            CastValue::Target => (target, source),
        };
        // (A comparability compares erased signatures, a type parameter
        // `any`: the parameter's type is read where it is written, so a
        // `T` that a call may instantiate with `number` holds no
        // `undefined`.)
        let written = self.unerased_signature(value);
        // (A rest of a type parameter constrained by a tuple requires the
        // tuple's required elements, as a call checks them: I-791.)
        let constrained = self.tuple_constrained_rest(written);
        let required = match constrained {
            Some((fixed, tuple)) => self
                .get_min_argument_count(value)
                .max(fixed.saturating_add(tuple_required_count(self, tuple))),
            None => self.get_min_argument_count(value),
        };
        let passed = self.get_min_argument_count(view);
        // The cast's positions: its own optional ones and its rest's are
        // O-172's; a position past the cast's parameters, which a call
        // through it never passes, is O-189's (D-935).
        let viewed = if self.has_effective_rest_parameter(view) {
            required
        } else {
            self.get_parameter_count(view).min(required)
        };
        let left_out = (passed.max(0)..required).find(|&position| {
            let parameter = match constrained {
                Some((fixed, tuple)) if position >= fixed => {
                    let index = usize::try_from(position.saturating_sub(fixed)).unwrap_or(0);
                    self.get_type_arguments(tuple)
                        .get(index)
                        .copied()
                        .unwrap_or(TypeId::NIL)
                }
                _ => self.try_get_type_at_position(written, position),
            };
            !holds_undefined(self, parameter)
        })?;
        let (row, message, args) = if left_out < viewed {
            (
                CAST_CALL_MISSING_ARGUMENT,
                diag::Target_signature_provides_too_few_arguments_Expected_0_or_more_but_got_1,
                args![required, passed],
            )
        } else {
            (
                CAST_CALL_ABSENT_ARGUMENT,
                diag::Target_signature_provides_too_few_arguments_Expected_0_or_more_but_got_1,
                args![required, self.get_parameter_count(view)],
            )
        };
        self.fire(row, message, FiredArgs::Texts(args.clone()), report_errors);
        Some((message, args))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A generic key's mark is its hash alone, so two marks of one hash give a pair
    /// of one run the answer of another (I-3425).
    #[test]
    fn no_two_orientation_marks_have_one_hash() {
        let marks = [
            OrientationMark::of_set(0),
            KNOWN_FUNCTION,
            VALUE_AT_SOURCE,
            VALUE_AT_TARGET,
            ALIASED_VALUE,
            FLOWING_VALUE,
            BELOW_ASSIGNMENT,
            UNHOOKED,
            PIN_SIGNATURES,
            IN_FRESH_INSTANCE,
            HELD_SOURCE,
            WROTE_EMPTY_ARRAY,
            NO_VALUE,
            TRUSTED_GUARDS,
            NAMED_CASTS,
        ];
        // The low half: a set's number changes the high one.
        let mut low: Vec<u64> = marks.iter().map(|mark| mark.hash & 0xffff_ffff).collect();
        low.sort_unstable();
        low.dedup();
        assert_eq!(low.len(), marks.len());
    }

    /// The marks that a run of one other may have besides have each a bit of its own
    /// in a plain key, which no set's number has.
    #[test]
    fn each_orientation_mark_has_its_own_state() {
        let alone = [
            KNOWN_FUNCTION,
            VALUE_AT_SOURCE,
            VALUE_AT_TARGET,
            ALIASED_VALUE,
            FLOWING_VALUE,
            BELOW_ASSIGNMENT,
            UNHOOKED,
            PIN_SIGNATURES,
            IN_FRESH_INSTANCE,
            HELD_SOURCE,
            WROTE_EMPTY_ARRAY,
            NO_VALUE,
        ];
        let mut met = OrientationMark::of_set(super::super::sure_functions::SETS - 1).state | 0b11;
        for mark in alone {
            assert_eq!(mark.state.count_ones(), 1);
            assert_eq!(met & mark.state, 0);
            met |= mark.state;
        }
    }
}
