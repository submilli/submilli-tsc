//! Casts and assertions (INT-023, D-399): `x as T` and `<T>x`, `x as
//! const`, and `x satisfies T`.
//!
//! A cast is the contract's `Cast { value, target_ty, check }` of the
//! checker's type of the cast. TypeScript gives a cast no run-time
//! meaning; the operator's O-40 (row `checked-as`) makes one that the
//! types do not prove a run-time test: where TypeScript's assignability
//! proves the cast (`isTypeAssignableTo` of the operand's type to the
//! target's, the checker's own relation, asked here once per cast),
//! `check` is `None`, upstream's proven upcast (but where the operand's type
//! does not declare the members the cast adds, D-1892, D-2062); otherwise
//! `check` is the target itself, which the back end tests the value against (its
//! structural test, an interface's by its `runtime_type_tests` entry with
//! the carriers it names, a type parameter's by the caller's descriptor),
//! throwing a catchable `TypeError` where the value is not one. A cast to
//! the operand's own type is the operand. A cast of a generic function
//! value is its conversion (`generic_values`, INT-048).
//!
//! A checked cast to a target the back end cannot test is its row's error
//! (STC0085 of `cast-erased`, STC0086 of `cast-targets`;
//! [`Lowerer::untested_part`]): a utility's application, a string mapping, `keyof T`,
//! `T[K]`, a mapped or a conditional type, which the back end's test
//! passes whatever the value (row `cast-erased`); a function type, a
//! method or a signature of an interface of an object's shape, which it
//! tests by arity or name only (row `cast-targets`); and an interface's
//! instance at type parameters that a primitive, a collection or a host
//! value may satisfy, whose test is one for every instantiation (row
//! `cast-erased`, I-116).
//! A class is tested by its `instanceof`, which no value of its shape that
//! no `new` of it made passes (D-662, INT-120), and at type arguments by
//! its fields that name a type parameter, as the back end's validator of
//! its instance tests them.
//!
//! `x as const` is a cast like any other: its target is the checker's
//! type of the cast, the operand's at its literal types, which the
//! operand's own type equals in a constant context, so it is the operand.
//!
//! `x satisfies T` is its operand (O-67, row `satisfies`): TypeScript
//! types it as its operand (`checkSatisfiesExpression`) and checks the
//! operand against `T`, which converts nothing. It and a cast to the
//! operand's own type are no node of the tree: `lower_expression` steps
//! through them as through parentheses ([`Lowerer::transparent_operand`]),
//! in a loop, so a chain of them is no recursion.
//!
//! A non-null assertion or a `satisfies` as the target of a write (`o.p!
//! = 3`, `(a satisfies number) += 1`) writes the reference (`assignments`,
//! I-195); a cast as one is row `cast-write-target`'s error (`cast_rules`),
//! which covers the lowering's refusal ([`Lowerer::refuse_cast_target`]).

use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashSet;
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::compiler_limits::{MAX_TYPE_DEPTH, MAX_TYPE_NODES, MAX_TYPE_WORK};
use submilli_front_end::type_size::{TypeBudget, TypeLimits, TypeTooLarge, map_children, measure};
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{Dispatch, ExprId, MangledName, Type, TypeKind, TypeSymbol};

use super::declared::TypeDeclaration;
use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step, Stop};
use super::types::TypeLimit;
use crate::diagnostic::Stc;
use crate::prelude::{
    Checker, Node, ObjectFlags, SignatureId, SignatureKind, SymbolFlags, SyntaxKind, TypeData,
    TypeFlags, TypeId,
};
use crate::type_parts::{HeldWalk, MAX_HELD_TYPES, held_parts};

/// Where the walk of a cast's target for the classes it names is
/// ([`Lowerer::with_class_tests`]).
#[derive(Default)]
struct ClassWalk {
    /// The types whose aliases are written out around this place, outermost
    /// first: one named again is its reference.
    aliases: Vec<TypeId>,
    /// The intersections whose parts are being tested around this place.
    intersections: Vec<TypeId>,
    /// The levels of the walk around this place.
    depth: u32,
    /// The levels entered and the nodes of the parts lowered so far.
    work: u64,
}

impl ClassWalk {
    /// Enters a level: a type's is one, and one more where its values are a
    /// union's. Past the contract's limits, that limit's failure.
    fn enter(&mut self) -> Result<(), TypeLimit> {
        self.spend(1)?;
        if self.depth >= MAX_TYPE_DEPTH.saturating_mul(2) {
            return Err(TypeTooLarge::Depth.into());
        }
        self.depth = self.depth.saturating_add(1);
        Ok(())
    }

    /// Leaves the level entered last.
    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Counts the nodes of `lowered`, a part lowered for the walk.
    fn charge(&mut self, lowered: &Type) -> Result<(), TypeLimit> {
        self.spend(measure(lowered, MAX_TYPE_NODES, MAX_TYPE_DEPTH)?.nodes)
    }

    /// Counts `steps` against the contract's allowance.
    fn spend(&mut self, steps: u64) -> Result<(), TypeLimit> {
        self.work = self.work.saturating_add(steps);
        if self.work > MAX_TYPE_WORK {
            return Err(TypeTooLarge::Work.into());
        }
        Ok(())
    }
}

impl Lowerer<'_, '_> {
    /// The cast `node` (`x as T`, `<T>x`), at the current level, its
    /// operand a level below it.
    pub(super) fn lower_cast(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let written = node.expression(self.ast);
        if self.is_generic_value(written) {
            return self.lower_generic_value_cast(node);
        }
        // A cast callee of a method the call does not call as the member's
        // (an unproven cast, `(c.m as F | undefined)?.()` of a cast its
        // types do not prove, which an optional chain holds as its value):
        // the cast's refusal, before its operand's read refuses the method
        // as a value (I-439, I-446).
        if self.callee_call(node).is_some()
            && let Some(stop) = self.refuse_cast_method_callee(node)
        {
            return Err(stop);
        }
        let mark = self.part_mark();
        let ((value, value_ty), reached) =
            match self.reach(|lowerer| lowerer.lower_expression(written)) {
                Err(Stop::Covered) => return Err(self.refuse_written_cast_type(node)),
                Err(Stop::Refused) if self.is_rooted_since(mark) => {
                    return Err(self.refuse_cast_past_rooted(node));
                }
                lowered => lowered?,
            };
        self.cast_value(node, written, (value, value_ty, reached))
    }

    /// The stop of the cast `node` whose operand stopped at a use rooted at
    /// a refused alias, or at a use of a class refused for a covered or
    /// rooted stop alone (`this`, I-549): the fixed program lowers the
    /// operand and then refuses the type the cast writes where it has no
    /// lowering (`this as any`, `this as Bar<any>`): refused for it then;
    /// else the operand's stop. (A `const` assertion's and a `satisfies`'s
    /// type is the operand's.)
    fn refuse_cast_past_rooted(&mut self, node: Node) -> Stop {
        if !matches!(
            node.kind(self.ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        ) || super::covering::is_const_assertion(self.ast, node)
        {
            return Stop::Refused;
        }
        let Some(ty) = self.expression_facts(node).map(|facts| facts.ty) else {
            return Stop::Refused;
        };
        match self.lowers(ty) {
            Ok(true) => Stop::Refused,
            Ok(false) => self.refuse_type(node, ty),
            Err(limit) => match self.span(node) {
                Ok(span) => Stop::Failed(limit.into_failure(Some(span))),
                Err(stop) => stop,
            },
        }
    }

    /// The stop of the cast `node` whose operand an error covers: the cast
    /// is of the type it writes whatever its operand is (but a `const`
    /// assertion, of its operand's), which the fixed program lowers its
    /// operand to and then refuses where it has no lowering (`f(1) as
    /// any`, I-532) or no whole run-time test (`f(1) as unknown as (() =>
    /// void)`, I-2216): refused for it then, as the covering takes a cast's
    /// type (`script`'s `covers_type_refusal`); else covered.
    fn refuse_written_cast_type(&mut self, node: Node) -> Stop {
        if super::covering::is_const_assertion(self.ast, node) {
            return Stop::Covered;
        }
        let operand = skip_parentheses(self.ast, node.expression(self.ast));
        let types = (self.expression_facts(operand), self.expression_facts(node));
        let (Some(source), Some(target)) = types else {
            return Stop::Covered;
        };
        let ty = target.ty;
        match self.lowers(ty) {
            // (The fixed program stops at the operand.)
            Ok(true) if self.is_refused_operand(operand) => Stop::Covered,
            Ok(true) => {
                let mark = self.part_mark();
                self.refuse_callable_cast((node, operand), (source.ty, ty), Stop::Covered, mark)
            }
            Ok(false) => self.refuse_type(node, ty),
            Err(limit) => match self.span(node) {
                Ok(span) => Stop::Failed(limit.into_failure(Some(span))),
                Err(stop) => stop,
            },
        }
    }

    /// Whether the value `operand`, or one it may be (a branch, an operand of
    /// a logical operator), is of a type of no lowering no error made: refused
    /// before what it is given to.
    fn is_refused_operand(&mut self, operand: Node) -> bool {
        let mut pending = vec![operand];
        while let Some(value) = pending.pop() {
            let value = skip_parentheses(self.ast, value);
            if matches!(
                value.kind(self.ast),
                SyntaxKind::ConditionalExpression | SyntaxKind::BinaryExpression
            ) {
                let branches = super::covering::branches(self.ast, self.checker, value);
                // (A right operand that is no part of the type is lowered
                // too. Each node once.)
                let right = (value.kind(self.ast) == SyntaxKind::BinaryExpression)
                    .then(|| value.right(self.ast))
                    .filter(|right| !branches.contains(right));
                pending.extend(branches);
                pending.extend(right);
                continue;
            }
            if self.is_cast(value) {
                pending.push(value.expression(self.ast));
            }
            let ty = self.expression_facts(value).map(|facts| facts.ty);
            if ty.is_some_and(|ty| {
                super::covering::holds_any(self.checker, ty) == Some(false)
                    && matches!(self.lowers(ty), Ok(false))
            }) {
                return true;
            }
        }
        false
    }

    /// The cast `node` of `value`, of `value_ty`, the lowered read of its
    /// operand `operand`: the operand itself where the cast is to its own
    /// type, else the `Cast` of the checker's type of the cast, with no
    /// check where TypeScript's assignability proves it.
    fn cast_value(
        &mut self,
        node: Node,
        operand: Node,
        (value, value_ty, reached): (ExprId, Type, u32),
    ) -> Step<(ExprId, Type)> {
        self.missing_facts.decided_casts.insert(node);
        let facts = self.checker.typed_facts();
        let operand = skip_parentheses(self.ast, operand);
        let source = self
            .getter_reads
            .get(&operand)
            .map(|taken| taken.ty)
            .or_else(|| facts.expression(operand).map(|facts| facts.ty));
        let target = self
            .ruled_out_type(node)
            .or_else(|| facts.expression(node).map(|facts| facts.ty));
        let (Some(source), Some(target)) = (source, target) else {
            return Err(self.refuse_kind(node));
        };
        let mark = self.part_mark();
        let target_ty = match self.lower_type_at(target, node) {
            Err(stop) => {
                let types = (source, target);
                return Err(self.refuse_callable_cast((node, operand), types, stop, mark));
            }
            Ok(lowered) => lowered,
        };
        // (A written type a refused alias decides, beside a part of its own
        // the fixed program keeps, is refused at the cast, I-536.)
        let written = node.type_(self.ast);
        if node.kind(self.ast) != SyntaxKind::SatisfiesExpression
            && self.is_decided_by_refused_alias(written)
        {
            return Err(self.refuse_written_type(node, written, target));
        }
        // (One to TypeScript's own type of an empty array, or of what took its element in, says
        // what no holder of it may: O-40, D-2013.)
        let is_of_a_holder = self.is_cast(node) && !self.checker.is_cast_of_empties_proven(node);
        if target_ty == value_ty && (!is_of_a_holder || target_ty == Type::Never) {
            return Ok((value, value_ty));
        }
        // (A question after the check, with its own instantiation count.)
        // Proven by TypeScript's assignability, and in `submilli` mode by
        // a method's parameters and callbacks compared as rows
        // `method-parameter-variance` and `callback-return-variance` do
        // (D-919): a cast TypeScript proves only by their bivariance is
        // checked; nor by a type that does not declare the members the cast
        // adds (`v as { s?: string }` of an `object`, O-40, D-1892; of a `{ a:
        // number }`, O-992, D-2062), but of a literal written here, which has
        // none of them. (No other row's: `n as E` stays TypeScript's, O-31.)
        // (One of a value TypeScript rules out, `ruled_out`, is tested where
        // that value is not of its type, though the back end does not test all
        // of it, a function's parameters: a boolean is no function.)
        self.checker.begin_query();
        let is_proven = self.checker.is_written_cast_proven(operand, source, target);
        let wide = self.ruled_out_type(operand);
        let is_ruled_out =
            is_proven && wide.is_some_and(|wide| !self.checker.is_cast_proven(wide, target));
        // (Nor does the `never` of an empty array that another type fills prove one, O-40.)
        let is_ruled_out = is_ruled_out || is_proven && is_of_a_holder;
        // A proven cast tests nothing, so any target lowers (upstream's
        // rule too); a checked one only to a target the back end tests.
        let mut check = None;
        let mut by_members = None;
        if !is_proven || is_ruled_out {
            by_members = self.tested_by_members(target, &target_ty, node)?;
            let tested = if is_proven {
                by_members.as_ref().unwrap_or(&target_ty).clone()
            } else {
                self.class_tests_by_members(target, &target_ty, by_members.as_ref())?
            };
            // (A function that gives an element of such an array, no test tells from another's.)
            if (!is_proven || is_of_a_holder)
                && let Some(untested) = self.untested_part(&tested)
            {
                return Err(self.refuse_untested_cast(node, target, untested));
            }
            if !is_proven && tested == target_ty {
                let of = (value, &value_ty, reached);
                if let Some(cast) = self.cast_by_members(node, of, (target, &target_ty))? {
                    self.hold_value(node);
                    return Ok((cast, target_ty));
                }
            }
            check = Some(Box::new(self.cast_check(&tested)));
        }
        let span = self.span(node)?;
        let id = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: target_ty.clone(),
                check,
            },
            span,
            target_ty.clone(),
        )?;
        self.externals.casts.insert(id);
        if let Some(tested) = by_members {
            self.record_runtime_type_test(&tested, span)?;
            self.externals.checks_by_members.insert(id, tested);
        }
        self.hold_value(node);
        Ok((id, target_ty))
    }

    /// The stop of the cast `node` of a value of the type `source` to
    /// `target`, whose own lowering stopped with `stop` since `mark`: where
    /// an error covers it, or it is rooted at a refused alias, and a part of
    /// `target` is a function, which no run-time test tells whatever the
    /// other parts are once fixed, the cast is refused for that part
    /// (`((y: number) => void) & { p: typeof f }`, I-548), as the fixed
    /// program refuses it where TypeScript's assignability does not prove
    /// it. (An error's `any` proves more than the type it stands for, never
    /// less; a refused alias's type may prove less, but of an `unknown`,
    /// which nothing proves.) Else `stop`; and where an error lies in its
    /// `operand`, whose own stop is the cast's in the fixed program too
    /// (`nope as unknown as …`).
    fn refuse_callable_cast(
        &mut self,
        (node, operand): (Node, Node),
        (source, target): (TypeId, TypeId),
        stop: Stop,
        mark: super::parameters::PartMark,
    ) -> Stop {
        let told = match stop {
            Stop::Covered => true,
            Stop::Refused => {
                self.is_rooted_since(mark)
                    && self.checker.ty(source).flags.intersects(TypeFlags::UNKNOWN)
            }
            Stop::Failed(_) => false,
        };
        if !told || node.kind(self.ast) == SyntaxKind::SatisfiesExpression {
            return stop;
        }
        match self.span(operand) {
            Ok(span) if self.covering().is_error_within(span) => return stop,
            Ok(_) => {}
            Err(failure) => return failure,
        }
        let Some(callable) = self.callable_part(target) else {
            return stop;
        };
        self.checker.begin_query();
        if self.checker.is_written_cast_proven(operand, source, target) {
            return stop;
        }
        let message = untested_message(&format!("a cast to `{}`", self.type_text(target)));
        let (help, note) = callable_texts(&self.type_text(callable));
        match self.span(node) {
            Ok(span) => {
                self.reject_past_cover(node, Stc::UntestedCast, message, help, (span, note))
            }
            Err(stop) => stop,
        }
    }

    /// The first part of the checker's type `target` that a run-time test of
    /// a value of it, which takes the type apart, tests only in part as
    /// [`Self::untested_part`] tells one of its lowered type: a function type,
    /// or an interface of a method or a signature. It looks at a union's or an
    /// intersection's members, a reference's type arguments (`Map<string, () =>
    /// void>`), and the properties and indexes of an anonymous object and of an
    /// interface the script declares. `None` past [`MAX_HELD_TYPES`] parts too.
    fn callable_part(&mut self, target: TypeId) -> Option<TypeId> {
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut walk = HeldWalk {
            pending: vec![target],
            reached: 1,
        };
        while let Some(part) = walk.pending.pop() {
            if !seen.insert(part) {
                continue;
            }
            let anonymous = self
                .checker
                .ty(part)
                .object_flags
                .intersects(ObjectFlags::ANONYMOUS);
            let interface = self.is_script_interface(part);
            if (anonymous || interface) && self.has_call_signature(part) {
                return Some(part);
            }
            if interface {
                for property in self.checker.get_properties_of_type(part).iter() {
                    if self
                        .checker
                        .sym(*property)
                        .flags
                        .intersects(SymbolFlags::METHOD)
                    {
                        return Some(part);
                    }
                    walk.push(self.checker.get_type_of_symbol(*property))?;
                }
                for info in self.checker.get_index_infos_of_type(part).iter() {
                    walk.push(self.checker.index_info(*info).value_type)?;
                }
            }
            held_parts(self.checker, part, &mut walk)?;
        }
        None
    }

    /// Whether `t` is an interface (an instance of one) the script declares.
    fn is_script_interface(&self, t: TypeId) -> bool {
        let symbol = self.checker.ty(t).symbol;
        if symbol.is_nil() {
            return false;
        }
        let ast = self.ast;
        let symbol = self.checker.sym(symbol);
        symbol.flags.intersects(SymbolFlags::INTERFACE)
            && !symbol.flags.intersects(SymbolFlags::CLASS)
            && symbol
                .declarations
                .iter()
                .all(|declaration| self.library.file_of(ast, *declaration).is_none())
    }

    /// Whether a value of the type `t` can be called.
    fn has_call_signature(&mut self, t: TypeId) -> bool {
        !self
            .checker
            .get_signatures_of_type(t, SignatureKind::CALL)
            .is_empty()
    }

    /// The initializer of the annotated `declaration`, a direct call of
    /// `JSON.parse` (row `typed-json-slot`, O-114, the checker's
    /// `hook_json_slot`), of the declared type `declared`, lowered to
    /// `target_ty`: the call's value under the checked cast `JSON.parse(…) as
    /// T` is, at the current level, the call a level below it. A type the
    /// back end cannot test is the cast's error, at the annotation; an
    /// `unknown` needs no test.
    pub(super) fn lower_json_slot(
        &mut self,
        declaration: Node,
        declared: TypeId,
        target_ty: &Type,
    ) -> Step<(ExprId, Type)> {
        let initializer = declaration.initializer(self.ast);
        self.enter(declaration)?;
        let lowered = self.reach(|lowerer| lowerer.lower_expression(initializer));
        self.leave();
        let ((value, value_ty), reached) = lowered?;
        if value_ty == *target_ty || value_ty == Type::Error {
            return Ok((value, value_ty));
        }
        let by_members = self.tested_by_members(declared, target_ty, declaration)?;
        let tested = self.class_tests_by_members(declared, target_ty, by_members.as_ref())?;
        if let Some(untested) = self.untested_part(&tested) {
            let annotation = declaration.type_(self.ast);
            let what = format!(
                "the value `JSON.parse` gives the type `{}`",
                self.type_text(declared)
            );
            return Err(self.refuse_untested(annotation, what, untested));
        }
        if tested == *target_ty {
            let of = (value, &value_ty, reached);
            if let Some(cast) = self.cast_by_members(initializer, of, (declared, target_ty))? {
                return Ok((cast, target_ty.clone()));
            }
        }
        let check = Some(Box::new(self.cast_check(&tested)));
        let span = self.span(initializer)?;
        let id = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: target_ty.clone(),
                check,
            },
            span,
            target_ty.clone(),
        )?;
        self.externals.casts.insert(id);
        if let Some(tested) = by_members {
            self.record_runtime_type_test(&tested, span)?;
            self.externals.checks_by_members.insert(id, tested);
        }
        Ok((id, target_ty.clone()))
    }

    /// The type a checked cast of `node` to the checker's type `target`,
    /// lowered to `target_ty`, tests its value against, where `target_ty`
    /// holds an intersection with a generic mapped type (`Partial<T> & { x:
    /// 1 }`, I-613): the target by the members TypeScript knows, which the
    /// back end tests, where it tests nothing of the mapped type. `None` of
    /// any other target.
    pub(super) fn tested_by_members(
        &mut self,
        target: TypeId,
        target_ty: &Type,
        node: Node,
    ) -> Step<Option<Type>> {
        if !super::elements::holds_mapped_intersection(target_ty) {
            return Ok(None);
        }
        match self.lower_by_members(target) {
            Ok(tested) => Ok(tested),
            Err(limit) => {
                let span = self.span(node)?;
                Err(Stop::Failed(limit.into_failure(Some(span))))
            }
        }
    }

    /// [`Self::with_class_tests`] of a checked cast to `target`, lowered to
    /// `target_ty`, or to `by_members` by the members TypeScript knows
    /// ([`Self::tested_by_members`]): the types the walk lowers are then
    /// written by these too. Where the back end tests a class of it only in
    /// part (`Box<T> & { n: number }`, `untested_part`) and the members
    /// whole, the members alone.
    fn class_tests_by_members(
        &mut self,
        target: TypeId,
        target_ty: &Type,
        by_members: Option<&Type>,
    ) -> Step<Type> {
        let tested = match by_members {
            Some(known) => self.by_members(|lowerer| lowerer.with_class_tests(target, known))?,
            None => self.with_class_tests(target, target_ty)?,
        };
        let members = by_members.unwrap_or(target_ty);
        if tested != *members
            && self.untested_part(&tested).is_some()
            && self.untested_part(members).is_none()
        {
            return Ok(members.clone());
        }
        Ok(tested)
    }

    /// The type `ty`, `t` lowered, with each intersection of a class and
    /// other object types, which the lowering writes as one object type (or
    /// as a type parameter's refinement), the intersection of the class and
    /// that type: a checked cast's test tells the class by its `instanceof`
    /// (D-662), not by its members (`u as Shape & { code: number }`, I-332).
    /// A narrowed field's test asks the same (`field_checks`). A type that
    /// is past the type limits with its classes is that limit's failure.
    pub(super) fn with_class_tests(&mut self, t: TypeId, ty: &Type) -> Step<Type> {
        let tested = self
            .class_tests_within(&[t], ty, &mut ClassWalk::default())
            .map_err(|limit| Stop::Failed(limit.into_failure(None)))?;
        let Some(tested) = tested else {
            return Ok(ty.clone());
        };
        submilli_front_end::type_size::check(&tested)
            .map_err(|exceeded| Stop::Failed(TypeLimit::from(exceeded).into_failure(None)))?;
        // (An alias written in a generic function's block has no label in
        // the tree, so that the walk may write it out where the target has its
        // reference: no test of the target, which keeps its own, I-1438.)
        if !tests_classes_of(&tested, ty, 1) {
            return Ok(ty.clone());
        }
        Ok(tested)
    }

    /// [`Self::with_class_tests`] of the part `ty`, which each of the
    /// checker's types `ts` lowers to there (several members of a union may
    /// lower to one type: `(S | V) & { b: number }` of two classes of the
    /// same members), a level of `walk`; `None` where it holds no such
    /// intersection. A walk down `ty` and the parts of its intersections; a
    /// recursive alias met again inside itself is its reference, which the
    /// back end tests by the alias's declaration, the members alone.
    fn class_tests_within(
        &mut self,
        ts: &[TypeId],
        ty: &Type,
        walk: &mut ClassWalk,
    ) -> Result<Option<Type>, TypeLimit> {
        walk.enter()?;
        let tested = self.class_tests_of_kind(ts, ty, walk);
        walk.leave();
        tested
    }

    /// [`Self::class_tests_within`] of `ty` by what it is.
    fn class_tests_of_kind(
        &mut self,
        ts: &[TypeId],
        ty: &Type,
        walk: &mut ClassWalk,
    ) -> Result<Option<Type>, TypeLimit> {
        // (An optional field's type is written without its `undefined`: the
        // checker's union has the other members.)
        let is_union = |t: &TypeId| matches!(self.checker.ty(*t).data, TypeData::Union(_));
        Ok(match ty {
            Type::Alias {
                mangled,
                package,
                name,
                args,
                ty: body,
            } => {
                // (A defence: an alias that no type here names would be
                // written out again at each level below.)
                let Some((alias, ts)) = self.named_by(ts, mangled) else {
                    return Ok(None);
                };
                walk.aliases.push(alias);
                let body = self.class_tests_within(&ts, body, walk);
                walk.aliases.pop();
                body?.map(|body| Type::Alias {
                    mangled: mangled.clone(),
                    package: package.clone(),
                    name: name.clone(),
                    args: args.clone(),
                    ty: Box::new(body),
                })
            }
            _ if ts.iter().any(is_union) => self.class_tests_of_members(ts, ty, walk)?,
            Type::Object { .. } => {
                let tested = self.class_tests_of_fields(ts, ty, walk)?;
                match self.classes_of(ts)? {
                    Some(classes) => {
                        let rest = self.without_class_members(ts, tested.as_ref().unwrap_or(ty))?;
                        Some(Type::intersection(vec![classes, rest]))
                    }
                    None => tested,
                }
            }
            // (Of a type parameter or a `this`: `S & U`, `this & { … }`.)
            // (An intersection of several others, or of an array.)
            Type::Refined { .. } | Type::Intersection(_) => self.class_tests_of_parts(ts, walk)?,
            Type::Readonly(array) => self
                .class_tests_within(ts, array, walk)?
                .map(|array| Type::Readonly(Box::new(array))),
            Type::Array(element) => {
                let Some(arguments) = self.arguments_at(ts, 0) else {
                    return Ok(None);
                };
                self.class_tests_within(&arguments, element, walk)?
                    .map(|element| Type::Array(Box::new(element)))
            }
            Type::Tuple(tuple) => {
                let mut tested = tuple.clone();
                let mut changed = false;
                // (An element after a variadic one is the argument after its.)
                for (at, element) in tuple.elements.iter().enumerate() {
                    let past = tuple
                        .variadic
                        .as_ref()
                        .is_some_and(|variadic| variadic.at <= at);
                    let Some(arguments) =
                        self.arguments_at(ts, at.saturating_add(usize::from(past)))
                    else {
                        continue;
                    };
                    if let Some(part) = self.class_tests_within(&arguments, element, walk)?
                        && let Some(element) = tested.elements.get_mut(at)
                    {
                        *element = part;
                        changed = true;
                    }
                }
                changed.then_some(Type::Tuple(tested))
            }
            _ => None,
        })
    }

    /// [`Self::class_tests_within`] of a union's members: each entry of `ty`
    /// (a union, or the one type that all the members lower to) by the
    /// members of `ts` that it stands for. `None` where a member's entry is
    /// not found (a defence), whose values the others' test might reject.
    fn class_tests_of_members(
        &mut self,
        ts: &[TypeId],
        ty: &Type,
        walk: &mut ClassWalk,
    ) -> Result<Option<Type>, TypeLimit> {
        let entries = match ty {
            Type::Union(entries) => entries.as_slice(),
            _ => std::slice::from_ref(ty),
        };
        // By what the entries are, as the walk is inside an alias's type: the
        // members of each, and the aliases of unions they were written in.
        let mut held: BTreeMap<&Type, (Vec<TypeId>, Vec<TypeId>)> = entries
            .iter()
            .map(|entry| (entry.peel(), Default::default()))
            .collect();
        let outside = walk.aliases.len();
        let mut pending: Vec<(TypeId, Vec<TypeId>)> = self
            .object_members(ts)
            .into_iter()
            .map(|member| (member, Vec::new()))
            .collect();
        let mut seen: FxHashSet<TypeId> = pending.iter().map(|(member, _)| *member).collect();
        while let Some((member, mut within)) = pending.pop() {
            walk.aliases.extend(&within);
            let lowered = self.lower_type_inside_aliases(member, &walk.aliases);
            walk.aliases.truncate(outside);
            if let Some((members, around)) =
                lowered?.and_then(|lowered| held.get_mut(lowered.peel()))
            {
                members.push(member);
                *around = within;
                continue;
            }
            // (An alias of a union, of which the lowered union holds the
            // members, lowered inside it.)
            if self.members_of_union(member).is_none() {
                return Ok(None);
            }
            within.push(member);
            for inner in self.object_members(&[member]) {
                if seen.insert(inner) {
                    pending.push((inner, within.clone()));
                }
            }
        }
        let mut changed = false;
        let mut tested = Vec::with_capacity(entries.len());
        for entry in entries {
            let part = match held.get(entry.peel()) {
                Some((members, around)) if !members.is_empty() => {
                    walk.aliases.extend(around);
                    let part = self.class_tests_within(members, entry, walk);
                    walk.aliases.truncate(outside);
                    part?
                }
                _ => None,
            };
            changed |= part.is_some();
            tested.push(part.unwrap_or_else(|| entry.clone()));
        }
        Ok(changed.then(|| Type::union(tested)))
    }

    /// [`Self::class_tests_within`] of the fields of the object type `ty`.
    fn class_tests_of_fields(
        &mut self,
        ts: &[TypeId],
        ty: &Type,
        walk: &mut ClassWalk,
    ) -> Result<Option<Type>, TypeLimit> {
        let Type::Object { fields, .. } = ty else {
            return Ok(None);
        };
        let mut tested = BTreeMap::new();
        for (name, field) in fields {
            let port_name = crate::sources::port_text(name);
            let mut types = Vec::with_capacity(ts.len());
            for t in ts {
                let property = self.checker.get_property_of_type_exported(*t, &port_name);
                if !property.is_nil() {
                    types.push(self.checker.get_type_of_symbol(property));
                }
            }
            if types.len() != ts.len() {
                continue;
            }
            types.sort_unstable();
            types.dedup();
            if let Some(part) = self.class_tests_within(&types, &field.ty, walk)? {
                tested.insert(name.clone(), part);
            }
        }
        Ok((!tested.is_empty()).then(|| {
            let mut ty = ty.clone();
            if let Type::Object { fields, .. } = &mut ty {
                for (name, part) in tested {
                    if let Some(field) = fields.get_mut(&name) {
                        field.ty = part;
                    }
                }
            }
            ty
        }))
    }

    /// [`Self::class_tests_within`] of the refinement or the intersection
    /// that each of the intersections `ts` lowers to: the parts of each,
    /// every one tested by itself, as a refinement's own test is of its type
    /// alone. `None` where one names no class, in a part or below it, has a
    /// part of no lowering, or is met again inside itself.
    fn class_tests_of_parts(
        &mut self,
        ts: &[TypeId],
        walk: &mut ClassWalk,
    ) -> Result<Option<Type>, TypeLimit> {
        let mut tests = Vec::with_capacity(ts.len());
        for t in ts {
            if walk.intersections.contains(t) {
                return Ok(None);
            }
            walk.intersections.push(*t);
            let tested = self.class_tests_of_intersection(*t, walk);
            walk.intersections.pop();
            let Some(tested) = tested? else {
                return Ok(None);
            };
            tests.push(tested);
        }
        Ok((!tests.is_empty()).then(|| Type::union(tests)))
    }

    /// [`Self::class_tests_of_parts`] of the one intersection `t`.
    fn class_tests_of_intersection(
        &mut self,
        t: TypeId,
        walk: &mut ClassWalk,
    ) -> Result<Option<Type>, TypeLimit> {
        let mut names_class = false;
        let mut parts = Vec::new();
        for part in self.parts_of_intersection(t) {
            if let Some(class) = self.class_of(part)? {
                names_class = true;
                parts.push(class);
                continue;
            }
            let Some(lowered) = self.lower_type_inside_aliases(part, &walk.aliases)? else {
                return Ok(None);
            };
            walk.charge(&lowered)?;
            let tested = self.class_tests_within(&[part], &lowered, walk)?;
            names_class |= tested.is_some();
            parts.push(tested.unwrap_or(lowered));
        }
        Ok(names_class.then(|| Type::intersection(parts)))
    }

    /// The type that names the alias `mangled` of the entry that the types
    /// `ts` all lower to, with the types its body is walked for: one of
    /// `ts`, with them all; or a member of a union of them (an optional
    /// field's, beside `undefined`), with the members, which the body, inside
    /// the alias, is the lowering of.
    fn named_by(&mut self, ts: &[TypeId], mangled: &MangledName) -> Option<(TypeId, Vec<TypeId>)> {
        if let Some(named) = ts.iter().find(|t| self.names_alias(**t, mangled)) {
            return Some((*named, ts.to_vec()));
        }
        let members = self.object_members(ts);
        let named = members.iter().find(|t| self.names_alias(**t, mangled))?;
        Some((*named, members))
    }

    /// Whether the checker's type `t` is written as the alias `mangled`.
    fn names_alias(&mut self, t: TypeId, mangled: &MangledName) -> bool {
        self.alias_of(t).is_some_and(|alias| {
            matches!(
                self.type_declaration(alias.symbol),
                TypeDeclaration::Declared(entry, _) if entry.mangled_name == *mangled
            )
        })
    }

    /// The object types, intersections and aliases of unions among the types
    /// `ts` and the members of the unions among them, as the lowering of
    /// each union takes them, each once.
    fn object_members(&self, ts: &[TypeId]) -> Vec<TypeId> {
        let mut seen = FxHashSet::default();
        let mut found = Vec::new();
        for t in ts {
            for member in self.members_of_union(*t).unwrap_or_else(|| vec![*t]) {
                let holds_objects = self
                    .checker
                    .ty(member)
                    .flags
                    .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION | TypeFlags::UNION);
                if holds_objects && seen.insert(member) {
                    found.push(member);
                }
            }
        }
        found
    }

    /// The classes whose instances the values of `ts`, each an intersection
    /// with a class, are: the classes of one, or the union of each one's;
    /// `None` where one names no class.
    fn classes_of(&mut self, ts: &[TypeId]) -> Result<Option<Type>, TypeLimit> {
        let mut classes = Vec::with_capacity(ts.len());
        for t in ts {
            let mut own = Vec::new();
            for part in self.parts_of_intersection(*t) {
                if let Some(class) = self.class_of(part)? {
                    own.push(class);
                }
            }
            if own.is_empty() {
                return Ok(None);
            }
            classes.push(Type::intersection(own));
        }
        Ok((!classes.is_empty()).then(|| Type::union(classes)))
    }

    /// The object type `ty`, the members of the intersections `ts`, without
    /// those that only a class of each declares, which the class's test
    /// compares: a method of it is no member a value is tested by. With an
    /// index signature every member stays, as the signature is no type of
    /// the class's.
    fn without_class_members(&mut self, ts: &[TypeId], ty: &Type) -> Result<Type, TypeLimit> {
        let mut ty = ty.clone();
        if let Type::Object {
            fields,
            index: None,
            more_indexes,
        } = &mut ty
            && more_indexes.is_empty()
        {
            let mut others = Vec::new();
            for t in ts {
                for part in self.parts_of_intersection(*t) {
                    if self.class_of(part)?.is_none() {
                        others.push(part);
                    }
                }
            }
            others.sort_unstable();
            others.dedup();
            fields.retain(|name, _| {
                let name = crate::sources::port_text(name);
                others.iter().any(|part| {
                    !self
                        .checker
                        .get_property_of_type_exported(*part, &name)
                        .is_nil()
                })
            });
        }
        Ok(ty)
    }

    /// The class's type that the part `t` of an intersection lowers to, if
    /// it is a class's instance.
    fn class_of(&mut self, t: TypeId) -> Result<Option<Type>, TypeLimit> {
        Ok(self
            .lower_type(t)?
            .filter(|lowered| matches!(lowered.peel(), Type::ClassRef { .. })))
    }

    /// The parts of `t` where it is an intersection, else none.
    fn parts_of_intersection(&self, t: TypeId) -> Vec<TypeId> {
        match &self.checker.ty(t).data {
            TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => Vec::new(),
        }
    }

    /// The type argument at `at` of each of the arrays or tuples `ts`, each
    /// once; `None` where one has none.
    fn arguments_at(&mut self, ts: &[TypeId], at: usize) -> Option<Vec<TypeId>> {
        let mut found = Vec::with_capacity(ts.len());
        for t in ts {
            found.push(self.type_arguments_of(*t)?.get(at).copied()?);
        }
        found.sort_unstable();
        found.dedup();
        Some(found)
    }

    /// The type a checked cast to `target` tests its value against
    /// ([`check_of`]). The values of each enum it names are kept for the
    /// validator, which knows the script's own alone.
    pub(super) fn cast_check(&mut self, target: &Type) -> Type {
        check_of(target, &mut |of| {
            let (Type::NumberEnum { mangled, .. } | Type::StringEnum { mangled, .. }) = of else {
                return None;
            };
            let values = self.enum_members(of).ok()??;
            self.externals
                .enum_values
                .insert(mangled.clone(), values.clone());
            Some(values)
        })
    }

    /// Whether each type parameter of the class `mangled` is named by a
    /// field of it, or by its base's argument at a parameter of the base
    /// that this holds of: the parameters the back end's test of an
    /// instance (its vtable, then its fields at the type arguments)
    /// compares. Each class's answer is kept (`compared_parameters`), so
    /// a class of the `extends` chain is read once in the program.
    fn fields_name_every_parameter(&mut self, mangled: &MangledName) -> bool {
        // The chain from `mangled` up to its root or to a class already
        // answered: each class's parameters, the parameters its fields
        // name, and its base's arguments.
        type ChainClass = (
            MangledName,
            Vec<String>,
            BTreeSet<String>,
            Option<Vec<Type>>,
        );
        let mut chain: Vec<ChainClass> = Vec::new();
        let mut seen = BTreeSet::new();
        let mut class = Some(mangled.clone());
        let mut base: Option<(Vec<String>, BTreeSet<String>)> = None;
        while let Some(name) = class.take() {
            if let Some(known) = self.compared_parameters.get(&name) {
                base = Some(known.clone());
                break;
            }
            // (A circular chain, of a program with TypeScript's TS2506:
            // tested only in part, and kept by no class, so the answer
            // is the same whichever class of it a cast names first.)
            if !seen.insert(name.clone()) {
                return false;
            }
            let Some((entry, _)) = self.library.type_by_mangled(&name) else {
                break;
            };
            let TypeKind::Class {
                generics,
                fields,
                accessors,
                extends,
                ..
            } = &entry.kind
            else {
                break;
            };
            // The fields the back end's test reads (`runtime_tests`'
            // `runtime_class_fields`, upstream's `record_runtime_class_fields`):
            // no accessor's property, private name or internal slot, which
            // no read by name finds (an auto-accessor's storage is a private
            // name, INT-130).
            let accessor_names: BTreeSet<&str> =
                accessors.iter().map(|accessor| accessor.name()).collect();
            // (Each as it compares it: by the members TypeScript knows.)
            let by_members = self.known_members_of(&name);
            let mut named = BTreeSet::new();
            for (field_name, field) in fields {
                if field.private_name
                    || accessor_names.contains(field_name.as_str())
                    || submilli_front_end::package_declaration::is_internal_slot(
                        name.as_str(),
                        field_name,
                        field,
                    )
                {
                    continue;
                }
                let compared = by_members.properties.get(field_name).unwrap_or(&field.ty);
                named_type_parameters(compared, &mut named);
            }
            class = extends.as_ref().map(|base| base.parent.clone());
            chain.push((
                name,
                generics.names.clone(),
                named,
                extends.as_ref().map(|base| {
                    let known = by_members.base_arguments.as_ref();
                    known.unwrap_or(&base.args).clone()
                }),
            ));
        }
        // From the root down: a parameter is compared where a field names
        // it, or an argument of the base at a compared parameter does.
        for (name, parameters, mut named, base_args) in chain.into_iter().rev() {
            if let (Some(arguments), Some((base_parameters, compared))) = (&base_args, &base) {
                for (argument, parameter) in arguments.iter().zip(base_parameters) {
                    if compared.contains(parameter) {
                        named_type_parameters(argument, &mut named);
                    }
                }
            }
            let compared: BTreeSet<String> = parameters
                .iter()
                .filter(|parameter| named.contains(*parameter))
                .cloned()
                .collect();
            self.compared_parameters
                .insert(name, (parameters.clone(), compared.clone()));
            base = Some((parameters, compared));
        }
        self.compared_parameters
            .get(mangled)
            .is_some_and(|(parameters, compared)| {
                parameters
                    .iter()
                    .all(|parameter| compared.contains(parameter))
            })
    }

    /// The part of the lowered target `ty` whose run-time test the back end
    /// cannot make, if any, the first kind that [`Untested`] lists found
    /// anywhere in it: in its members, fields, elements, an alias's or a
    /// refinement's type, an interface's or a class's type arguments, of a
    /// class at type arguments its (and its bases') fields that name a type
    /// parameter, and, of an interface dispatched through a vtable (an
    /// object of its shape), its declaration's members and bases. The walk
    /// is a work list, each declaration read once in each of its forms,
    /// so it is linear in the types it reaches; its answer is kept by the
    /// target, so a target cast again asks nothing.
    pub(super) fn untested_part(&mut self, ty: &Type) -> Option<Untested> {
        if let Some(known) = self.untested_parts.get(ty) {
            return known.clone();
        }
        let found = self.walk_untested_part(ty);
        self.untested_parts.insert(ty.clone(), found.clone());
        found
    }

    /// [`Self::untested_part`] of `ty`, walked.
    fn walk_untested_part(&mut self, ty: &Type) -> Option<Untested> {
        let mut found = UntestedParts {
            roots: vec![(ty.clone(), false)],
            ..UntestedParts::default()
        };
        while let Some((root, declared)) = found.roots.pop() {
            self.walk_tested_type(&root, declared, &mut found);
        }
        found
            .erased
            .map(Untested::Erased)
            .or_else(|| found.class_part.map(Untested::Class))
            .or_else(|| found.callable.map(Untested::Callable))
            .or_else(|| found.instance.map(Untested::Instance))
    }

    /// The parts of `root`, one of the types [`Self::walk_untested_part`]
    /// walks, added to `found`; `declared` where it is a part of a
    /// declaration whose reference is concrete.
    fn walk_tested_type(&mut self, root: &Type, declared: bool, found: &mut UntestedParts) {
        // (Each type with whether it is of a declaration whose reference
        // is concrete, where a type parameter of the declaration stands
        // for a known argument: an erased form or an instance there is the
        // argument's, walked as one. A reference that names a type
        // parameter is tested by its declaration's generic form, whose
        // members are walked as the target's own.)
        let mut pending: Vec<(&Type, bool)> = vec![(root, declared)];
        while let Some((next, declared)) = pending.pop() {
            match next {
                Type::KeyOf(_)
                | Type::IndexedAccess { .. }
                | Type::Mapped { .. }
                | Type::Conditional { .. }
                    if !declared =>
                {
                    found.erased.get_or_insert_with(|| next.clone());
                }
                // (The back end's test of any utility's application passes,
                // its arguments known or not: a string mapping's too.)
                Type::AliasRef { .. } if next.is_utility_application() => {
                    if !declared {
                        found.erased.get_or_insert_with(|| next.clone());
                    }
                }
                // A string mapping the checker left unevaluated
                // (`Uppercase<string>`, an alias of the mapping over its
                // operand, `named`) is a set of strings no test tells
                // (upstream's `symbolic_chain`).
                Type::Alias { mangled, .. }
                    if submilli_front_end::utility_names::utility(mangled).is_some_and(
                        submilli_front_end::utility_names::Utility::is_string_mapping,
                    ) =>
                {
                    if !declared {
                        found.erased.get_or_insert_with(|| next.clone());
                    }
                }
                // The back end tests a function by its arity and its
                // calling convention only (`emit_function_structural_test`,
                // row `cast-targets`).
                Type::Function { .. } => {
                    found.callable.get_or_insert_with(|| next.clone());
                }
                // A class by its `instanceof` (D-662), which every instance
                // of it passes whatever its type arguments; at type
                // arguments, the back end's validator of its instance tests
                // its fields (and its bases') at them: a field whose type
                // names a type parameter is the target's part there, walked
                // as an interface's property is (`Box<() => number>`, a
                // field `f: () => T`, tested only in part). A field of no
                // type parameter is the same of every instance.
                Type::ClassRef { mangled, args, .. } => {
                    // The back end erases a class's type parameters: its
                    // test of the instance compares the arguments only
                    // through the fields that name them, so a parameter no
                    // field names leaves the argument untested
                    // (`class G<T> { get(): T }` as `G<number>`, review
                    // round 2).
                    // The prelude's `Map` and `Set` are tested by their
                    // entries at the arguments, as their interfaces were
                    // before SUB-489 (upstream's `emit_map_carrier_test`,
                    // `emit_set_carrier_test`).
                    if !args.is_empty()
                        && !is_prelude_collection(mangled)
                        && !self.fields_name_every_parameter(mangled)
                    {
                        found.class_part.get_or_insert_with(|| next.clone());
                    }
                    pending.extend(args.iter().map(|arg| (arg, declared)));
                    let mut class = (!args.is_empty()).then_some(mangled);
                    while let Some(name) = class.take()
                        && found.expanded.insert((name.clone(), true))
                        && let Some((entry, _)) = self.library.type_by_mangled(name)
                        && let TypeKind::Class {
                            fields, extends, ..
                        } = &entry.kind
                    {
                        let known = self.known_members_of(name);
                        pending.extend(
                            fields
                                .iter()
                                .filter(|(name, _)| !known.properties.contains_key(*name))
                                .map(|(_, field)| &field.ty)
                                .filter(|ty| super::interfaces::names_type_parameter(ty))
                                .map(|ty| (ty, true)),
                        );
                        found.roots.extend(
                            known
                                .properties
                                .values()
                                .filter(|ty| super::interfaces::names_type_parameter(ty))
                                .map(|ty| (ty.clone(), true)),
                        );
                        // A base at arguments that name a type parameter:
                        // its arguments are parts (`extends B<() => T>`, a
                        // field `f: U` of a function at every instance),
                        // and its fields at them.
                        // (By the members TypeScript knows, as its fields.)
                        let base = extends.as_ref().filter(|base| {
                            known
                                .base_arguments
                                .as_ref()
                                .unwrap_or(&base.args)
                                .iter()
                                .any(super::interfaces::names_type_parameter)
                        });
                        if let Some(base) = base {
                            match &known.base_arguments {
                                Some(arguments) => found
                                    .roots
                                    .extend(arguments.iter().map(|arg| (arg.clone(), true))),
                                None => pending.extend(base.args.iter().map(|arg| (arg, true))),
                            }
                        }
                        class = base.map(|base| &base.parent);
                    }
                }
                Type::InterfaceRef { mangled, args, .. } => {
                    if !declared
                        && found.instance.is_none()
                        && self.is_carried_by_instantiation(next)
                    {
                        found.instance = Some(next.clone());
                    }
                    pending.extend(args.iter().map(|arg| (arg, declared)));
                    let concrete = declared || !super::interfaces::names_type_parameter(next);
                    if found.expanded.insert((mangled.clone(), concrete))
                        && let Some((entry, _)) = self.library.type_by_mangled(mangled)
                        && let TypeKind::Interface {
                            dispatch: Dispatch::VTable,
                            methods,
                            call,
                            construct,
                            properties,
                            index,
                            more_indexes,
                            extends,
                            ..
                        } = &entry.kind
                    {
                        // An object of the interface's shape: its methods
                        // and signatures are tested by their names only.
                        if !methods.is_empty() || call.is_some() || construct.is_some() {
                            found.callable.get_or_insert_with(|| next.clone());
                        }
                        // (Its test compares its members, and its bases'
                        // test theirs, by the members TypeScript knows.)
                        let known = self.known_members_of(mangled);
                        pending.extend(
                            properties
                                .iter()
                                .filter(|(name, _)| !known.properties.contains_key(*name))
                                .map(|(_, field)| (&field.ty, concrete)),
                        );
                        pending.extend(
                            submilli_front_end::stored_index_signatures(index, more_indexes)
                                .filter(|signature| !known.indexes.contains_key(&*signature.key))
                                .map(|signature| (signature.value.as_ref(), concrete)),
                        );
                        if known.bases.is_none() {
                            pending.extend(extends.iter().map(|base| (base, concrete)));
                        }
                        found.roots.extend(
                            known
                                .properties
                                .values()
                                .chain(known.indexes.values())
                                .chain(known.bases.iter().flatten())
                                .map(|member| (member.clone(), concrete)),
                        );
                    }
                }
                Type::AliasRef { args, .. } => {
                    pending.extend(args.iter().map(|arg| (arg, declared)));
                }
                Type::Union(members) => {
                    pending.extend(members.iter().map(|member| (member, declared)));
                }
                // A class beside a primitive is tested only in part: the back
                // end tests the primitive alone (a brand, `number & Y`).
                // Beside other parts each is tested ([`with_class_tests`],
                // I-332).
                Type::Intersection(members) => {
                    if let Some(class) = members
                        .iter()
                        .find(|member| matches!(member.peel(), Type::ClassRef { .. }))
                        && members.iter().any(is_primitive_part)
                    {
                        found.class_part.get_or_insert_with(|| class.clone());
                    }
                    pending.extend(members.iter().map(|member| (member, declared)));
                }
                Type::Array(element) | Type::Readonly(element) => pending.push((element, declared)),
                Type::Tuple(tuple) => {
                    pending.extend(tuple.elements.iter().map(|element| (element, declared)));
                    // The back end tests a variadic element of an array by
                    // its element type, and admits one of a type variable
                    // untested (`emit_tuple_test`'s "erased generic
                    // spread", `runtime_type_is_testable`): no run-time
                    // test tells it (row `cast-erased`).
                    if let Some(variadic) = &tuple.variadic {
                        match variadic.ty.peel() {
                            Type::Array(element) => pending.push((element, declared)),
                            _ if !declared => {
                                found.erased.get_or_insert_with(|| next.clone());
                            }
                            _ => {}
                        }
                    }
                }
                Type::Object {
                    fields,
                    index,
                    more_indexes,
                } => {
                    pending.extend(fields.values().map(|field| (&field.ty, declared)));
                    pending.extend(
                        submilli_front_end::stored_index_signatures(index, more_indexes)
                            .map(|signature| (signature.value.as_ref(), declared)),
                    );
                }
                Type::Alias { ty, .. } => pending.push((ty, declared)),
                // (A refinement is the intersection of its original and
                // its type, `this & Other`: a class in it is as above.)
                Type::Refined { original, ty } => {
                    if let Some(class) = [original.as_ref(), ty.as_ref()]
                        .into_iter()
                        .find(|part| matches!(part.peel(), Type::ClassRef { .. }))
                    {
                        found.class_part.get_or_insert_with(|| class.clone());
                    }
                    pending.push((ty, declared));
                }
                _ => {}
            }
        }
    }

    /// The error of the checked cast `node` to `target`, whose part
    /// `untested` the back end cannot test (O-40): STC0085 or STC0086 by its
    /// row ([`Untested::code`]), with the row's help and a note of the
    /// repairs. The lowering reports it, not a rule before it (D-1013): the
    /// part is one of the lowered type, of a cast the lowering checks.
    fn refuse_untested_cast(
        &mut self,
        node: Node,
        target: crate::prelude::TypeId,
        untested: Untested,
    ) -> Stop {
        // (The type the cast writes is what no test tells, whatever its
        // operand is once fixed: a read of a type an error made in the
        // operand alone covers nothing, `f(1) as unknown as (() => void)`,
        // I-2216.)
        let of_operand = match self.is_covered_by_its_operand(node) {
            Ok(of_operand) => of_operand,
            Err(failure) => return Stop::Failed(failure),
        };
        let operand = skip_parentheses(self.ast, node.expression(self.ast));
        // (Beside an error, one whose operand is refused stops there, as the
        // fixed program does.)
        if of_operand && self.is_refused_operand(operand) {
            return Stop::Covered;
        }
        if !of_operand && let Some(stop) = self.covered_stop(node) {
            let Some(source) = self.expression_facts(operand).map(|facts| facts.ty) else {
                return stop;
            };
            let mark = self.part_mark();
            return self.refuse_callable_cast((node, operand), (source, target), stop, mark);
        }
        let what = format!("a cast to `{}`", self.type_text(target));
        let added = self.note_of_added_member(operand, target);
        self.refuse_untested_past_cover(node, what, untested, added)
    }

    /// The note of a cast of `operand` to `target` that TypeScript takes, though
    /// the operand's type leaves out a member of the target's (row
    /// `cast-adds-optional-member`): empty of any other.
    fn note_of_added_member(&mut self, operand: Node, target: TypeId) -> String {
        let Some(source) = self.expression_facts(operand).map(|facts| facts.ty) else {
            return String::new();
        };
        self.checker.begin_query();
        let Some((holder, name)) = self.checker.member_a_cast_adds(source, target) else {
            return String::new();
        };
        format!(
            "; the cast needs the test as `{}` does not declare `{}`, which its value may \
             hold at any type: declare it there, or leave it out of the cast's type (row \
             `cast-adds-optional-member`)",
            self.type_text(holder),
            crate::sources::literal_text(&name)
        )
    }

    /// Whether what covers the refusal of the cast `node` is a read in its
    /// operand of a type an error made: no error is in it, and nothing an error
    /// made in the type it writes.
    fn is_covered_by_its_operand(&mut self, node: Node) -> Result<bool, CompilerFailure> {
        if !self.has_errors() || !self.is_cast(node) {
            return Ok(false);
        }
        let operand = self.node_span(node.expression(self.ast))?;
        let written = self.node_span(node.type_(self.ast))?;
        let covering = self.covering();
        Ok(!covering.is_error_within(operand)
            && !covering.is_within(written)
            && !covering.is_tainted_within(written))
    }

    /// [`Self::refuse_untested_cast`] of the check `what`, at `node`, which
    /// an error that covers `node` covers.
    fn refuse_untested(&mut self, node: Node, what: String, untested: Untested) -> Stop {
        if let Some(stop) = self.covered_stop(node) {
            return stop;
        }
        self.refuse_untested_past_cover(node, what, untested, String::new())
    }

    /// [`Self::refuse_untested`], which an error at `node` itself alone covers,
    /// with `more` after its note.
    fn refuse_untested_past_cover(
        &mut self,
        node: Node,
        what: String,
        untested: Untested,
        more: String,
    ) -> Stop {
        let note_at = match self.span(node) {
            Ok(span) => span,
            Err(stop) => return stop,
        };
        let (help, mut note) = untested_texts(&untested);
        note.push_str(&more);
        let message = untested_message(&what);
        self.reject_past_cover(node, untested.code(), message, help, (note_at, note))
    }

    /// The STC0025 error of a write whose target is the cast `cast`
    /// (`(a as number) = 4`, I-195), a guard of
    /// row `cast-write-target`, whose error (STC0087, `cast_rules`) is at
    /// the same cast and covers it: TypeScript's flow walk does
    /// not see the write (`getAssignmentTarget` and
    /// `isNarrowableReference` stop at a cast), so a later read keeps the
    /// narrowing of the reference from before it, and a cast to a wider
    /// type than the reference's lets a value of another type into it.
    pub(super) fn refuse_cast_target(&mut self, cast: Node) -> Stop {
        let construct = format!("a write through `{}`", self.source_text(cast));
        let note = "TypeScript does not narrow the reference by a write through a cast, and \
                    a cast to a wider type lets in a value the reference cannot hold (row \
                    `cast-write-target`): write the reference itself"
            .to_string();
        self.refuse_with_note(cast, &construct, note)
    }

    /// The STC0025 error of an update (`++`, `--`) whose target `target`
    /// is a reference through a `satisfies`, a guard of row
    /// `cast-write-target`, whose error (STC0087) covers it: TypeScript neither checks the
    /// updated value against the operand's flow type, as it checks an
    /// assignment's, nor narrows the reference by it
    /// (`isNarrowableReference` stops at a `satisfies`), so after `(x
    /// satisfies 1 | 2 | 3)++` of an `x` of `1` it reads `x` as `1`.
    pub(super) fn refuse_update_through_satisfies(&mut self, target: Node) -> Stop {
        let construct = format!(
            "an update through `{}`",
            self.source_text(skip_parentheses(self.ast, target))
        );
        let note = "TypeScript does not narrow the reference by an update through a \
                    `satisfies`, so a later read keeps the type from before it (row \
                    `cast-write-target`): update the reference itself"
            .to_string();
        self.refuse_with_note(target, &construct, note)
    }

    /// The operand of `node` where `node` is the operand in the tree (in
    /// its place, as parentheses are; `lower_expression` steps through
    /// it): a `satisfies`, of its operand's type (O-67,
    /// `checkSatisfiesExpression`), and a cast whose checker type is its
    /// operand's ([`Self::is_identity_cast`]: `as const` in a constant
    /// context, `x as typeof x`, a generic function to its own type), unless
    /// the operand may have a value TypeScript rules out (`ruled_out`), or one
    /// of an empty array that its holder's type does not prove, which the cast
    /// tests.
    pub(super) fn transparent_operand(&self, node: Node) -> Option<Node> {
        match node.kind(self.ast) {
            SyntaxKind::SatisfiesExpression => Some(node.expression(self.ast)),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if self.is_identity_cast(node)
                    && self.checker.is_cast_of_empties_proven(node)
                    && !self.is_identity_by_error(node)
                    && self.ruled_out_type(node.expression(self.ast))
                        == self.ruled_out_type(node) =>
            {
                Some(node.expression(self.ast))
            }
            _ => None,
        }
    }

    /// Whether the identity cast `node` is one only of the error's `any`: a
    /// cast to `any` (not a `const` assertion) of an operand the checker
    /// typed `any` or with its error type, in a program with errors. The
    /// fixed program's operand is of a type of its own, and the cast to
    /// `any` is refused for its `any` (I-532), as [`Self::lower_cast`] then
    /// takes it.
    fn is_identity_by_error(&self, node: Node) -> bool {
        self.covering().has_errors()
            && !super::covering::is_const_assertion(self.ast, node)
            && self
                .checker
                .typed_facts()
                .expression(skip_parentheses(self.ast, node.expression(self.ast)))
                .is_some_and(|facts| super::covering::is_made_by_error(self.checker, facts.ty))
    }

    /// The operand of a cast callee `node` of a member access (`(C.m as
    /// F)(…)`, `(<F>C.m)(…)`, under other casts too) where the cast's type
    /// is identical to its operand's
    /// (TypeScript's identity relation, `isTypeIdenticalTo`): JavaScript
    /// erases the cast and calls the member on its receiver, as TypeScript
    /// types the call by a type that is the member's (I-340). `None` for
    /// any other callee.
    pub(super) fn identical_cast_member(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        ) {
            return None;
        }
        let operand = super::expressions::skip_parentheses(ast, node.expression(ast));
        // The access, under any casts and `satisfies` (nested casts, each
        // identical, step down one at a time). Down the source: bounded by
        // its size.
        let mut inner = operand;
        while matches!(
            inner.kind(ast),
            SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
        ) {
            inner = super::expressions::skip_parentheses(ast, inner.expression(ast));
        }
        // (A `!` directly around the access, which the call's route takes
        // as the access's: `(D.m! as F)()`.)
        while inner.kind(ast) == SyntaxKind::NonNullExpression {
            inner = super::expressions::skip_parentheses(ast, inner.expression(ast));
        }
        if !matches!(
            inner.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return None;
        }
        let cast = self.expression_facts(node)?.ty;
        let member = self.expression_facts(operand)?.ty;
        self.checker
            .is_type_identical_to(cast, member)
            .then_some(operand)
    }

    /// The view of the call through the cast callee `node` of a member
    /// access (`(C.m as () => unknown)()`, `(<F>c.m)(1)`, under other casts,
    /// `satisfies` and a `!` around the access too) whose type the checker
    /// finds assignable to the cast's (`isTypeAssignableTo`, the relation
    /// that proves a cast, O-40), each of one call signature of no type
    /// parameters: JavaScript erases the cast and calls the member on its
    /// receiver, and the cast's signature, whose parameters TypeScript
    /// checked the arguments against, takes no argument the member's does
    /// not (contravariant parameters) and gives no result its does not
    /// (I-340). `None` for any other callee; a cast to a type identical
    /// to the member's is [`Self::identical_cast_member`]'s.
    pub(super) fn cast_call_view(&mut self, node: Node) -> Option<CastCallView> {
        match self.cast_call(node)? {
            CastCall::View(view) => Some(view),
            CastCall::Value | CastCall::Unproven { .. } | CastCall::Unrelated { .. } => None,
        }
    }

    /// How the call through the cast callee `node` of a member access is
    /// lowered ([`CastCall`]); `None` where `node` is no cast of one.
    fn cast_call(&mut self, node: Node) -> Option<CastCall> {
        let (access, asserted) = self.cast_callee_access(node)?;
        // Under a `!`, a method its receiver's values all have (a class's, an
        // interface's), whose call the route takes as the access's (`D.m!()`,
        // O-42: present, so the assertion holds); any other (an optional
        // member, which the call reads as a value) is called as the call of
        // the asserted member is (`o.m!(…)`, I-395): through the `!`s
        // around the access.
        // (A class's optional method its call reads as its property's
        // value, which a write may have made `undefined` (`own_calls`,
        // I-387), is no method the `!` proves present: through the `!`s.)
        // (A failure of the question, `Err`, is the route's walk's again,
        // which raises it: no method proven present, the `!` kept.)
        let present_method = (self.is_class_method(access)
            && matches!(self.reads_own_property(access), Ok(false)))
            || self.names_interface_method(access)
            || self.groups_call_methods(access);
        let operand = if asserted && !present_method {
            self.asserted_access(access)
        } else {
            access
        };
        let cast = self.expression_facts(node)?.ty;
        let mut member = self.expression_facts(access)?.ty;
        if asserted {
            member = self.checker.get_non_nullable_type(member);
        }
        // (A question after the check, with its own instantiation count.)
        // (The call binds its arguments as JavaScript does, past the
        // parameters below, so a rest parameter's form, row
        // `rest-and-overrides`, is no question of it: TypeScript's
        // assignability, its parameters taken below, D-919.)
        self.checker.begin_query();
        if !self.checker.is_type_assignable_to(member, cast) {
            return Some(CastCall::Unproven { access, cast });
        }
        // The call resolved to one signature of the cast's type, an
        // instance of a generic one (I-395).
        let Some((call, cast_signature)) = self.cast_call_signature(node) else {
            return Some(CastCall::Unrelated { access });
        };
        // (Of the member's value the call calls: a `?.` call's of no
        // `undefined`, `(c?.m as F | undefined)?.(1)`.)
        let callable = self.checker.get_non_nullable_type(member);
        let Some(signature) = self.member_signature_for(callable, cast_signature) else {
            return Some(CastCall::Unrelated { access });
        };
        // Assignability compares a method's parameters both ways (the
        // cast's signature declared by a method, `relater.go`'s
        // `strictVariance`): the member must take each of the cast's, or
        // the cast is no proof (row `method-parameter-variance`, O-23) and
        // one the run time checks, of a function type it tests only in
        // part (row `cast-targets`, D-919).
        if !self.takes_parameters_of(signature, cast_signature) {
            return Some(CastCall::Unproven { access, cast });
        }
        // A function a property holds may take more parameters than its
        // declared type says (TypeScript assigns `(x, y?) => …` to `(x) =>
        // …`), and JavaScript passes it every argument: a call passing
        // arguments past the declared parameters, or a spread, calls the
        // cast's value, which passes them all (I-395).
        // (A union's member that some values have as a method and others
        // hold in a property is the member's dispatched call, each
        // property's function called through the cast's signature, with
        // every argument, I-416.)
        let mut fields_at = None;
        match self.member_kind(access) {
            MemberKind::Method => {}
            MemberKind::Property if self.passes_past_parameters(call, signature) => {
                return Some(CastCall::Value);
            }
            MemberKind::Property => {}
            MemberKind::Mixed if self.passes_past_parameters(call, signature) => {
                fields_at = Some(cast_signature);
            }
            MemberKind::Mixed => {}
        }
        let ret = self.checker.get_return_type_of_signature(signature);
        Some(CastCall::View(CastCallView {
            cast: node,
            operand,
            signature,
            ret,
            fields_at,
        }))
    }

    /// Whether a `!` stands between the cast `node` and the member access
    /// its call calls (`(d.m! as F)?.()`), which asserts the member's value
    /// present (O-42).
    pub(super) fn cast_asserts_member(&self, node: Node) -> bool {
        self.cast_callee_access(node)
            .is_some_and(|(_, asserted)| asserted)
    }

    /// The member access a call through the cast `node` calls, where the
    /// call is the member's own call ([`Self::cast_call_view`]): the
    /// access, or the `!` around an optional member's.
    pub(super) fn viewed_cast_member(&mut self, node: Node) -> Option<Node> {
        self.cast_call_view(node).map(|view| view.operand)
    }

    /// The outermost of the `!`s directly around the member access
    /// `access` (in parentheses too: `(o.m)!!`), the access where none is.
    /// Up the source: bounded by its depth.
    fn asserted_access(&self, access: Node) -> Node {
        let ast = self.ast;
        let mut asserted = access;
        let mut up = access;
        loop {
            let parent = up.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression => up = parent,
                SyntaxKind::NonNullExpression => {
                    up = parent;
                    asserted = parent;
                }
                _ => return asserted,
            }
        }
    }

    /// The signature the call (or the tagged template) whose callee is the
    /// cast `node` (under the wrappers the call steps through) resolved to,
    /// as the check recorded it: one of the cast's type's call signatures
    /// (of several, the overload the arguments chose), the instance at the
    /// call's type arguments of a generic one. `None` where `node` is no
    /// call's callee or the call resolved to no signature of no type
    /// parameters (a defence: a call's signature is an instance).
    fn cast_call_signature(&mut self, node: Node) -> Option<(Node, SignatureId)> {
        let call = self.callee_call(node)?;
        // (The checker's record: while the call is lowered as the member's,
        // `expression_facts` reads the member's signature.)
        let signature = self.checker.typed_facts().expression(call)?.signature?;
        self.checker
            .sig(signature)
            .type_parameters
            .is_empty()
            .then_some((call, signature))
    }

    /// The call (or the tagged template) whose callee is `node`, under the
    /// wrappers the call's route steps through (parentheses, `satisfies`,
    /// `!`s and casts: `((C.m as F) satisfies G)()`); `None` where `node`
    /// is no call's callee. Up the source: bounded by its depth.
    fn callee_call(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut callee = node;
        loop {
            let parent = callee.parent(ast);
            let wraps = match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression => true,
                SyntaxKind::SatisfiesExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression => parent.expression(ast) == callee,
                _ => false,
            };
            if !wraps {
                break;
            }
            callee = parent;
        }
        let call = callee.parent(ast);
        let called = match call.kind(ast) {
            SyntaxKind::CallExpression => call.expression(ast) == callee,
            // (A tagged template is a call of its tag, `templates`.)
            SyntaxKind::TaggedTemplateExpression => call.tag(ast) == callee,
            _ => false,
        };
        called.then_some(call)
    }

    /// What the member access `access` names: a method (of its symbol's
    /// flags, a class's, an interface's, one its receiver's values all have
    /// as a method, or a union's member every declaration of which is a
    /// method), which is the function it declares; a property, which holds
    /// a function; or, of a union, a method of some values and a property
    /// of others. As many looks as the member's declarations.
    fn member_kind(&mut self, access: Node) -> MemberKind {
        let symbol = self.expression_facts(access).and_then(|facts| facts.symbol);
        let flagged = symbol.is_some_and(|symbol| {
            self.checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::METHOD)
        });
        if flagged
            || self.is_class_method(access)
            || self.names_interface_method(access)
            || self.groups_call_methods(access)
        {
            return MemberKind::Method;
        }
        let ast = self.ast;
        let (mut methods, mut others) = (0usize, 0usize);
        if let Some(symbol) = symbol {
            for declaration in self.checker.sym(symbol).declarations.iter() {
                if matches!(
                    declaration.kind(ast),
                    SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature
                ) {
                    methods = methods.saturating_add(1);
                } else {
                    others = others.saturating_add(1);
                }
            }
        }
        match (methods, others) {
            (0, _) => MemberKind::Property,
            (_, 0) => MemberKind::Method,
            _ => MemberKind::Mixed,
        }
    }

    /// Whether the call `call` passes arguments past the parameters of
    /// `signature` (of no rest parameter), or a spread, which may.
    fn passes_past_parameters(&mut self, call: Node, signature: SignatureId) -> bool {
        let ast = self.ast;
        let arguments = self.call_arguments(call);
        let spread = arguments.iter().any(|argument| {
            argument
                .written()
                .is_some_and(|written| written.kind(ast) == SyntaxKind::SpreadElement)
        });
        let rest = self
            .checker
            .has_effective_rest_parameter_exported(signature);
        let takes = self.checker.get_parameter_count(signature);
        spread || (!rest && usize::try_from(takes).is_ok_and(|takes| arguments.len() > takes))
    }

    /// The call signature of the member's type `member` that TypeScript's
    /// assignability of `member` to the cast's type relates to the cast's
    /// `cast_signature` (`signaturesRelatedTo`: the first of the member's
    /// that `compareSignaturesRelated` takes), instantiated in its context
    /// where it is generic (`instantiateSignatureInContextOf`, as the
    /// relation instantiates it): the signature the member's own call is
    /// bound by, its type arguments the instantiation's. As many relations
    /// as the member's signatures.
    fn member_signature_for(
        &mut self,
        member: TypeId,
        cast_signature: SignatureId,
    ) -> Option<SignatureId> {
        let signatures = self
            .checker
            .get_signatures_of_type_exported(member, SignatureKind::CALL);
        signatures.into_iter().find_map(|signature| {
            let signature = if self.checker.sig(signature).type_parameters.is_empty() {
                signature
            } else {
                self.checker.instantiate_signature_in_context_of(
                    signature,
                    cast_signature,
                    crate::prelude::InferenceContextId::NIL,
                    None,
                )
            };
            self.checker
                .is_signature_assignable_to(signature, cast_signature, false)
                .then_some(signature)
        })
    }

    /// Whether the member's signature `signature` takes every parameter of
    /// the cast's `cast_signature`: at each of the cast's positions the
    /// cast's type is assignable to the member's (contravariance, as
    /// `strictFunctionTypes` compares function types). A position past the
    /// member's parameters (of no rest) is the arity's question
    /// (`lower_cast_viewed_call`). As many queries as the cast's parameters.
    pub(super) fn takes_parameters_of(
        &mut self,
        signature: SignatureId,
        cast_signature: SignatureId,
    ) -> bool {
        let takes = self.checker.get_parameter_count(signature);
        let rest = self
            .checker
            .has_effective_rest_parameter_exported(signature);
        let count = self.checker.get_parameter_count(cast_signature);
        (0..count)
            .filter(|position| rest || *position < takes)
            .all(|position| {
                let given = self.checker.get_type_at_position(cast_signature, position);
                let taken = self.checker.get_type_at_position(signature, position);
                // (The program's: a parameter's own methods and callbacks
                // compared as rows `method-parameter-variance` and
                // `callback-return-variance` do, D-919; and no member that the
                // cast's leaves out taken for declared, O-992, D-2062.)
                self.checker.is_cast_proven(given, taken)
            })
    }

    /// The member access under the cast callee `node` (`(C.m as F)(…)`),
    /// through casts, `satisfies` and `!`s in any order (`((C.m satisfies
    /// F)! as G)`), none of which changes what JavaScript calls or its
    /// receiver, and whether a `!` is among them; `None` where `node` is no
    /// cast or the operand under them no member access. Down the source:
    /// bounded by its size.
    fn cast_callee_access(&self, node: Node) -> Option<(Node, bool)> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
        ) {
            return None;
        }
        let mut asserted = false;
        let mut operand = skip_parentheses(ast, node.expression(ast));
        loop {
            match operand.kind(ast) {
                SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression => {}
                SyntaxKind::NonNullExpression => asserted = true,
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    return Some((operand, asserted));
                }
                _ => return None,
            }
            operand = skip_parentheses(ast, operand.expression(ast));
        }
    }

    /// The refusal of the call through the cast callee `node` of a method
    /// (`(C.m as F)(…)`) that is neither of a type identical to the
    /// method's nor viewed as its call ([`Self::cast_call_view`]): where
    /// the method's type is not assignable to the cast's, or is only by its
    /// parameters compared both ways (O-23, D-919), the cast is one
    /// Submilli checks at run time (O-40), whose target the run time tests
    /// only in part (row `cast-targets`), refused as such a cast is; and,
    /// as a defence, a call of no signature of the cast's type that one of
    /// the member's relates to. `None` where the callee is no such cast: a field's
    /// function through a cast is called as the value it reads.
    pub(super) fn refuse_cast_method_callee(&mut self, node: Node) -> Option<Stop> {
        let kind = self.cast_call(node)?;
        let access = match kind {
            CastCall::View(_) | CastCall::Value => return None,
            CastCall::Unproven { access, .. } | CastCall::Unrelated { access } => access,
        };
        let symbol = self.expression_facts(access)?.symbol?;
        // (A method by its symbol's flags; of an unproven cast, a member
        // some value has as a method too, a union's, whose symbol
        // the checker makes a property, `(u.m as F)!()` of an `A | B` of
        // optional methods, I-439: the cast's refusal, not the unbound
        // method's of its operand's read.)
        let method = self
            .checker
            .sym(symbol)
            .flags
            .intersects(SymbolFlags::METHOD)
            || (matches!(kind, CastCall::Unproven { .. })
                && self.member_kind(access) != MemberKind::Property);
        if !method {
            return None;
        }
        match kind {
            CastCall::Unproven { cast, .. } => {
                let target = match self.lower_type_at(cast, node) {
                    Ok(target) => target,
                    Err(stop) => return Some(stop),
                };
                Some(self.refuse_untested_cast(node, cast, Untested::Callable(target)))
            }
            CastCall::Unrelated { .. } | CastCall::View(_) | CastCall::Value => {
                Some(self.refuse_kind(node))
            }
        }
    }

    /// Whether the cast `node` is to its operand's own type, by the
    /// checker's records of the two.
    pub(super) fn is_identity_cast(&self, node: Node) -> bool {
        let operand = skip_parentheses(self.ast, node.expression(self.ast));
        !self.getter_reads.contains_key(&operand)
            && crate::call_like::is_identity_cast(self.checker, self.ast, node)
    }
}

/// How a call through a cast of a member access is lowered
/// ([`Lowerer::cast_call`], I-340).
enum CastCall {
    /// As the member's own call, its result viewed as the cast's.
    View(CastCallView),
    /// A function a property holds, called with arguments past its declared
    /// parameters: the cast's value, called with every argument.
    Value,
    /// The member's type is not assignable to the cast's, or is only by its
    /// parameters compared both ways, which row `method-parameter-variance`
    /// rejects (O-23, D-919): a cast checked at run time (O-40), of a
    /// function type (row `cast-targets`).
    Unproven { access: Node, cast: TypeId },
    /// A defence: the call resolved to no signature of the cast's type, or
    /// to one no signature of the member's relates to, which TypeScript's
    /// assignability of the member's type to the cast's rules out (a call
    /// the checker resolved to no signature is its error's).
    Unrelated { access: Node },
}

/// A call through a cast of a member to a type its own is assignable to
/// ([`Lowerer::cast_call_view`], I-340): the member's call, whose result
/// is viewed as the cast's.
#[derive(Clone, Copy)]
pub(super) struct CastCallView {
    /// The cast, the call's callee out of parentheses.
    pub(super) cast: Node,
    /// The member access under the casts (any `!` around it stepped
    /// through, the call's route asserting nothing more of a method).
    pub(super) operand: Node,
    /// The member's one call signature, which the call is bound by.
    pub(super) signature: SignatureId,
    /// Its return type: the type of the member's call.
    pub(super) ret: TypeId,
    /// Where the member is a method of some of a union's values and a
    /// property of others and the call passes arguments past the member's
    /// parameters (I-416): the cast's signature, which a property's
    /// function is called through, with every argument, as JavaScript
    /// passes them (a method's call is bound by its declaration).
    pub(super) fields_at: Option<SignatureId>,
}

/// Adds the names of the type parameters `ty` names (its `TypeVar`s, a
/// declaration's signature form) to `named`.
fn named_type_parameters(ty: &Type, named: &mut BTreeSet<String>) {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if let Type::TypeVar(name) = ty {
            named.insert(name.clone());
        }
        submilli_front_end::type_size::for_each_child(ty, |child| pending.push(child));
    }
}

/// Whether `mangled` is the prelude's class `Map` or `Set`, whose values
/// the back end tests by their entries at the class's type arguments
/// (SUB-489).
pub(super) fn is_prelude_collection(mangled: &MangledName) -> bool {
    *mangled == submilli_front_end::mangle::prelude("Map")
        || *mangled == submilli_front_end::mangle::prelude("Set")
}

/// What [`Lowerer::walk_untested_part`] has found: the first part of each
/// kind, and what is left to walk.
#[derive(Default)]
struct UntestedParts {
    erased: Option<Type>,
    callable: Option<Type>,
    class_part: Option<Type>,
    instance: Option<Type>,
    /// The declarations walked, each once in each of its two forms.
    expanded: BTreeSet<(MangledName, bool)>,
    /// The types still to walk, each with whether it is a part of a
    /// declaration whose reference is concrete: the target, and the members
    /// of a declaration as its test compares them.
    roots: Vec<(Type, bool)>,
}

/// Whether `part`, of an intersection, is a primitive's type, or an
/// intersection with one (a brand).
fn is_primitive_part(part: &Type) -> bool {
    matches!(
        part.peel(),
        Type::Number
            | Type::NumberLiteral(_)
            | Type::NumberEnum { .. }
            | Type::BigInt
            | Type::BigIntLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::StringEnum { .. }
            | Type::TemplateLiteral { .. }
            | Type::Boolean
            | Type::BooleanLiteral(_)
    )
}

/// Whether `check`, a checked cast's test, is `target` with some object
/// types each an intersection with a class ([`Lowerer::with_class_tests`]):
/// of classes and one part more, `target` itself or without members, which
/// a class declares (whose the validator does not look up); or, of a
/// refinement, of its parts. The two are walked together, `depth` bounded by
/// the type limits.
pub(super) fn tests_classes_of(check: &Type, target: &Type, depth: u32) -> bool {
    if check == target {
        return true;
    }
    if depth > MAX_TYPE_DEPTH {
        return false;
    }
    let below = depth.saturating_add(1);
    match (check, target) {
        (Type::Intersection(parts), Type::Refined { original, ty }) => {
            tests_each_part(parts, &[&**original, &**ty], below, is_class_test)
        }
        (Type::Intersection(parts), Type::Intersection(targets)) => {
            let targets: Vec<&Type> = targets.iter().collect();
            tests_each_part(parts, &targets, below, |_| false)
        }
        (Type::Union(checks), Type::Refined { .. } | Type::Intersection(_)) => checks
            .iter()
            .all(|check| tests_classes_of(check, target, below)),
        (Type::Intersection(parts), Type::Object { .. }) => {
            let mut others = parts.iter().filter(|part| !is_class_test(part));
            let (Some(rest), None) = (others.next(), others.next()) else {
                return false;
            };
            parts.len() > 1 && tests_members_of(rest, target, below)
        }
        (
            Type::Alias {
                mangled,
                package,
                name,
                args,
                ty: check,
            },
            Type::Alias {
                mangled: target_mangled,
                package: target_package,
                name: target_name,
                args: target_args,
                ty: target,
            },
        ) => {
            (mangled, package, name, args)
                == (target_mangled, target_package, target_name, target_args)
                && tests_classes_of(check, target, below)
        }
        (Type::Array(check), Type::Array(target))
        | (Type::Readonly(check), Type::Readonly(target)) => tests_classes_of(check, target, below),
        (Type::Tuple(check), Type::Tuple(target)) => {
            check.optional == target.optional
                && check.variadic == target.variadic
                && check.elements.len() == target.elements.len()
                && check
                    .elements
                    .iter()
                    .zip(&target.elements)
                    .all(|(check, target)| tests_classes_of(check, target, below))
        }
        (
            Type::Object { fields: checks, .. },
            Type::Object {
                fields: targets, ..
            },
        ) => checks.len() == targets.len() && tests_members_of(check, target, depth),
        // (A union keeps its members in an order of their own: each of one
        // has one of the other.)
        (Type::Union(checks), Type::Union(targets)) => {
            let others: BTreeSet<&Type> = targets.iter().collect();
            let same: BTreeSet<&Type> = checks.iter().collect();
            checks
                .iter()
                .filter(|check| !others.contains(check))
                .all(|check| {
                    targets
                        .iter()
                        .filter(|target| !same.contains(target))
                        .any(|target| tests_classes_of(check, target, below))
                })
        }
        _ => false,
    }
}

/// Whether each of `targets` is tested by one of `parts`, and each of
/// `parts` tests one of them or is `other`. Each pair is compared once, so
/// that a nested intersection's are.
fn tests_each_part(
    parts: &[Type],
    targets: &[&Type],
    depth: u32,
    other: impl Fn(&Type) -> bool,
) -> bool {
    let mut untested: BTreeSet<usize> = (0..targets.len()).collect();
    let mut all = true;
    for part in parts {
        let mut tests = false;
        for (index, target) in targets.iter().enumerate() {
            if tests_part_of(part, target, depth) {
                tests = true;
                untested.remove(&index);
            }
        }
        all &= tests || other(part);
    }
    all && untested.is_empty()
}

/// Whether `part`, of the intersection that tests a refinement, tests
/// `target`, its original or its type, or a part of it.
fn tests_part_of(part: &Type, target: &Type, depth: u32) -> bool {
    // (An object type's part may have fewer members than the target it is a
    // part of; what is no object type is tested as a whole.)
    let tests = |target: &Type| match (part, target) {
        (Type::Object { .. }, Type::Object { .. }) => tests_members_of(part, target, depth),
        _ => tests_classes_of(part, target, depth),
    };
    tests(target)
        || matches!(target.peel(), Type::Intersection(targets) if targets.iter().any(tests))
}

/// Whether each member of the object type `check` is one of `target`'s,
/// tested as [`tests_classes_of`] says, beside the same index signatures;
/// of another type, whether the two are one.
fn tests_members_of(check: &Type, target: &Type, depth: u32) -> bool {
    let (
        Type::Object {
            fields: checks,
            index,
            more_indexes,
        },
        Type::Object {
            fields: targets,
            index: target_index,
            more_indexes: target_indexes,
        },
    ) = (check, target)
    else {
        return check == target;
    };
    let below = depth.saturating_add(1);
    index == target_index
        && more_indexes == target_indexes
        && checks.iter().all(|(name, check)| {
            targets.get(name).is_some_and(|target| {
                check.optional == target.optional && tests_classes_of(&check.ty, &target.ty, below)
            })
        })
}

/// Whether `part`, of an intersection a cast tests, is a class, or classes
/// that a value is an instance of each or of one of.
fn is_class_test(part: &Type) -> bool {
    match part.peel() {
        Type::ClassRef { .. } => true,
        Type::Union(parts) | Type::Intersection(parts) => parts.iter().all(|part| {
            matches!(part.peel(), Type::ClassRef { .. })
                || matches!(part.peel(), Type::Intersection(parts)
                    if parts.iter().all(|part| matches!(part.peel(), Type::ClassRef { .. })))
        }),
        _ => false,
    }
}

/// The values `values` of the enum type `key` as a test of a declaration's
/// member writes them: of a whole enum, under its name, as a cast's check
/// does ([`check_of`]), so that a failed test of an interface's member, a
/// class's field or a map's value names the enum too (I-1015). `values` as
/// they are for one member of an enum, and past the type limits.
pub(super) fn named_values(key: &Type, values: Type) -> Type {
    let (Type::NumberEnum {
        mangled,
        package,
        name,
        member: None,
    }
    | Type::StringEnum {
        mangled,
        package,
        name,
        member: None,
    }) = key
    else {
        return values;
    };
    let named = Type::Alias {
        mangled: mangled.clone(),
        package: package.clone(),
        name: name.clone(),
        args: Vec::new(),
        ty: Box::new(values),
    };
    if submilli_front_end::type_size::check(&named).is_ok() {
        return named;
    }
    match named {
        Type::Alias { ty, .. } => *ty,
        other => other,
    }
}

/// The type a checked cast to `target` tests its value against: `target`
/// with each whole enum an alias of its name for the union of its members'
/// values, which `values` gives, so that a failed test names the enum and
/// not its values (upstream's `reduce_enums_to_members`). `target` itself
/// where that is beyond the type limits: its test is the same.
pub(super) fn check_of(target: &Type, values: &mut dyn FnMut(&Type) -> Option<Type>) -> Type {
    let limits = TypeLimits::default();
    with_enums_by_values(target, 1, values, &mut limits.budget()).unwrap_or_else(|| target.clone())
}

/// [`check_of`] of the part `ty` at `depth`, which the type limits bound;
/// `None` past them, and for an enum of no known values.
fn with_enums_by_values(
    ty: &Type,
    depth: u32,
    values: &mut dyn FnMut(&Type) -> Option<Type>,
    budget: &mut TypeBudget<'_>,
) -> Option<Type> {
    let below = depth.checked_add(1)?;
    match ty {
        Type::NumberEnum {
            mangled,
            package,
            name,
            member: None,
        }
        | Type::StringEnum {
            mangled,
            package,
            name,
            member: None,
        } => {
            let values = values(ty)?;
            budget.charge(depth).ok()?;
            budget.charge_copy(&values, below).ok()?;
            Some(Type::Alias {
                mangled: mangled.clone(),
                package: package.clone(),
                name: name.clone(),
                args: Vec::new(),
                ty: Box::new(values),
            })
        }
        Type::Alias {
            mangled,
            package,
            name,
            args,
            ty: body,
        } => {
            budget.charge(depth).ok()?;
            for arg in args {
                budget.charge_copy(arg, below).ok()?;
            }
            Some(Type::Alias {
                mangled: mangled.clone(),
                package: package.clone(),
                name: name.clone(),
                args: args.clone(),
                ty: Box::new(with_enums_by_values(body, below, values, budget)?),
            })
        }
        // (A union names an enum of its own members already, and
        // `Type::union` would take the alias apart.)
        // (Nor an intersection's, whose test is of the enum itself.)
        Type::Union(_) | Type::Intersection(_) => {
            budget.charge(depth).ok()?;
            map_children(ty, |part| match part.peel() {
                Type::NumberEnum { .. } | Type::StringEnum { .. } => {
                    budget.charge_copy(part, below).map_err(|_| ())?;
                    Ok(part.clone())
                }
                _ => with_enums_by_values(part, below, values, budget).ok_or(()),
            })
            .ok()
        }
        Type::Object { .. } | Type::Array(_) | Type::Readonly(_) | Type::Tuple(_) => {
            budget.charge(depth).ok()?;
            map_children(ty, |part| {
                with_enums_by_values(part, below, values, budget).ok_or(())
            })
            .ok()
        }
        _ => {
            budget.charge_copy(ty, depth).ok()?;
            Some(ty.clone())
        }
    }
}

/// The help of the row that refuses a checked cast whose part `untested`
/// the back end cannot test (O-40), and a note of the repairs: of a cast,
/// and of the casts the runtime makes itself (a package's `finalizer`
/// argument, a `run` argument of a `@functions/` package, INT-134).
pub(super) fn untested_texts(untested: &Untested) -> (String, String) {
    match untested {
        Untested::Erased(part) => (
            "Submilli tests a cast at run time (the operator's O-40), and no run-time \
             test tells a value of a type computed from type parameters or of a \
             utility type (row `cast-erased`)"
                .to_string(),
            format!(
                "`{part}` has no run-time test: cast to the type the value has at run \
                 time (its object, array or primitive type), or test the value with \
                 `typeof`, `in` or a type guard"
            ),
        ),
        Untested::Callable(part) => callable_texts(&part.to_string()),
        Untested::Class(part) => (
            "Submilli tests a cast at run time (the operator's O-40), and the run time \
             tests a class by its `instanceof` and, at type arguments, by the fields \
             that name its type parameters: beside a primitive it tests the primitive \
             alone, and a type argument no field names is not tested (row \
             `cast-targets`)"
                .to_string(),
            format!(
                "`{part}` is tested only in part: cast to the class alone, at type \
                 arguments its fields name, or test the value with `instanceof` and its \
                 fields with `typeof` or a type guard"
            ),
        ),
        Untested::Instance(reference) => (
            "Submilli tests a cast at run time (the operator's O-40), and the run-time \
             test of an interface's instance at type parameters is one for every \
             instantiation (row `cast-erased`)"
                .to_string(),
            format!(
                "the test of `{reference}` admits no primitive, collection or host value \
                 that satisfies an instance: cast to the instance the call passes (with \
                 the type arguments written), or test the value with `typeof` or a type \
                 guard"
            ),
        ),
    }
}

/// The error of the check `what` the run time cannot make.
fn untested_message(what: &str) -> String {
    format!("{what} cannot be checked at run time")
}

/// The texts of [`untested_texts`] of the function or the interface of a
/// method `part`.
fn callable_texts(part: &str) -> (String, String) {
    (
        "Submilli tests a cast at run time (the operator's O-40), and the run time \
         tests a function only by how many arguments it takes and a method only by \
         its name (row `cast-targets`)"
            .to_string(),
        format!(
            "`{part}` is tested only in part: cast to a type of data (an object of \
             fields, an array, a primitive), and keep functions in values whose type \
             the program gives them where it makes them"
        ),
    )
}

/// What of a checked cast's target the back end cannot test, by the row
/// that refuses it.
#[derive(Clone)]
pub(super) enum Untested {
    /// A type computed from type parameters, a utility's application or a
    /// string mapping (row `cast-erased`): that part.
    Erased(Type),
    /// A class beside other parts of an intersection or a refinement, or
    /// at type arguments its fields (and its bases') do not all name (row
    /// `cast-targets`): that class.
    Class(Type),
    /// A function type, or an interface of an object's shape with a method
    /// or a signature (row `cast-targets`): that part. (`TextEncoder` and
    /// `TextDecoder`, which the back end tested as any object, are classes
    /// since SUB-2582, INT-123.)
    Callable(Type),
    /// An interface's instance at type parameters that a primitive, a
    /// collection or a host value may satisfy (I-116; row `cast-erased`:
    /// its test depends on type parameters erased at run time).
    Instance(Type),
}

impl Untested {
    /// The code of the row that rejects a cast for such a part.
    pub(super) fn code(&self) -> Stc {
        match self {
            Untested::Erased(_) | Untested::Instance(_) => Stc::ErasedCast,
            Untested::Class(_) | Untested::Callable(_) => Stc::UntestedCast,
        }
    }
}

/// What a member a call through a cast calls is ([`Lowerer::member_kind`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum MemberKind {
    /// A method: the function it declares.
    Method,
    /// A property, which holds a function.
    Property,
    /// Of a union, a method of some values and a property of others.
    Mixed,
}
