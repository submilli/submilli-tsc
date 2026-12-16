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
//!   D-907), so the pin's choice and inference stand: its written type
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
//!   `issueMemberSpecificError` reports.
//!
//! A relation the strict relater starts afresh (a nested `isTypeRelatedTo`,
//! a variance) is the pin's. A strict failure no hook explains (the hooks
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
//! - [`Checker::hook_cast_call_missing_argument`]: row
//!   `cast-call-missing-argument` (O-172, D-907): in a cast's
//!   comparability, a signature of the value that requires a parameter, of
//!   a type that holds no `undefined`, where the cast's type has an
//!   optional or a rest parameter, which lets a call leave it out; it
//!   reads a generic signature's written parameters, and runs wherever the
//!   cast's comparability relates two signatures (a member's function, a
//!   callback's parameter).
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

use crate::diagnostics::Message;
use crate::prelude::*;

/// Row `nominal-enums` (O-31).
const NOMINAL_ENUMS: &str = "nominal-enums";
/// Row `empty-object-type` (O-26).
const EMPTY_OBJECT_TYPE: &str = "empty-object-type";
/// Row `relation-depth` (O-121).
const RELATION_DEPTH: &str = "relation-depth";
/// Row `cast-call-missing-argument` (O-172).
const CAST_CALL_MISSING_ARGUMENT: &str = "cast-call-missing-argument";

/// The mark of a key held in a cast's orientation
/// ([`Checker::oriented_key`]): a bit no intersection state has (they are
/// below 4) for a plain key, a change of its hash's high word for a
/// generic one.
#[derive(Clone, Copy)]
struct OrientationMark {
    state: u32,
    hash: u64,
}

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

/// Which relation a relater runs: the pin's, or the strict check's, whose
/// hooks may turn a relation false.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Strictness {
    #[default]
    Pin,
    Strict,
}

/// What the first hook that turned a strict relation false found: its row,
/// and the message that says why, with its arguments.
#[derive(Clone, Debug)]
pub(crate) struct Fired {
    row: &'static str,
    message: &'static Message,
    args: FiredArgs,
}

/// The arguments of a [`Fired`] message: two types, written out only
/// where the message is reported (a hook fires in unreported relations
/// too, and a type's text grows with its nesting), or texts.
#[derive(Clone, Debug)]
enum FiredArgs {
    Types(TypeId, TypeId),
    Texts(Vec<String>),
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

/// The strict check's state (D-906).
pub struct StrictCheck {
    /// The strict assignability's cache.
    assignable: Rc<RefCell<Relation>>,
    /// The strict comparability's cache: in a cast's check, a pair is held
    /// by a key of the cast's orientation ([`Checker::oriented_key`]), as
    /// the cast's hook answers by it, so a pair related one way is no
    /// answer for the other.
    comparable: Rc<RefCell<Relation>>,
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
    /// While a site deferred by an undecided relation is checked again
    /// (no resolution is in progress then): the hooks decide.
    deciding: bool,
    /// The sites whose relation a hook could not decide, to check again
    /// when the source file's check ends ([`Checker::check_deferred_sites`]).
    deferred: Vec<DeferredSite>,
    /// What made each pair the strict caches hold failed fail (D-907), so
    /// that a later run that meets the cached failure names its row
    /// without relating it again, or relates it again where the failure
    /// does not hold.
    failed_rows: FxHashMap<(StrictCache, RelationKey), FailedPair>,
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
struct StrictRun {
    related: bool,
    fired: Option<Fired>,
    reported_row: Option<&'static str>,
    undecided: bool,
}

/// What a site's strict check of a relation the pin's holds did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// The strict check relates it too (or reports nothing of it).
    Held,
    /// A hook turned it false: its error is reported.
    Reported,
    /// A hook could not decide it while a resolution was in progress.
    Undecided,
}

/// A hook could not decide a relation while a resolution was in progress.
#[derive(Clone, Copy, Debug)]
struct Undecided;

/// A site of the strict check whose relation a hook could not decide
/// while a resolution was in progress, checked again when the source
/// file's check ends (D-907).
#[derive(Debug)]
enum DeferredSite {
    /// A relation the pin's holds ([`Checker::strict_check_at`]).
    Related {
        source: TypeId,
        target: TypeId,
        kind: RelationKind,
        cast: Option<CastValue>,
        error_node: Node,
        head_message: Option<&'static Message>,
    },
    /// A call ([`Checker::strict_check_applicable`]).
    Call {
        node: Node,
        args: Vec<Node>,
        type_arguments: Vec<Node>,
        signature: SignatureId,
        pairs: Vec<ApplicablePair>,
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
}

impl Default for StrictCheck {
    fn default() -> Self {
        Self {
            assignable: Rc::new(RefCell::new(Relation::default())),
            comparable: Rc::new(RefCell::new(Relation::default())),
            run: RunState::default(),
            cast_value: None,
            cast_node: None,
            applicable: None,
            applicability_node: None,
            running: 0,
            deciding: false,
            deferred: Vec::new(),
            failed_rows: FxHashMap::default(),
        }
    }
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
    /// Whether `relation` is one of the strict check's (D-906).
    pub(crate) fn strictness_of(&self, relation: &Rc<RefCell<Relation>>) -> Strictness {
        if Rc::ptr_eq(relation, &self.strict_check.assignable)
            || Rc::ptr_eq(relation, &self.strict_check.comparable)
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
        if Rc::ptr_eq(relation, &self.strict_check.assignable) {
            Some(RelationKind::Assignable)
        } else if Rc::ptr_eq(relation, &self.strict_check.comparable) {
            Some(RelationKind::Comparable)
        } else {
            None
        }
    }

    /// The cache of a relater of `kind` and `strictness`: the pin's
    /// relation, or the strict check's of an assignability or a
    /// comparability.
    pub(crate) fn relater_relation(
        &self,
        kind: RelationKind,
        strictness: Strictness,
    ) -> &Rc<RefCell<Relation>> {
        match (strictness, kind) {
            (Strictness::Strict, RelationKind::Assignable) => &self.strict_check.assignable,
            (Strictness::Strict, RelationKind::Comparable) => &self.strict_check.comparable,
            _ => self.relation_of(kind),
        }
    }

    /// Records that a hook of `row` turned a strict relation false, by
    /// `message` of `args`, if no hook has since the check began; and,
    /// where the run reports the relation's failure (`reported`), its row,
    /// if no hook's has.
    fn fire(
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
        match &fired.args {
            FiredArgs::Types(source, target) => {
                let source_text = self.type_to_string_exported(*source);
                let target_text = self.type_to_string_exported(*target);
                args![source_text, target_text]
            }
            FiredArgs::Texts(texts) => texts.clone(),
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
    /// nor outside a cast (D-907 (28)).
    pub(crate) fn oriented_key(&self, strictness: Strictness, key: RelationKey) -> RelationKey {
        let mark = match (strictness, self.strict_check.cast_value) {
            (Strictness::Strict, Some(CastValue::Source)) => VALUE_AT_SOURCE,
            (Strictness::Strict, Some(CastValue::Target)) => VALUE_AT_TARGET,
            _ => return key,
        };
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

    /// Runs the strict check of `kind` from `source` to `target`, with
    /// `cast` as the cast's orientation (none outside a cast), reporting
    /// into `output` at `error_node` (none: unreported): whether it
    /// relates, the first hook that fired, and whether a hook was
    /// undecided.
    fn run_strict(
        &mut self,
        source: TypeId,
        target: TypeId,
        kind: RelationKind,
        cast: Option<CastValue>,
        error_node: Option<Node>,
        head_message: Option<&'static Message>,
        output: Option<&mut Vec<Diagnostic>>,
    ) -> StrictRun {
        let saved_run = std::mem::take(&mut self.strict_check.run);
        let saved_cast = std::mem::replace(&mut self.strict_check.cast_value, cast);
        let relation = self.relater_relation(kind, Strictness::Strict).clone();
        self.strict_check.running = self.strict_check.running.saturating_add(1);
        let related = self.check_type_related_to_hooked(
            source,
            target,
            &relation,
            // (The pin's relation takes a nil node as unreported.)
            error_node.unwrap_or(Node::NIL),
            head_message,
            output,
        );
        self.strict_check.running = self.strict_check.running.saturating_sub(1);
        self.strict_check.cast_value = saved_cast;
        let run = std::mem::replace(&mut self.strict_check.run, saved_run);
        StrictRun {
            related,
            fired: run.fired,
            reported_row: run.reported_row,
            undecided: !related && run.undecided,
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
            && let Some(cache) = Self::strict_cache(kind)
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
        let Some(cache) = Self::strict_cache(kind) else {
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
        let Some(cache) = Self::strict_cache(kind) else {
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
    fn strict_cache(kind: RelationKind) -> Option<StrictCache> {
        match kind {
            RelationKind::Assignable => Some(StrictCache::Assignable),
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
        self.strict_assignable(source, target).unwrap_or(true)
    }

    /// The strict check's assignability of `source` to `target`, unreported;
    /// `None` where a hook could not decide it.
    fn strict_assignable(&mut self, source: TypeId, target: TypeId) -> Option<bool> {
        let run = self.run_strict(
            source,
            target,
            RelationKind::Assignable,
            None,
            None,
            None,
            None,
        );
        (!run.undecided).then_some(run.related)
    }

    /// The sites a hook could not decide while a resolution was in
    /// progress (D-907), checked again as the source file's check ends:
    /// none is in progress then, and the hooks decide. Reported into the
    /// checker's diagnostics (a caller's `output` is gone by then).
    pub(crate) fn check_deferred_sites(&mut self) {
        let saved = std::mem::replace(&mut self.strict_check.deciding, true);
        // (A deciding check defers nothing.)
        for site in std::mem::take(&mut self.strict_check.deferred) {
            match site {
                DeferredSite::Related {
                    source,
                    target,
                    kind,
                    cast,
                    error_node,
                    head_message,
                } => {
                    self.strict_check_at(
                        source,
                        target,
                        kind,
                        cast,
                        error_node,
                        head_message,
                        None,
                    );
                }
                DeferredSite::Call {
                    node,
                    args,
                    type_arguments,
                    signature,
                    pairs,
                } => {
                    self.strict_check_applicable(node, &args, &type_arguments, signature, &pairs);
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
                            None,
                            side.error_node,
                            Some(side.head_message),
                            None,
                        );
                    }
                }
            }
        }
        self.strict_check.deciding = saved;
    }

    /// Site (1) of the strict check (D-906): `source` is related to
    /// `target` by the pin's `relation`, reported at `error_node`. In
    /// `submilli` mode, an assignability or a comparability is checked
    /// again by the strict check, and its error, where a hook turned it
    /// false, is reported as the pin reports (into `output`, else the
    /// checker's diagnostics), naming the hook's row. The pin's answer
    /// stands: the caller goes on as the pin does. Where a hook is
    /// undecided, the check is deferred to the source file's end.
    pub(crate) fn strict_check_related(
        &mut self,
        source: TypeId,
        target: TypeId,
        relation: &Rc<RefCell<Relation>>,
        error_node: Node,
        head_message: Option<&'static Message>,
        output: Option<&mut Vec<Diagnostic>>,
    ) {
        if self.compiler_options.submilli_scope().is_none()
            || error_node.is_nil()
            || Some(error_node) == self.strict_check.applicability_node
            || self.strictness_of(relation) == Strictness::Strict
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
        let outcome =
            self.strict_check_at(source, target, kind, cast, error_node, head_message, output);
        if outcome == Outcome::Undecided {
            self.strict_check.deferred.push(DeferredSite::Related {
                source,
                target,
                kind,
                cast,
                error_node,
                head_message,
            });
        }
    }

    /// The strict check of `kind`, oriented as a cast's by `cast`, of a
    /// relation from `source` to `target` that the pin's holds, reported
    /// at `error_node` by `head_message`, into `output` (else the checker's
    /// diagnostics), where a hook turned it false.
    fn strict_check_at(
        &mut self,
        source: TypeId,
        target: TypeId,
        kind: RelationKind,
        cast: Option<CastValue>,
        error_node: Node,
        head_message: Option<&'static Message>,
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        // Unreported first, as most hold: a reported run writes out the
        // types of each level it fails at.
        let run = self.run_strict(source, target, kind, cast, None, None, None);
        if run.related {
            return Outcome::Held;
        }
        if run.undecided {
            return Outcome::Undecided;
        }
        // (A failure the strict caches held names the hook that caused it,
        // `note_cached_failure`.)
        let Some(fired) = run.fired else {
            return Outcome::Held;
        };
        if fired.row == RELATION_DEPTH {
            // A reported run would elaborate a link per level of the
            // relation, each with the types of its level: the error is its
            // head and the depth's reason.
            let head = head_message.unwrap_or(if kind == RelationKind::Comparable {
                diag::Type_0_is_not_comparable_to_type_1
            } else {
                diag::Type_0_is_not_assignable_to_type_1
            });
            let source_text = self.type_to_string_exported(source);
            let target_text = self.type_to_string_exported(target);
            let chain = ErrorChain {
                next: Some(Rc::new(ErrorChain {
                    next: None,
                    message: fired.message,
                    args: self.fired_args(&fired),
                })),
                message: head,
                args: args![source_text, target_text],
            };
            let reported =
                create_diagnostic_chain_from_error_chain(self.ast, Some(&chain), error_node, &[]);
            self.report_strict(reported.into_iter().collect(), fired.row, output);
            return Outcome::Reported;
        }
        // (A reported run relates again each pair whose failure the caches
        // hold, so its hooks fire again; the row is of the first that fired
        // on the path its error elaborates, else the unreported run's.)
        let mut reported = Vec::new();
        let run_reported = self.run_strict(
            source,
            target,
            kind,
            cast,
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
        let row = run_reported.reported_row.unwrap_or(fired.row);
        self.report_strict(reported, row, output);
        Outcome::Reported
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
        let run = self.run_strict(
            type_with_this,
            base_with_this,
            RelationKind::Assignable,
            None,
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
                None,
                or_else_node(member.name(self.ast), member),
                None,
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
                None,
                or_else_node(node.name(self.ast), node),
                Some(broad_diag),
                None,
            );
        }
        for diagnostic in member_errors {
            self.add_diagnostic(diagnostic);
        }
        Outcome::Reported
    }

    /// Reports each of `reported`, the strict check's errors, naming `row`,
    /// into `output`, else the checker's diagnostics.
    fn report_strict(
        &mut self,
        reported: Vec<Diagnostic>,
        row: &'static str,
        mut output: Option<&mut Vec<Diagnostic>>,
    ) {
        for mut diagnostic in reported {
            diagnostic.submilli_rule = Some(row);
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
        if self.compiler_options.submilli_scope().is_none() || signature.is_nil() {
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
        let generic = self.sig(signature).target;
        let mapper = self.sig(signature).mapper;
        let mut at = signature;
        if generic.is_some() && mapper.is_some() {
            if !type_arguments.is_empty() {
                let outcome = self.strict_check_type_arguments(generic, mapper, type_arguments);
                if outcome != Outcome::Held {
                    return outcome;
                }
            } else {
                match self.strict_inferred_instance(generic, mapper) {
                    Err(Undecided) => return Outcome::Undecided,
                    Ok(Some(instance)) => at = instance,
                    Ok(None) => {}
                }
            }
        }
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
            if target.is_nil() {
                continue;
            }
            // Unreported first: the error node (a synthetic expression of a
            // rest's arguments) is made only for a relation that fails.
            let run = self.run_strict(
                pair.source,
                target,
                RelationKind::Assignable,
                None,
                None,
                None,
                None,
            );
            if run.related {
                continue;
            }
            if run.undecided {
                return Outcome::Undecided;
            }
            let error_node = self.pair_error_node(node, args, pair);
            if Some(error_node) == self.strict_check.applicability_node {
                continue;
            }
            let outcome = self.strict_check_at(
                pair.source,
                target,
                RelationKind::Assignable,
                None,
                error_node,
                Some(pair.head),
                None,
            );
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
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
    /// `mapper`) of the generic signature `generic`, each related to its
    /// constraint by the strict check, reported at it as the pin's
    /// `checkTypeArguments` reports (TS2344), up to the first that
    /// reports or is undecided.
    fn strict_check_type_arguments(
        &mut self,
        generic: SignatureId,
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
            let outcome = self.strict_check_at(
                type_argument,
                target,
                RelationKind::Assignable,
                None,
                written,
                Some(diag::Type_0_does_not_satisfy_the_constraint_1),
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
    /// inferred) and report a circularity the pin does not (D-907).
    fn is_related_by_the_pin_already(&mut self, source: TypeId, target: TypeId) -> bool {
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
    /// a hook is.
    fn strict_inferred_instance(
        &mut self,
        generic: SignatureId,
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
                        .strict_assignable(type_argument, target)
                        .ok_or(Undecided)?;
                    if !holds {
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
        if self.compiler_options.submilli_scope().is_none() {
            return;
        }
        // (No hook of a comparability is undecided: the undecided one,
        // O-26's, is an assignability's.)
        let first = self.run_strict(
            target_type,
            widened_type,
            RelationKind::Comparable,
            Some(CastValue::Target),
            None,
            None,
            None,
        );
        if first.related {
            return;
        }
        let second = self.run_strict(
            expr_type,
            target_type,
            RelationKind::Comparable,
            Some(CastValue::Source),
            None,
            None,
            None,
        );
        if second.related {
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
                Some(CastValue::Source),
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
            next: Some(Rc::new(ErrorChain {
                next: None,
                message: fired.message,
                args: self.fired_args(&fired),
            })),
            message: head,
            args: args![expr_text, target_text],
        };
        if let Some(diagnostic) =
            create_diagnostic_chain_from_error_chain(self.ast, Some(&chain), node, &[])
        {
            self.report_strict(vec![diagnostic], fired.row, None);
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
    /// which holds no primitive (D-907).
    pub(crate) fn hook_simple_relation(
        &mut self,
        strictness: Strictness,
        kind: RelationKind,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> bool {
        if strictness != Strictness::Strict || kind != RelationKind::Assignable {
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
            && !self
                .ty(source)
                .object_flags
                .intersects(ObjectFlags::FRESH_LITERAL)
        {
            // The pin's simple relation resolves no member. While a
            // resolution is in progress, resolving the source's members
            // may re-enter it (a class's base expression that relates the
            // class), which would change the pin's types: the relation is
            // undecided, and its site checked again when the source file's
            // check ends (D-907).
            if self.emptiness_is_undecided(source) {
                self.strict_check.run.undecided = true;
                self.strict_check.run.abandoned = true;
                return true;
            }
            if !self.is_empty_object_type(source) {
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

    /// Whether the emptiness of the object type `source` (O-26) would
    /// resolve its members while a resolution of types or members is in
    /// progress, outside a deferred site's check.
    fn emptiness_is_undecided(&self, source: TypeId) -> bool {
        !self.strict_check.deciding
            && (!self.type_resolutions.is_empty() || !self.members_resolving.is_empty())
            && !self
                .ty(source)
                .object_flags
                .intersects(ObjectFlags::MEMBERS_RESOLVED)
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
    /// at a position where the cast's signature is optional or a rest. The
    /// reason, the pin's message of an arity, where it does.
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
        let required = self.get_min_argument_count(value);
        let passed = self.get_min_argument_count(view);
        // The cast's positions the value's required ones meet: its own
        // optional ones and its rest's. (A position the cast's type does
        // not have is row `cast-call-absent-argument`'s, `Proposed`, D-907.)
        let positions = if self.has_effective_rest_parameter(view) {
            required
        } else {
            self.get_parameter_count(view).min(required)
        };
        // (A comparability compares erased signatures, a type parameter
        // `any`: the parameter's type is read where it is written, so a
        // `T` that a call may instantiate with `number` holds no
        // `undefined`.)
        let written = self.unerased_signature(value);
        let left_out = (passed.max(0)..positions).any(|position| {
            let parameter = self.try_get_type_at_position(written, position);
            !holds_undefined(self, parameter)
        });
        if !left_out {
            return None;
        }
        let args = args![required, passed];
        self.fire(
            CAST_CALL_MISSING_ARGUMENT,
            diag::Target_signature_provides_too_few_arguments_Expected_0_or_more_but_got_1,
            FiredArgs::Texts(args.clone()),
            report_errors,
        );
        Some((
            diag::Target_signature_provides_too_few_arguments_Expected_0_or_more_but_got_1,
            args,
        ))
    }
}
