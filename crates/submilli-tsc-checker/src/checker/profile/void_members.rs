//! A value typed `void`, or a union with it, tested for `undefined` or by
//! truth (PRF-052), in `submilli` mode, row `void-member-narrowing`
//! (O-254): a function that returns a value may stand for one of the
//! result `void`, so a value typed `void` may be any, where TypeScript's
//! tests take it for `undefined`.
//!
//! - `hook_void_facts`: `void` passes a test for not `undefined`, for
//!   neither `null` nor `undefined`, and for truthy, as it passes the
//!   opposite ones at the pin. So `v !== undefined`, `v ?? d`, `v?.x`, `v!`,
//!   `if (v)`, `v || d` and a default (`{ a = d }`) leave `void` in the type.
//! - `hook_void_kept`: such a test leaves the member `void` itself, where
//!   the pin's code for a type that may be `undefined` would make it
//!   `void & {}`, and an intersection with it (`void & P`, of a guard).
//!
//! - `hook_void_left_out` and `hook_for_in_object`: where TypeScript asks
//!   the same facts and nothing is tested, `void` leaves the type as at the
//!   pin: a spread (`{ ...f() }`) and an object's rest, a `for…in`'s object,
//!   a contextual type, a callback's, an optional property's.
//!
//! And a test that an object may pass, row `void-object-test` (O-586;
//! PRF-159, D-1516):
//!
//! - `hook_void_of_type_name`: `typeof v === "object"` and `"function"` leave
//!   `void` too, and so does a primitive's name where no other member of the
//!   type passes it (TypeScript leaves `never`). Where one does (`string |
//!   void` at `"string"`) the test is TypeScript's: the value is a string.
//! - `hook_beside_void`: `"a" in v` leaves it.
//!
//! And a test by `typeof` for the name of a primitive type of which the value
//! had literal types alone, beside `void`, row `void-value-test` (O-661;
//! PRF-229, D-1545): the `"bad"` that a function returned in the place of
//! `void` is a `string` too, so `"ok" | void` is left as `string`, not `"ok"`.
//!
//! - `hook_void_value_test`: what such a test leaves, an end of the walk.
//! - `hook_past_void_test`, `hook_joined_void_tests`, `hook_loop_void_tests`:
//!   that is wider than what the value had, so where `void` is there still or
//!   again (the outcome of `typeof v === "string" || c`, a join of the flow, a
//!   loop) the reference is of the type that TypeScript's tests leave: with
//!   `void` beside them the literal types say no less, and past the `if` the
//!   value is of the type it had (D-1546). The walk carries both types to
//!   there ([`VoidTests`]), and does a test again only where they differ.
//!
//! What it does not own: the ways a union with `void` comes to a variable's
//! written type (row `void-position`, a rule of the layer).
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

use super::WalkKind;
use super::finished_loops::LoopAnalysis;
use super::walk_ends::EndKind;
use crate::prelude::*;

/// The types that the reference of a walk has by TypeScript's tests, beside
/// those of row `void-value-test` (O-661): each step of the walk leaves both to
/// the step that asked for it, and a join that `void` comes to takes the first.
#[derive(Clone, Debug, Default)]
pub struct VoidTests {
    /// What the steps that the running ones asked for found, the last ones the
    /// innermost's.
    ways: Vec<Way>,
    /// Where those of the innermost running step start.
    start: usize,
    /// What the innermost running step finds by TypeScript's tests, where it is
    /// another type than its own; else nil.
    pub(crate) other: TypeId,
    /// The type that the next step is asked for again, by TypeScript's tests.
    given: Option<FlowType>,
    /// Whether a test narrows by TypeScript's rule: it is done again.
    as_typescript: bool,
    /// Whether the last test left a primitive type.
    widened: bool,
}

/// What one step found.
#[derive(Clone, Copy, Debug)]
struct Way {
    own: FlowType,
    by_typescript: TypeId,
}

impl Way {
    fn is_typescripts(&self) -> bool {
        self.own.t == self.by_typescript
    }
}

impl VoidTests {
    /// The type of the step that is asked for now, where it is known: a test
    /// that is done again asks for the one before it.
    #[inline]
    pub(crate) fn given(&mut self) -> Option<FlowType> {
        self.given.take()
    }

    /// A step starts; gives where the ways of the one around it start.
    #[inline]
    pub(crate) fn enter(&mut self) -> usize {
        self.other = TypeId::NIL;
        std::mem::replace(&mut self.start, self.ways.len())
    }

    /// The step has found `own`, and is a way of the one around it, whose ways
    /// start at `around`.
    #[inline]
    pub(crate) fn leave(&mut self, around: usize, own: FlowType) {
        self.ways.truncate(self.start);
        self.start = around;
        let other = std::mem::replace(&mut self.other, TypeId::NIL);
        let by_typescript = if other.is_nil() { own.t } else { other };
        self.ways.push(Way { own, by_typescript });
    }

    /// The last way is none into the join, as it has a type that none of the
    /// join's `types` is.
    pub(crate) fn leave_out_way(&mut self, types: &[TypeId]) {
        let way = self.ways().last();
        if way.is_some_and(|way| !types.contains(&way.own.t)) {
            self.ways.pop();
        }
    }

    /// The ways of the innermost running step.
    fn ways(&self) -> &[Way] {
        self.ways.get(self.start..).unwrap_or(&[])
    }
}

impl<'a> Checker<'a> {
    /// The facts of the type `void`: the pin's, and in `submilli` mode those
    /// of a value that is not `undefined` too.
    pub(crate) fn hook_void_facts(&self) -> TypeFacts {
        if self.compiler_options.submilli_scope().is_none() {
            return TypeFacts::VOID_FACTS;
        }
        TypeFacts::VOID_FACTS
            | TypeFacts::NE_UNDEFINED
            | TypeFacts::NE_UNDEFINED_OR_NULL
            | TypeFacts::TRUTHY
    }

    /// The type `t` as TypeScript reads it for the value that is there,
    /// where no test is of it (a spread, a contextual type, a callback's
    /// type): in `submilli` mode without `void`, which `hook_void_facts`
    /// would leave in it.
    pub(crate) fn hook_void_left_out(&mut self, t: TypeId) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() {
            return t;
        }
        self.remove_type(t, self.void_type)
    }

    /// The object of a `for…in`, a `t`: the same where TypeScript takes the
    /// value that is there of it (`getNonNullableTypeIfNeeded`).
    pub(crate) fn hook_for_in_object(&mut self, t: TypeId) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() || !self.is_nullable_type(t) {
            return t;
        }
        self.hook_void_left_out(t)
    }

    /// The type `t` holds where a test for `facts` passes
    /// (`get_adjusted_type_with_facts`), where `t` is `void` or a union with
    /// it: `void` itself if it passes, beside what the test makes of the
    /// others; `None` for any other type, and in `pin` mode. So too of an
    /// intersection with `void`, which a guard leaves (`void & P`): the pin's
    /// code would make it another type at each test (`NonNullable<void & P>`,
    /// then that of this one), and the types of a loop would grow without end.
    pub(crate) fn hook_void_kept(&mut self, t: TypeId, facts: TypeFacts) -> Option<TypeId> {
        if self.compiler_options.submilli_scope().is_none() {
            return None;
        }
        let voids = self.voids_of(t);
        if voids.is_empty() {
            return None;
        }
        let mut kept: Vec<TypeId> = Vec::with_capacity(voids.len().saturating_add(1));
        for &void in &voids {
            if self.has_type_facts(void, facts) {
                kept.push(void);
            }
        }
        let rest = if voids == [self.void_type] {
            self.remove_type(t, self.void_type)
        } else {
            self.filter_type(t, &mut |checker: &mut Checker, member: TypeId| {
                !checker.is_a_void(member)
            })
        };
        let narrowed = self.get_adjusted_type_with_facts(rest, facts);
        if narrowed == rest && kept.len() == voids.len() {
            return Some(t);
        }
        kept.push(narrowed);
        Some(self.get_union_type(&kept))
    }

    /// The members of `t`, or `t` itself, that are `void` or an intersection
    /// with it.
    fn voids_of(&self, t: TypeId) -> Vec<TypeId> {
        let read = self.ty(t);
        if !read.flags.intersects(TypeFlags::UNION) {
            return self.is_a_void(t).then_some(t).into_iter().collect();
        }
        let members = read.types();
        if read
            .object_flags
            .intersects(ObjectFlags::CONTAINS_INTERSECTIONS)
        {
            let voids = members.iter().copied();
            return voids.filter(|&member| self.is_a_void(member)).collect();
        }
        // (No scan of a large union: its members are in order.)
        let has_void = self.contains_type(members, self.void_type);
        has_void.then_some(self.void_type).into_iter().collect()
    }

    /// Whether `t` is `void` or an intersection with it.
    fn is_a_void(&self, t: TypeId) -> bool {
        let read = self.ty(t);
        read.flags.intersects(TypeFlags::VOID)
            || read.flags.intersects(TypeFlags::INTERSECTION)
                && read.types().contains(&self.void_type)
    }

    /// What `typeof v === type_name` leaves of a `t` that is `void` or a union
    /// with it: what it leaves of the others, and `void` unless the value is
    /// one of theirs; `None` for any other type, for the name `undefined`,
    /// whose test TypeScript has right, and in `pin` mode.
    pub(crate) fn hook_void_of_type_name(&mut self, t: TypeId, type_name: &str) -> Option<TypeId> {
        if type_name == "undefined" {
            return None;
        }
        let rest = self.hook_beside_void(t)?;
        let void = self.void_type;
        let narrowed = self.narrow_type_by_type_name(rest, type_name);
        let may_be_an_object = matches!(type_name, "object" | "function");
        if !may_be_an_object && !self.ty(narrowed).flags.intersects(TypeFlags::NEVER) {
            return Some(narrowed);
        }
        Some(self.get_union_type(&[narrowed, void]))
    }

    /// The rest of a `t` that is `void` or a union with it, which a test by
    /// `in` narrows alone, as it leaves `void` in either branch; `None` for
    /// any other type, and in `pin` mode.
    pub(crate) fn hook_beside_void(&mut self, t: TypeId) -> Option<TypeId> {
        if self.compiler_options.submilli_scope().is_none() {
            return None;
        }
        let rest = self.remove_type(t, self.void_type);
        (rest != t).then_some(rest)
    }

    /// Row `void-value-test` (O-661): what a test of the reference of `f` by
    /// the `typeof` `at` leaves, where it was of the type `before` and
    /// TypeScript leaves `tested`. Where the test takes `void` away, each
    /// primitive type of which `tested` has literal types alone is there in
    /// their place: an end of the walk. An `enum`'s member, a template literal
    /// type, a brand and a type parameter stay as they are, and the literal
    /// types beside one, as in TypeScript (O-685, dropped, D-1746).
    #[inline(never)]
    pub(crate) fn hook_void_value_test(
        &mut self,
        f: &mut FlowState<'a>,
        at: Node,
        before: TypeId,
        tested: TypeId,
    ) -> TypeId {
        if self.compiler_options.submilli_scope().is_none()
            || before == tested
            || f.is_second()
            || f.void_tests.as_typescript
            || !self.may_be_void(before)
            || self.may_be_void(tested)
        {
            return tested;
        }
        let members = self.union_members(tested);
        let mut left = members.clone();
        for (primitive, literal) in self.primitives_with_literals() {
            let (literals, others): (Vec<TypeId>, Vec<TypeId>) = members
                .iter()
                .partition(|&&member| self.is_literal_of(member, literal));
            // (`true` and `false` are the whole of `boolean`.)
            if literals.is_empty()
                || literals.len() > 1 && primitive == self.boolean_type
                || others
                    .iter()
                    .any(|&other| self.is_type_assignable_to(other, primitive))
            {
                continue;
            }
            left.retain(|&member| !self.is_literal_of(member, literal));
            left.push(primitive);
        }
        if left == members {
            return tested;
        }
        f.void_tests.widened = true;
        let left = self.get_union_type(&left);
        f.meet_end_at(at, EndKind::VoidTest, left);
        left
    }

    /// Row `void-value-test` (O-661), past its tests: the type `own` that the
    /// walk `f` found at the flow node `flow`, `data`, having kept `met` ends
    /// before it. What `hook_void_value_test` leaves is wider than what the
    /// value had, so where the outcome of a test has `void` still (`typeof v ===
    /// "string" || c`), the type is the one by TypeScript's tests: with `void`
    /// in it that says no less. Elsewhere that one is noted
    /// ([`VoidTests::other`]).
    #[inline]
    pub(crate) fn hook_past_void_test(
        &mut self,
        f: &mut FlowState<'a>,
        flow: FlowNodeId,
        data: &FlowNode,
        met: usize,
        own: FlowType,
    ) -> FlowType {
        if data
            .flags
            .intersects(FlowFlags::BRANCH_LABEL | FlowFlags::LOOP_LABEL)
        {
            if f.ends.kept() > met && self.may_be_void(own.t) {
                self.end_void_tests(f, met, own.t);
            }
            return own;
        }
        let widened = std::mem::take(&mut f.void_tests.widened);
        match f.void_tests.ways().last().copied() {
            Some(way) if widened || !way.is_typescripts() => {
                self.past_void_test(f, (flow, data), met, own, way)
            }
            _ => own,
        }
    }

    // (In a function of its own, so that its locals are in no frame of the
    // walk.)
    #[inline(never)]
    fn past_void_test(
        &mut self,
        f: &mut FlowState<'a>,
        (flow, data): (FlowNodeId, &FlowNode),
        met: usize,
        own: FlowType,
        way: Way,
    ) -> FlowType {
        let flags = data.flags;
        if flags.intersects(FlowFlags::REDUCE_LABEL) {
            f.void_tests.other = way.by_typescript;
            return own;
        }
        // (The test is done again, from the type that is known: it asks for
        // no step of the walk.)
        let kept = f.ends.kept();
        f.void_tests.given = Some(FlowType {
            t: way.by_typescript,
            incomplete: way.own.incomplete,
        });
        f.void_tests.as_typescript = true;
        let again = if flags.intersects(FlowFlags::ASSIGNMENT) {
            self.get_type_at_flow_assignment(f, flow, data)
        } else if flags.intersects(FlowFlags::CALL) {
            self.get_type_at_flow_call(f, data)
        } else if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
            self.type_at_left_way(f, data)
        } else if flags.intersects(FlowFlags::CONDITION) {
            self.get_type_at_flow_condition(f, flow, data)
        } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
            self.get_type_at_switch_clause(f, data)
        } else {
            own
        };
        f.void_tests.as_typescript = false;
        f.void_tests.given = None;
        f.ends.keep_first(kept);
        if again.is_nil() || again.t == own.t {
            return own;
        }
        if self.may_be_void(own.t) {
            self.narrow_walk_ends(f, met, own.t, again.t);
            return FlowType {
                t: again.t,
                incomplete: own.incomplete,
            };
        }
        f.void_tests.other = again.t;
        own
    }

    /// Row `void-value-test` (O-661): the types `types` of the ways into a
    /// branch label of the walk `f`, and whether their union is reduced by
    /// subtypes, in place of `reduced`: where one has `void`, those by
    /// TypeScript's tests, as the value is there of the type it had
    /// (`void | "ok"`), which a primitive type beside `void` would lose. Where
    /// none has, that union is noted.
    #[inline]
    pub(crate) fn hook_joined_void_tests(
        &mut self,
        f: &mut FlowState<'a>,
        types: Vec<TypeId>,
        reduced: bool,
    ) -> (Vec<TypeId>, bool) {
        if f.void_tests.ways().iter().all(Way::is_typescripts) {
            return (types, reduced);
        }
        self.joined_void_tests(f, types, reduced)
    }

    #[inline(never)]
    fn joined_void_tests(
        &mut self,
        f: &mut FlowState<'a>,
        types: Vec<TypeId>,
        reduced: bool,
    ) -> (Vec<TypeId>, bool) {
        let mut by_typescript = Vec::new();
        for way in f.void_tests.ways() {
            add_new(&mut by_typescript, way.by_typescript);
        }
        if types.iter().any(|&t| self.may_be_void(t)) {
            let reduced = self.has_a_foreign_type(f, &by_typescript);
            return (by_typescript, reduced);
        }
        f.void_tests.other = self.get_union_type(&by_typescript);
        (types, reduced)
    }

    /// Row `void-value-test` (O-661): the type `own` of the last way into the
    /// loop of `analysis`, whose ways before it have the types `types`, their
    /// union `reduced` by subtypes. As `hook_joined_void_tests` has it: once a
    /// way has `void`, each is of its type by TypeScript's tests, and those
    /// before it too, with another pass over the loop, as what this one found
    /// came of others. Until then the union by these is kept
    /// (`LoopAnalysis::by_typescript`).
    #[inline]
    pub(crate) fn hook_loop_void_tests(
        &mut self,
        f: &mut FlowState<'a>,
        analysis: &mut LoopAnalysis,
        types: &mut Vec<TypeId>,
        reduced: &mut bool,
        own: FlowType,
    ) -> FlowType {
        match f.void_tests.ways().last().copied() {
            Some(way) if !way.is_typescripts() || analysis.by_typescript.is_some() => {
                self.loop_past_void_tests(f, analysis, (types, reduced), own, way.by_typescript)
            }
            _ => own,
        }
    }

    #[inline(never)]
    fn loop_past_void_tests(
        &mut self,
        f: &mut FlowState<'a>,
        analysis: &mut LoopAnalysis,
        (types, reduced): (&mut Vec<TypeId>, &mut bool),
        own: FlowType,
        by_typescript: TypeId,
    ) -> FlowType {
        if types.iter().any(|&t| self.may_be_void(t)) {
            return FlowType {
                t: by_typescript,
                incomplete: own.incomplete,
            };
        }
        let before = analysis.by_typescript;
        if self.may_be_void(own.t) {
            if before.is_nil() {
                return own;
            }
            analysis.by_typescript = TypeId::NIL;
            *types = vec![before];
            *reduced = self.has_a_foreign_type(f, types);
            self.start_types_again(analysis);
            return own;
        }
        let mut all = if before.is_nil() {
            types.clone()
        } else {
            vec![before]
        };
        all.push(by_typescript);
        let union = self.get_union_type(&all);
        if union != before {
            analysis.by_typescript = union;
            analysis.outgrow_reads();
        }
        own
    }

    /// Notes the type that the loop of `analysis`, which has ended, has in the
    /// walk `f` by TypeScript's tests, where it is another than its own. (A
    /// walk for a note has the types of the check's loops: `meet_loops_end`.)
    pub(crate) fn note_loop_void_tests(&self, f: &mut FlowState<'a>, analysis: &LoopAnalysis) {
        let key = FlowLoopKey {
            walk: WalkKind::Reference,
            ..analysis.key()
        };
        f.void_tests.other = if f.walk == WalkKind::Noted && self.flow_loop_cache.contains_key(&key)
        {
            self.loop_void_tests.get(&key).copied().unwrap_or_default()
        } else {
            analysis.by_typescript
        };
    }

    /// Whether one of `types` is no subset of the type that the reference of
    /// `f` starts with: a union with it is reduced by subtypes.
    fn has_a_foreign_type(&mut self, f: &FlowState<'a>, types: &[TypeId]) -> bool {
        types
            .iter()
            .any(|&t| !self.is_type_subset_of(t, f.initial_type))
    }

    /// Whether `t` is `void` or a union with it.
    fn may_be_void(&mut self, t: TypeId) -> bool {
        self.is_type_subset_of(self.void_type, t)
    }

    /// The primitive types that have literal types, each with the flag of
    /// these.
    fn primitives_with_literals(&self) -> [(TypeId, TypeFlags); 4] {
        [
            (self.string_type, TypeFlags::STRING_LITERAL),
            (self.number_type, TypeFlags::NUMBER_LITERAL),
            (self.boolean_type, TypeFlags::BOOLEAN_LITERAL),
            (self.bigint_type, TypeFlags::BIG_INT_LITERAL),
        ]
    }

    /// Whether `t` is a literal type of the kind `literal`, and no member of an
    /// `enum`.
    fn is_literal_of(&self, t: TypeId, literal: TypeFlags) -> bool {
        let flags = self.ty(t).flags;
        flags.intersects(literal) && !flags.intersects(TypeFlags::ENUM_LITERAL)
    }
}

fn add_new(types: &mut Vec<TypeId>, t: TypeId) {
    if !types.contains(&t) {
        types.push(t);
    }
}
