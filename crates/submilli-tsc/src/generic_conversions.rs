//! The generic function values whose type arguments cannot reach them (row
//! `generic-value-conversions`, the operator's O-141, D-314; INT-048,
//! D-325): one rule of the layer after the check (D-231), which only adds
//! its errors (STC0036) in `submilli` mode, and the reading of a generic
//! value's conversion that the lowering shares with it.
//!
//! The runtime passes a generic function its type arguments at each call
//! and tests them (`InstantiateFunction`, `CallClosure.type_args`): where
//! a generic function value reaches a call that has none to pass, the
//! function runs with poisoned ones (upstream's back end), and a body that
//! tests one of its type parameters throws. TypeScript accepts such
//! programs; until upstream runs them as erased instances (SUB-2406,
//! INT-047), the forms the row names are rejected here, each with its
//! repair:
//!
//! - **G1**, a generic function inside a value (an object's property or
//!   method, an array's element, a union's member, a function's parameter
//!   or result, a type argument) where the type that receives the value
//!   holds a function type of no type parameters there;
//! - **G2**, a generic function at a generic function type whose type
//!   parameters differ by position (count, order or bounds), at the
//!   value's root or inside it;
//! - **G3**, a generic method that overrides a method of no type
//!   parameters;
//! - **G4**, a generic function or method at a type of several call
//!   signatures of no type parameters (an interface's overloads, an
//!   intersection of function types), or a generic method that implements
//!   an interface's method of no type parameters;
//! - a call in an optional chain of a value of a generic function type
//!   (the contract's chain call has no type arguments);
//! - a call of a value of a union type with a generic member (the
//!   runtime cannot tell which member to pass them to), but a conditional
//!   that chooses between functions in the call itself, which the
//!   lowering instantiates in its generic branch;
//! - a generic iterator the host reads: a spread or an array pattern of a
//!   value whose `[Symbol.iterator]` is generic.
//!
//! What the runtime runs exactly is no part of the rule: a generic value
//! converted at its root to a plain function type (`InstantiateFunction`
//! at TypeScript's own type arguments, INT-038), to an interface of one
//! call signature, to a union of function types (at the member TypeScript
//! relates it to), or at a generic type of its own type parameters by
//! position, which [`root_conversion`] reads for the rule and the lowering
//! alike.
//!
//! Where a value flows is TypeScript's ([`slot_type`]): the expression's
//! contextual type (an argument's parameter, an annotated initializer, an
//! assignment's target, a return, a default, a cast's type), or the type
//! of what holds it, which TypeScript wrote from it and may have reduced
//! to another. The walk of a value's type against that slot ([`Walk`])
//! pairs what TypeScript's relation pairs: properties by name, index
//! signatures, call signatures' parameters (the receiving side's, which
//! the value's function receives) and results, type arguments of one
//! generic type by their variances, union members with the member the
//! relation relates them to. It decides nothing of assignability, which
//! the checker decided (a flow it rejected is its error's); it finds the
//! row's pairs. Each pair explored in full is kept for every later flow,
//! a pair whose recursion identity recurs on the path as the checker's
//! `isDeeplyNestedType` stops it is taken as related, and the program's
//! walks share one budget (`MAX_DEPTH`, `MAX_NESTING`, `PROGRAM_BUDGET`):
//! a pair past them goes unreported: the lowering refuses such a flow of
//! a value whose type holds a generic function type below its root, by
//! the tree's own types (`generic_values::check_nested_generic_flow`,
//! INT-049), and a prelude method's type argument is unobservable at the
//! pin (I-234). An argument whose parameter names its callee's type
//! parameters is received through their bounds too ([`through_bounds`],
//! I-232): the callee's body reads it there.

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

pub(crate) mod higher_order;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::hash::Hash;
use std::rc::Rc;

use crate::diagnostic::{Diagnostic, Stc};
use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::mangle;

use crate::ast::{Ast, get_source_file_of_node};
use crate::frontend::diagnosticwriter::FileLike;
use crate::global_scope::{GLOBALS_FILE, INTERNAL_FILE, LIBRARY_DIRECTORY, is_library_file};
use crate::prelude::{
    Checker, ContextFlags, Node, ObjectFlags, SignatureId, SignatureKind, SymbolFlags, SymbolId,
    SyntaxKind, TypeData, TypeFlags, TypeId, UnionReduction, VarianceFlags,
    get_containing_function,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::{get_text_of_node, get_token_pos_of_node};
use crate::sources::{Files, literal_text, text_of};
use crate::type_parts::union_members;
use higher_order::BranchInstances;

/// How deep a walk goes in a type, at most.
const MAX_DEPTH: usize = 64;

/// How deep [`Rule::holds`] goes in a type, at most: the contract's type
/// nesting limit (`MAX_TYPE_DEPTH`), as its walk is iterative and each
/// type it explores in full is kept, so a type of no generic function
/// nested past [`MAX_DEPTH`] is known to hold none (a flow of plain data
/// that deep is no undecided one).
const HOLDS_MAX_DEPTH: usize = submilli_front_end::compiler_limits::MAX_TYPE_DEPTH as usize;

/// How many times a type of one recursion identity may recur on a walk's
/// path, by newer instantiations: the checker's `isDeeplyNestedType` (three,
/// its `maxDepth`), past which TypeScript's relation takes the pair as
/// related (`Maybe`) and the walk stops.
const MAX_NESTING: i32 = 3;

/// How many pairs and types (each with what it fans out to) all the walks
/// of one program explore, at most; past it the rule walks nothing more
/// (a pair it misses is the lowering's refusal, I-234).
const PROGRAM_BUDGET: usize = 1 << 20;

/// The STC0036 errors of the caller's sources, in the caller's order and
/// by position in each.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    let mut rule = Rule::with_memo(checker, ast, WalkMemo::default());
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        let mut found: Vec<(i32, i32, Finding)> = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if rule.checker.out_of_work() {
                break;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if let Some((at, finding)) = rule.finding(node) {
                found.push((
                    get_token_pos_of_node(ast, at, root, false),
                    at.end(ast),
                    finding,
                ));
            }
        }
        found.sort_by_key(|(start, end, _)| (*start, *end));
        for (start, end, finding) in found {
            let (message, help) = rule.message(&finding);
            diagnostics.push(
                Diagnostic::stc(
                    Stc::GenericFunctionValue,
                    files.span(root, start, end)?,
                    message,
                )
                .with_notes(help),
            );
        }
    }
    Ok(diagnostics)
}

/// A form the row rejects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rejection {
    /// G1: the generic function type `generic` inside the value is
    /// received as the function type `plain`, of no type parameters; also
    /// `Array.from` or `Object.assign` at another function type
    /// ([`Rule::ruled_set_received`], the lowering's alone).
    Nested { generic: TypeId, plain: TypeId },
    /// G2: the generic function type `generic` is received as the generic
    /// function type `other`, whose type parameters differ by position.
    OtherPositions { generic: TypeId, other: TypeId },
    /// G4: the generic function type `generic` is received as `slot`, of
    /// several call signatures.
    Overloads { generic: TypeId, slot: TypeId },
    /// G1 through a bound (I-232): the generic function type `generic`
    /// inside the value (or the value's own) is received by the parameter
    /// of the type `declared`, which names its callee's type parameters,
    /// as the function type `plain` of no type parameters that their
    /// bounds hold there: the callee's body calls it through them.
    Bound {
        generic: TypeId,
        plain: TypeId,
        declared: TypeId,
    },
}

/// What the rule found at a node.
#[derive(Clone, Copy, Debug)]
enum Finding {
    /// A value of the type `value` received as `slot`.
    Flow {
        value: TypeId,
        slot: TypeId,
        rejection: Rejection,
    },
    /// G3 (or G2): the generic method `method` overrides the method of its
    /// name of the class `owner`, which differs from it so.
    Override {
        method: Node,
        owner: TypeId,
        mismatch: Mismatch,
    },
    /// G4 (or G2): the generic method `method` implements the method of its
    /// name of the interface `interface`, which differs from it so.
    Implements {
        method: Node,
        interface: TypeId,
        mismatch: Mismatch,
    },
    /// A call in an optional chain of a value of the generic function type
    /// `callee`.
    ChainCall { callee: TypeId },
    /// A call of a value of the union type `callee`, which has the generic
    /// member `generic`.
    UnionCallee { callee: TypeId, generic: TypeId },
    /// The iterator of a value of the type `iterated` is generic, and the
    /// host reads it.
    HostIterator { iterated: TypeId },
    /// A call whose generic result `result` TypeScript infers from a
    /// generic argument is held as a generic value: its type arguments
    /// are free at the call (`higher_order`, D-347).
    HeldResult { result: TypeId },
    /// A call held at the generic function type `generic`, whose own type
    /// parameters its type arguments name (D-347).
    HeldAtGeneric { generic: TypeId },
}

/// Whether a generic method overrides or implements the method it
/// differs from.
#[derive(Clone, Copy, Debug)]
enum Role {
    Overrides,
    Implements,
}

/// How a generic method differs from the method it overrides or
/// implements.
#[derive(Clone, Copy, Debug)]
enum Mismatch {
    /// That method has no type parameters.
    Plain,
    /// That method's type parameters differ by position.
    OtherPositions,
}

/// How a value of a generic function type flows at its root, as the
/// checker reads the expression ([`root_conversion`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RootConversion {
    /// To no function type (or its own type): passed as it is, or nowhere.
    None,
    /// To `member`, a member of the slot (or the slot), a plain function
    /// type of the one call signature `signature`: instantiated there.
    Instantiate {
        member: TypeId,
        signature: SignatureId,
    },
    /// To `member`, a generic function type of the value's type parameters
    /// by position: passed as it is.
    Same { member: TypeId },
    /// A form the row rejects.
    Rejected(Rejection),
    /// To the union `slot` of function types the value is assignable to
    /// more than one of: no one instance is what the program means.
    Ambiguous { slot: TypeId },
    /// To the function type `slot` the value is not assignable to: the
    /// checker's error, which covers it, no conversion of the tree's.
    Unrelated { slot: TypeId },
}

/// What a walk of a value's pairs found ([`Rule::walk_outcome`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Walked {
    /// No form of the row.
    Clean,
    /// A form of the row.
    Found(Rejection),
    /// None within the walk, which its depth or the program's budget cut
    /// short ([`MAX_DEPTH`], [`PROGRAM_BUDGET`]): undecided.
    Cut,
}

/// What the rule's walks keep for every later walk of one program: the
/// rule's own, or the lowering's ([`flow_outcome`]).
pub(crate) struct WalkMemo {
    walked: FxHashMap<(TypeId, TypeId), Walked>,
    clean: FxHashSet<(TypeId, TypeId)>,
    holds: FxHashMap<TypeId, Holds>,
    budget: usize,
    positions: ArgumentPositions,
    /// [`Rule::refuses_ruled_sets`].
    refuses_ruled_sets: bool,
    /// [`Rule::host_types`].
    host_types: HostTypes,
}

/// What [`Rule::holds`] reads of a type of the runtime's own (the
/// prelude's, an array or a tuple, one of a `submilli:` module).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HostTypes {
    /// Its members too, as of any type: a generic method of it is received
    /// as what the type at the other side declares (I-234's `map`).
    Members,
    /// Its type arguments alone: its own generic methods are the host's,
    /// whose type arguments nothing observes (I-234), so it holds a script's
    /// generic function only as one of them.
    TypeArguments,
}

/// How many pairs and types one of the lowering's questions may explore
/// ([`WalkMemo::for_one_flow`]): each flow its own budget, so no flow is
/// refused for the work of others (what is explored in full stays kept for
/// every later one).
const FLOW_BUDGET: usize = 1 << 18;

/// How many answers of the assignability the walk may meet, below the 16
/// million that the checker keeps (`checkTypeRelatedToEx`'s `relationCount`):
/// past them it takes each question of two object types for one too complex,
/// and writes both types out to say so, which the walk of two unions of
/// thousands of members asks by the million (HRD-001). So far below that what
/// such a walk asks is well within the program's work (`checker::work`), which
/// it would end otherwise (HRD-002).
const MAX_ANSWERS: i32 = 10_000_000;

impl WalkMemo {
    /// The lowering's, whose walks find [`Rule::ruled_set_received`] too.
    pub(crate) fn of_the_lowering() -> Self {
        WalkMemo {
            refuses_ruled_sets: true,
            ..WalkMemo::default()
        }
    }

    /// The lowering's for what a value may hold ([`may_hold_generic`]): of
    /// the types of the runtime's own, what the tree's types say of them
    /// (`generic_values::may_hold_generic`).
    pub(crate) fn of_held_values() -> Self {
        WalkMemo {
            host_types: HostTypes::TypeArguments,
            ..WalkMemo::default()
        }
    }

    /// This memo with a budget of its own for one question.
    fn for_one_flow(mut self) -> Self {
        self.budget = FLOW_BUDGET;
        self
    }
}

impl Default for WalkMemo {
    fn default() -> Self {
        WalkMemo {
            walked: FxHashMap::default(),
            clean: FxHashSet::default(),
            holds: FxHashMap::default(),
            budget: PROGRAM_BUDGET,
            positions: ArgumentPositions::default(),
            refuses_ruled_sets: false,
            host_types: HostTypes::Members,
        }
    }
}

impl<'c, 'a, 's> Rule<'c, 'a, 's> {
    fn with_memo(checker: &'c mut Checker<'a>, ast: &'s Ast, memo: WalkMemo) -> Self {
        Rule {
            checker,
            ast,
            walked: memo.walked,
            clean: memo.clean,
            holds: memo.holds,
            budget: memo.budget,
            positions: memo.positions,
            refuses_ruled_sets: memo.refuses_ruled_sets,
            host_types: memo.host_types,
            branches: BranchInstances::default(),
            held_walks: higher_order::HeldWalks::default(),
        }
    }

    fn into_memo(self) -> WalkMemo {
        WalkMemo {
            walked: self.walked,
            clean: self.clean,
            holds: self.holds,
            budget: self.budget,
            positions: self.positions,
            refuses_ruled_sets: self.refuses_ruled_sets,
            host_types: self.host_types,
        }
    }
}

/// What the rule's walk finds of the value of the expression `node`
/// (a flow's leaf, of no generic function type of its own: a root is
/// [`root_conversion`]'s) where it flows, at its slot and through its
/// callee's bounds: the lowering's reading (`generic_values`), which
/// refuses a flow the walk could not decide (I-234, D-329), with the
/// lowering's own memo.
pub(crate) fn flow_outcome(
    checker: &mut Checker<'_>,
    ast: &Ast,
    memo: &mut WalkMemo,
    (node, has_errors): (Node, bool),
) -> Walked {
    let mut rule = Rule::with_memo(checker, ast, std::mem::take(memo).for_one_flow());
    let outcome = rule.flow_outcome(node, has_errors);
    *memo = rule.into_memo();
    outcome
}

/// What the rule's walk finds of the value of the expression `node`, of a
/// generic function type, where it flows ([`root_conversion`]): its
/// instance's parameters and result against the slot's member where it is
/// converted, its own at the slot's type parameters where it is passed as
/// it is, as the rule's `flow_finding` walks them; the lowering refuses a
/// form found or a walk cut short (D-330), with its own memo.
pub(crate) fn root_outcome(
    checker: &mut Checker<'_>,
    ast: &Ast,
    memo: &mut WalkMemo,
    node: Node,
) -> Walked {
    let mut rule = Rule::with_memo(checker, ast, std::mem::take(memo).for_one_flow());
    let outcome = rule.root_outcome(node);
    *memo = rule.into_memo();
    outcome
}

/// Whether the checker's type `t` may hold a generic function type: its
/// walk found one, or was cut short before it could tell (the rule's
/// [`Rule::holds`], with the lowering's memo for it,
/// [`WalkMemo::of_held_values`]).
pub(crate) fn may_hold_generic(
    checker: &mut Checker<'_>,
    ast: &Ast,
    memo: &mut WalkMemo,
    t: TypeId,
) -> bool {
    let mut rule = Rule::with_memo(checker, ast, std::mem::take(memo).for_one_flow());
    let holds = rule.holds(t);
    *memo = rule.into_memo();
    holds.generic || holds.cut
}

/// Where the argument `node` is received through its callee's bounds
/// ([`ArgumentSite::through`], the type parameters read as
/// [`Rule::bounds_to_read`] reads them), with the lowering's memo.
pub(crate) fn argument_bounds(
    checker: &mut Checker<'_>,
    ast: &Ast,
    memo: &mut WalkMemo,
    node: Node,
) -> Option<Through> {
    let mut rule = Rule::with_memo(checker, ast, std::mem::take(memo).for_one_flow());
    let through = argument_site(rule.checker, ast, &mut rule.positions, node).and_then(|site| {
        let read = rule.bounds_to_read(site.type_parameters(), site.type_arguments());
        site.through(rule.checker, &read)
    });
    *memo = rule.into_memo();
    through
}

/// Which of the spread call's type parameters its elements are read
/// through the bounds of ([`Rule::bounds_to_read`]), with the lowering's
/// memo.
pub(crate) fn spread_bounds_to_read(
    checker: &mut Checker<'_>,
    ast: &Ast,
    memo: &mut WalkMemo,
    call: &SpreadCall,
) -> Vec<bool> {
    let mut rule = Rule::with_memo(checker, ast, std::mem::take(memo).for_one_flow());
    let read = rule.bounds_to_read(call.type_parameters(), call.type_arguments());
    *memo = rule.into_memo();
    read
}

/// What the rule's walk finds of a value of `value` received as `slot`
/// (a spread argument's element, `generic_values`), with the lowering's
/// memo.
pub(crate) fn pair_outcome(
    checker: &mut Checker<'_>,
    ast: &Ast,
    memo: &mut WalkMemo,
    (value, slot): (TypeId, TypeId),
) -> Walked {
    let mut rule = Rule::with_memo(checker, ast, std::mem::take(memo).for_one_flow());
    let generic = is_generic_function_type(rule.checker, value);
    let outcome = if generic || value != slot {
        rule.element_outcome(value, slot, generic)
    } else {
        Walked::Clean
    };
    *memo = rule.into_memo();
    outcome
}

struct Rule<'c, 'a, 's> {
    checker: &'c mut Checker<'a>,
    ast: &'s Ast,
    /// What the walk from each pair a flow's walk started from found.
    walked: FxHashMap<(TypeId, TypeId), Walked>,
    /// The pairs explored in full with no finding below them, which no
    /// later walk explores again.
    clean: FxHashSet<(TypeId, TypeId)>,
    /// What each type explored in full holds.
    holds: FxHashMap<TypeId, Holds>,
    /// What the program's walks may still explore ([`PROGRAM_BUDGET`]).
    budget: usize,
    /// The arguments' positions of the calls asked about.
    positions: ArgumentPositions,
    /// Whether [`Self::ruled_set_received`] is a finding: of the lowering's
    /// walks, which refuse it (owner PRF-185). It is no form of the row.
    refuses_ruled_sets: bool,
    /// What a type of the runtime's own holds: its members' for the walks,
    /// whose every kept answer is read so.
    host_types: HostTypes,
    /// The instances of the generic branches of the conditional callees
    /// met so far (a call is met before its callee's branches).
    branches: BranchInstances,
    /// What the walks of calls held at generic types may still look at,
    /// and the types they found closed (`higher_order::HeldWalks`).
    held_walks: higher_order::HeldWalks,
}

impl Rule<'_, '_, '_> {
    /// [`root_outcome`] of the expression `node`.
    fn root_outcome(&mut self, node: Node) -> Walked {
        let Some(own) = value_type_of(self.checker, self.ast, node) else {
            return Walked::Clean;
        };
        match root_conversion(self.checker, self.ast, &mut self.positions, node) {
            RootConversion::Rejected(rejection) => Walked::Found(rejection),
            RootConversion::Instantiate { member, signature } => {
                let Some(source) = sole_generic_signature(self.checker, own) else {
                    return Walked::Clean;
                };
                let instance = self.checker.instantiate_signature_in_context_of(
                    source,
                    signature,
                    crate::prelude::InferenceContextId::NIL,
                    None,
                );
                let instance = self.checker.get_or_create_type_from_signature(instance);
                self.walk_outcome(instance, member)
            }
            RootConversion::Same { member } => match by_position(self.checker, own, member) {
                Some((value, receiver)) => self.walk_outcome(value, receiver),
                None => Walked::Clean,
            },
            RootConversion::None
            | RootConversion::Ambiguous { .. }
            | RootConversion::Unrelated { .. } => Walked::Clean,
        }
    }

    /// [`flow_outcome`] of the expression `node`: walked only where its
    /// flow is one the lowering recognizes ([`flow_place`]); any other,
    /// and a flow the walk cannot pair, is undecided (D-339).
    fn flow_outcome(&mut self, node: Node, has_errors: bool) -> Walked {
        let ast = self.ast;
        // (A value of no recorded type is none the lowering knows the flow
        // of.)
        let Some(own) = value_type_of(self.checker, ast, node) else {
            return Walked::Cut;
        };
        // (Parentheses, and the operand of a `satisfies` or a const
        // assertion, flow where the expression around them does, which is
        // asked itself; a value of a generic function type is the root's,
        // `root_outcome`.)
        if node.kind(ast) == SyntaxKind::ParenthesizedExpression
            || is_wrapped_operand(ast, node)
            || is_generic_function_type(self.checker, own)
        {
            return Walked::Clean;
        }
        self.checker.begin_query();
        let place = flow_place(self.checker, ast, node);
        let own = self.value_type(node, own);
        // (As the rule's gates, but a type whose walk was cut short may
        // hold more than it found.) A value that holds no function type
        // has nothing a slot could call wrongly.
        let own_holds = self.holds(own);
        if !own_holds.signature && !own_holds.cut {
            return Walked::Clean;
        }
        let mut outcome = match place {
            // (A composite's parts are asked at their own slots; an argument
            // flows through its callee's bounds as a whole, as the rule's
            // `bound_finding` reads it: a literal `{ p: v }` at `{ p: X }`
            // of `X extends B`, below.)
            FlowPlace::Nowhere | FlowPlace::Parts | FlowPlace::Whole => Walked::Clean,
            FlowPlace::Slot(slot) => self.slot_outcome(node, (own, own_holds), slot, has_errors),
            // (A spread argument's elements are the lowering's own question,
            // `generic_values::check_spread_argument`.)
            FlowPlace::SpreadArgument | FlowPlace::Unrecognized(_) => return Walked::Cut,
        };
        if outcome == Walked::Clean
            && let Some(site) = argument_site(self.checker, ast, &mut self.positions, node)
        {
            let read = self.bounds_to_read(site.type_parameters(), site.type_arguments());
            if let Some(through) = site.through(self.checker, &read)
                && self.checker.is_type_assignable_to(own, through.bounded)
            {
                outcome = self.walk_outcome(own, through.bounded);
            }
        }
        outcome
    }

    /// [`Self::flow_outcome`] of the value of `node`, of `own` (which holds
    /// `own_holds`), at its slot `slot`: clean where it is the slot's own
    /// type or neither side may hold a generic function type; where the
    /// checker does not relate the value to the slot, the error's in a
    /// program with errors (whose tree is unfit to run), and otherwise
    /// undecided (a flow the walk cannot pair, or at a slot TypeScript
    /// relates otherwise: a cast's comparability); otherwise the walk's.
    fn slot_outcome(
        &mut self,
        node: Node,
        (own, own_holds): (TypeId, Holds),
        slot: TypeId,
        has_errors: bool,
    ) -> Walked {
        if slot == own {
            return Walked::Clean;
        }
        let slot_holds = self.holds(slot);
        if !(own_holds.generic || slot_holds.generic || own_holds.cut || slot_holds.cut) {
            return Walked::Clean;
        }
        if !flow_is_related(self.checker, self.ast, node, own, slot) {
            return if has_errors {
                Walked::Clean
            } else {
                Walked::Cut
            };
        }
        self.walk_outcome(own, slot)
    }

    /// The outcome of the walk of a value of `own` received as `slot`
    /// ([`Self::walk`]), once per pair.
    fn walk_outcome(&mut self, own: TypeId, slot: TypeId) -> Walked {
        if let Some(found) = self.walked.get(&(own, slot)) {
            return *found;
        }
        let found = match self.ruled_set_received((own, slot)) {
            Some(rejection) => Walked::Found(rejection),
            None => self.walk_pairs((own, slot)),
        };
        self.walked.insert((own, slot), found);
        found
    }

    /// The finding at `node`, with the node it is reported at.
    fn finding(&mut self, node: Node) -> Option<(Node, Finding)> {
        let ast = self.ast;
        match node.kind(ast) {
            // (A tagged template is the call of its tag, INT-045.)
            SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression => {
                self.note_conditional_callee(node);
                if let Some(finding) = self.call_finding(node) {
                    return Some((node, finding));
                }
            }
            // (A generic method of an object literal is a value that flows
            // into the literal's property, below.)
            SyntaxKind::MethodDeclaration
                if !node.type_parameters(ast).is_empty()
                    && !crate::ast::is_object_literal_method(ast, node) =>
            {
                return self
                    .method_finding(node)
                    .map(|finding| (node.name(ast), finding));
            }
            SyntaxKind::SpreadElement => {
                // (At the operand, whose lowering the error covers.)
                if let Some(finding) = self.spread_argument_finding(node) {
                    return Some((node.expression(ast), finding));
                }
                let iterated = self
                    .checker
                    .typed_facts()
                    .expression(node.expression(ast))?
                    .ty;
                return self.host_iterator(iterated).map(|finding| (node, finding));
            }
            SyntaxKind::ArrayBindingPattern => {
                return self.pattern_iterator(node).map(|finding| (node, finding));
            }
            SyntaxKind::ArrayLiteralExpression if is_assignment_pattern(ast, node) => {
                return self.pattern_iterator(node).map(|finding| (node, finding));
            }
            _ => {}
        }
        self.flow_finding(node)
            .or_else(|| self.bound_finding(node))
            .or_else(|| self.held_finding(node))
            .map(|finding| (node, finding))
    }

    /// Records the instances of the generic branches of the conditional
    /// callee of the call `node`, if it has one with a higher-order branch,
    /// for [`Self::held_finding`] of its branches, as the lowering
    /// instantiates them ([`conditional_callee`]).
    fn note_conditional_callee(&mut self, node: Node) {
        let callee = crate::call_like::callee_of(self.ast, node);
        if !higher_order::has_higher_order_branch(self.checker, self.ast, callee) {
            return;
        }
        let Some(resolved) = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.signature)
        else {
            return;
        };
        if let Some(ConditionalCallee {
            type_args,
            instances,
            ..
        }) = conditional_callee(self.checker, self.ast, callee, Some(resolved))
        {
            for (branch, instance) in instances {
                self.branches.insert(branch, (type_args.clone(), instance));
            }
        }
    }

    /// The finding of the call `node` whose type arguments are free at it
    /// and whose result is held (`higher_order`): a call whose
    /// generic result TypeScript infers from a generic argument, given no
    /// instance where it is used, or a call held at a generic function
    /// type whose own type parameters its type arguments name.
    fn held_finding(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression
        ) {
            return None;
        }
        // An instantiation expression of the result fixes its instance
        // there (`pipe(id)<number>`), a construct the lowering refuses for
        // its syntax (STC0025) until it lowers one.
        let mut parent = node.parent(ast);
        while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            parent = parent.parent(ast);
        }
        if parent.kind(ast) == SyntaxKind::ExpressionWithTypeArguments {
            return None;
        }
        if let Some(result) = higher_order::generic_result(self.checker, ast, node) {
            let instance = higher_order::instance(
                self.checker,
                ast,
                &mut self.positions,
                &self.branches,
                node,
                result,
            );
            if instance.is_some() {
                return None;
            }
            let result = self.checker.typed_facts().expression(node)?.ty;
            return Some(Finding::HeldResult { result });
        }
        // (An undecided walk is the lowering's refusal, `higher_order::Held`.)
        match higher_order::free_contextual_type(self.checker, ast, node, &mut self.held_walks)? {
            // (Where the target has a body, the strict check's row
            // `shared-type-parameter-assignment` rejects the site the call
            // is the value of, by its error alone: one cause, I-814.)
            higher_order::Held::Named(_) if self.is_shared_type_parameter_site(node) => None,
            higher_order::Held::Named(generic) => Some(Finding::HeldAtGeneric { generic }),
            higher_order::Held::Undecided => None,
        }
    }

    /// Whether the call `node` is, through parentheses and a conditional's
    /// branches (which pass its contextual type on), the value of a site
    /// where the checker's row `shared-type-parameter-assignment` (O-185)
    /// reported its error (I-814). (Not through a literal's element or
    /// member: there the call is the rule's to report, as the lowering
    /// covers a site's value whole only where the call is that value,
    /// I-821.)
    fn is_shared_type_parameter_site(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut value = node;
        loop {
            if self.checker.is_shared_type_parameter_value(value) {
                return true;
            }
            let parent = value.parent(ast);
            let passes_on = match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression => true,
                SyntaxKind::ConditionalExpression => {
                    parent.when_true(ast) == value || parent.when_false(ast) == value
                }
                _ => false,
            };
            if !passes_on {
                return false;
            }
            value = parent;
        }
    }

    /// The finding of the argument `node`, of a type that holds a generic
    /// function type, where its parameter receives it through its callee's
    /// type parameters' bounds ([`through_bounds`], I-232): the value's
    /// walk against the parameter's type at the bounds. (A value of a
    /// generic function type is [`root_conversion`]'s, which reads the
    /// bounds too.) The whole argument is walked, a literal too, as the
    /// type argument TypeScript infers is the whole value's type.
    fn bound_finding(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        let own = self.checker.typed_facts().expression(node)?.ty;
        if node.kind(ast) == SyntaxKind::ParenthesizedExpression || is_wrapped_operand(ast, node) {
            return None;
        }
        if is_generic_function_type(self.checker, own) {
            return None;
        }
        self.checker.begin_query();
        let own = self.value_type(node, own);
        if !self.holds(own).signature {
            return None;
        }
        let site = argument_site(self.checker, ast, &mut self.positions, node)?;
        let read = self.bounds_to_read(site.type_parameters(), site.type_arguments());
        let through = site.through(self.checker, &read)?;
        // (Either side may hold the generic function: the value's, or the
        // bound's passed into the value's plain parameter.)
        if !(self.holds(own).generic || self.holds(through.bounded).generic)
            || !self.checker.is_type_assignable_to(own, through.bounded)
        {
            return None;
        }
        let rejection = match self.walk(own, through.bounded)? {
            Rejection::Nested { generic, plain } => Rejection::Bound {
                generic,
                plain,
                declared: through.declared,
            },
            other => other,
        };
        Some(Finding::Flow {
            value: own,
            slot: through.bounded,
            rejection,
        })
    }

    /// The finding of the spread argument `spread` of a call or a `new`
    /// (`f(...t)`): each element of its tuple, or its array's element,
    /// received by the parameter at its position (TypeScript's
    /// `getEffectiveCallArguments`), and through that parameter's bounds
    /// ([`SpreadCall`]), as an argument is.
    fn spread_argument_finding(&mut self, spread: Node) -> Option<Finding> {
        // (A tuple literal's elements are arguments of their own,
        // `argument_site`.)
        if self
            .positions
            .is_tuple_literal_spread(self.checker, self.ast, spread)
        {
            return None;
        }
        let call = SpreadCall::of(self.checker, self.ast, spread)?;
        let operand = self
            .checker
            .typed_facts()
            .expression(spread.expression(self.ast))?
            .ty;
        if !self.holds(operand).signature {
            return None;
        }
        let read = self.bounds_to_read(call.type_parameters(), call.type_arguments());
        for flow in call.flows(self.checker, self.ast, &mut self.positions, &read) {
            let generic = is_generic_function_type(self.checker, flow.element);
            if let Some(rejection) = self.element_rejection(flow.element, flow.slot, generic) {
                return Some(Finding::Flow {
                    value: operand,
                    slot: flow.slot,
                    rejection,
                });
            }
            if let Some(Through { declared, bounded }) = flow.through
                && let Some(rejection) = self.element_rejection(flow.element, bounded, generic)
            {
                let rejection = match rejection {
                    Rejection::Nested { generic, plain } => Rejection::Bound {
                        generic,
                        plain,
                        declared,
                    },
                    other => other,
                };
                return Some(Finding::Flow {
                    value: operand,
                    slot: bounded,
                    rejection,
                });
            }
        }
        None
    }

    /// The row's form where a value of `element` (a generic function type
    /// where `generic` says) is received as `slot`: at its root as
    /// [`conversion_at`] reads it, else by the walk of its pairs.
    fn element_rejection(
        &mut self,
        element: TypeId,
        slot: TypeId,
        generic: bool,
    ) -> Option<Rejection> {
        match self.element_outcome(element, slot, generic) {
            Walked::Found(rejection) => Some(rejection),
            Walked::Clean | Walked::Cut => None,
        }
    }

    /// [`Self::element_rejection`] with whether the walk was cut short.
    fn element_outcome(&mut self, element: TypeId, slot: TypeId, generic: bool) -> Walked {
        if element == slot {
            return Walked::Clean;
        }
        if generic {
            return match conversion_at(self.checker, element, slot) {
                RootConversion::Instantiate { member, .. }
                | RootConversion::Ambiguous { slot: member } => Walked::Found(Rejection::Nested {
                    generic: element,
                    plain: member,
                }),
                RootConversion::Rejected(rejection) => Walked::Found(rejection),
                RootConversion::Same { member } => match by_position(self.checker, element, member)
                {
                    Some((value, receiver)) => self.walk_outcome(value, receiver),
                    None => Walked::Clean,
                },
                RootConversion::None | RootConversion::Unrelated { .. } => Walked::Clean,
            };
        }
        // (Either side may hold the generic function, the slot's passed
        // into the element's plain parameter; a side whose walk was cut
        // short may hold one: walked, its cut is the outcome's.)
        let element_holds = self.holds(element);
        let slot_holds = self.holds(slot);
        let may_hold =
            element_holds.generic || element_holds.cut || slot_holds.generic || slot_holds.cut;
        if !may_hold || !self.checker.is_type_assignable_to(element, slot) {
            return Walked::Clean;
        }
        self.walk_outcome(element, slot)
    }

    /// Which of a call's type parameters an argument is read through the
    /// bound of ([`ArgumentSite::through`]): each whose type argument or
    /// bound may hold a generic function type (one held, or a walk cut
    /// short before it could tell). The type argument TypeScript infers
    /// from the value is the value's; the callee's body calls it as its
    /// bound, which may pass it a generic function its plain parameter
    /// receives.
    fn bounds_to_read(&mut self, parameters: &[TypeId], arguments: &[TypeId]) -> Vec<bool> {
        let mut read = Vec::with_capacity(arguments.len());
        for (parameter, argument) in parameters.iter().zip(arguments) {
            let argument_holds = self.holds(*argument);
            let bound = self.checker.get_base_constraint_of_type(*parameter);
            let bound_holds = if bound.is_nil() || bound == *parameter {
                Holds::default()
            } else {
                self.holds(bound)
            };
            read.push(
                argument_holds.generic
                    || argument_holds.cut
                    || bound_holds.generic
                    || bound_holds.cut,
            );
        }
        read
    }

    /// The type of the value of `node`, of the checker's type `own`: a
    /// function literal's (an object literal's method's too) is its
    /// symbol's, as the lowering types the closure (`closures`).
    fn value_type(&mut self, node: Node, own: TypeId) -> TypeId {
        if !matches!(
            node.kind(self.ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) && !crate::ast::is_object_literal_method(self.ast, node)
        {
            let part = flowing_part(self.checker, self.ast, node, own);
            return spread_value(self.checker, self.ast, node, part);
        }
        let symbol = self.checker.get_symbol_of_declaration(node);
        if symbol.is_nil() {
            own
        } else {
            self.checker.get_type_of_symbol(symbol)
        }
    }

    /// The finding of the value of the expression `node` where it flows.
    fn flow_finding(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        let own = value_type_of(self.checker, ast, node)?;
        // (Parentheses, and the operand of a `satisfies` or a const
        // assertion, flow where the expression around them does, which is
        // classified itself.)
        if node.kind(ast) == SyntaxKind::ParenthesizedExpression || is_wrapped_operand(ast, node) {
            return None;
        }
        if is_generic_function_type(self.checker, own) {
            return match root_conversion(self.checker, ast, &mut self.positions, node) {
                RootConversion::Rejected(rejection) => Some(Finding::Flow {
                    value: own,
                    slot: rejection.slot(),
                    rejection,
                }),
                // Converted or passed as it is at its root, the value's
                // parameters and result are received as the slot's (a
                // parameter of a generic function type the value's function
                // calls as a plain one): its instance, or the value itself,
                // walked against the slot's member.
                RootConversion::Instantiate { member, signature } => {
                    let source = sole_generic_signature(self.checker, own)?;
                    let instance = self.checker.instantiate_signature_in_context_of(
                        source,
                        signature,
                        crate::prelude::InferenceContextId::NIL,
                        None,
                    );
                    let instance = self.checker.get_or_create_type_from_signature(instance);
                    let rejection = self.walk(instance, member)?;
                    Some(Finding::Flow {
                        value: own,
                        slot: member,
                        rejection,
                    })
                }
                RootConversion::Same { member } => {
                    let (value, receiver) = by_position(self.checker, own, member)?;
                    let rejection = self.walk(value, receiver)?;
                    Some(Finding::Flow {
                        value: own,
                        slot: member,
                        rejection,
                    })
                }
                RootConversion::None
                | RootConversion::Ambiguous { .. }
                | RootConversion::Unrelated { .. } => None,
            };
        }
        if !is_flow_leaf(ast, node) {
            return None;
        }
        self.checker.begin_query();
        let own = self.value_type(node, own);
        if !self.holds(own).signature {
            return None;
        }
        // (An overload set converted at its root, as one generic value is:
        // the lowering's, which refuses a form of the row below it. One
        // received through its callee's bounds is the row's.)
        if is_generic_overload_set(self.checker, ast, own) {
            match root_conversion(self.checker, ast, &mut self.positions, node) {
                RootConversion::Instantiate { .. } | RootConversion::Ambiguous { .. } => {
                    return None;
                }
                RootConversion::Rejected(rejection @ Rejection::Bound { .. }) => {
                    return Some(Finding::Flow {
                        value: own,
                        slot: rejection.slot(),
                        rejection,
                    });
                }
                _ => {}
            }
        }
        let slot = slot_type(self.checker, ast, node)?;
        if slot == own || !(self.holds(own).generic || self.holds(slot).generic) {
            return None;
        }
        // A flow the checker rejected is its error's.
        if !flow_is_related(self.checker, ast, node, own, slot) {
            return None;
        }
        let rejection = self.walk(own, slot)?;
        Some(Finding::Flow {
            value: own,
            slot,
            rejection,
        })
    }

    /// The finding of the walk of a value of `own` received as `slot`
    /// ([`Self::walk_pairs`]).
    fn walk(&mut self, own: TypeId, slot: TypeId) -> Option<Rejection> {
        match self.walk_outcome(own, slot) {
            Walked::Found(rejection) => Some(rejection),
            Walked::Clean | Walked::Cut => None,
        }
    }

    /// What the walk of the relation's pairs ([`pairs`]) from `root` finds,
    /// each pair explored once: a pair met again is related as it is
    /// (TypeScript's relation assumes it), and one deeply nested on both
    /// sides ([`Self::is_deeply_nested_pair`]) taken as related, as the
    /// checker takes it. The first of the row's pairs met is the finding;
    /// the pairs below which the walk explored all are kept clean for every
    /// later one.
    fn walk_pairs(&mut self, root: Pair) -> Walked {
        let mut walked = Explored::default();
        if let Some(rejection) = self.walk_depth_first(root, &mut walked) {
            self.keep_clean(&walked);
            return Walked::Found(rejection);
        }
        if walked.stopped {
            return self.walk_breadth_first(root, walked);
        }
        self.keep_clean(&walked);
        Walked::Clean
    }

    /// The first of the row's pairs below `root`, each pair explored once,
    /// in the order the relation meets them; notes in `walked` what it
    /// explored and where a bound stopped it.
    fn walk_depth_first(&mut self, root: Pair, walked: &mut Explored<Pair>) -> Option<Rejection> {
        // The path's sources and targets.
        let mut sources: Vec<TypeId> = Vec::new();
        let mut targets: Vec<TypeId> = Vec::new();
        let mut frames: Vec<(Pair, std::vec::IntoIter<Pair>)> = Vec::new();
        let mut entered = Some((root, self.pairs_within_budget(root)));
        loop {
            if let Some((pair, below)) = entered.take() {
                sources.push(pair.0);
                targets.push(pair.1);
                frames.push((pair, below.clone().unwrap_or_default().into_iter()));
                walked.enter(pair, below);
            }
            let Some((parent, children)) = frames.last_mut() else {
                return None;
            };
            let parent = *parent;
            let Some(child) = children.next() else {
                frames.pop();
                sources.pop();
                targets.pop();
                continue;
            };
            if child.0 == child.1
                || self.clean.contains(&child)
                || walked.below.contains_key(&child)
            {
                continue;
            }
            if self.is_deeply_nested_pair(child, &sources, &targets) {
                walked.skip(parent);
                continue;
            }
            if frames.len() > MAX_DEPTH || self.budget == 0 {
                walked.cut(parent);
                continue;
            }
            match self.enter_pair(child) {
                EnteredPair::Rejected(rejection) => {
                    // (What the path's pairs hold is not known in full.)
                    walked
                        .unfinished
                        .extend(frames.iter().map(|(pair, _)| *pair));
                    return Some(rejection);
                }
                EnteredPair::Passed => {}
                EnteredPair::Below(below) => entered = Some((child, below)),
            }
        }
    }

    /// The first of the row's pairs below `root` that a bound kept
    /// [`Self::walk_depth_first`] (whose pairs are `walked`) from: each pair
    /// by a shortest path, so a cycle of many pairs, which that walk leaves
    /// by a long one, is within the bounds, and no pair is explored again.
    fn walk_breadth_first(&mut self, root: Pair, mut walked: Explored<Pair>) -> Walked {
        let cuts = std::mem::take(&mut walked.unfinished);
        let mut order = BreadthFirst::from(root);
        while let Some(pair) = order.queue.pop_front() {
            if !walked.below.contains_key(&pair) {
                match self.enter_pair(pair) {
                    EnteredPair::Rejected(rejection) => {
                        walked.end_at(order.path(pair), &order, cuts);
                        self.keep_clean(&walked);
                        return Walked::Found(rejection);
                    }
                    EnteredPair::Passed => continue,
                    EnteredPair::Below(below) => walked.enter(pair, below),
                }
            }
            let children = walked.below.get(&pair).cloned().unwrap_or_default();
            let path = order.path(pair);
            let (sources, targets): (Vec<TypeId>, Vec<TypeId>) = path.into_iter().unzip();
            for child in children {
                if child.0 == child.1
                    || self.clean.contains(&child)
                    || order.is_reached(child)
                    || self.is_deeply_nested_pair(child, &sources, &targets)
                {
                    continue;
                }
                let explored = walked.below.contains_key(&child);
                if sources.len() > MAX_DEPTH || (self.budget == 0 && !explored) {
                    walked.cut(pair);
                    continue;
                }
                order.reach(child, pair);
            }
        }
        walked.below.retain(|pair, _| order.is_reached(*pair));
        self.keep_clean(&walked);
        if walked.unfinished.is_empty() {
            Walked::Clean
        } else {
            Walked::Cut
        }
    }

    /// Keeps the pairs of `walked` whose every pair below is explored.
    fn keep_clean(&mut self, walked: &Explored<Pair>) {
        let [unfinished] = reaching(&walked.below, [&walked.unfinished]);
        self.clean.extend(
            walked
                .below
                .keys()
                .filter(|pair| !unfinished.contains(*pair)),
        );
    }

    /// Whether both sides of `pair` are deeply nested (the checker's
    /// `isDeeplyNestedType` on the path's sources and targets): TypeScript's
    /// relation takes the pair as related (`Maybe`), and the walk stops
    /// there.
    fn is_deeply_nested_pair(
        &mut self,
        (value, receiver): Pair,
        sources: &[TypeId],
        targets: &[TypeId],
    ) -> bool {
        self.checker
            .is_deeply_nested_type(value, sources, MAX_NESTING)
            && self
                .checker
                .is_deeply_nested_type(receiver, targets, MAX_NESTING)
    }

    /// The pair `pair`, inside the walk's value: the row's form it is, or
    /// the pairs below it.
    fn enter_pair(&mut self, pair: Pair) -> EnteredPair {
        let (value, receiver) = pair;
        self.budget = self.budget.saturating_sub(1);
        if let Some(rejection) = self.ruled_set_received(pair) {
            return EnteredPair::Rejected(rejection);
        }
        // A value of an object type of a generic call signature beside
        // properties (an interface, which is no generic function type)
        // received at a type of plain call signatures only: called
        // there with no type arguments, G1 (INT-050's review, round
        // 12).
        if !is_generic_function_type(self.checker, value)
            && has_generic_call_signature(self.checker, value)
            && has_plain_call_signatures_only(self.checker, receiver)
        {
            return EnteredPair::Rejected(Rejection::Nested {
                generic: value,
                plain: receiver,
            });
        }
        // A generic function inside the value: received as TypeScript
        // relates it there (the root is `root_conversion`'s).
        if is_generic_function_type(self.checker, value) {
            return match conversion_at(self.checker, value, receiver) {
                // (Also a generic function inside the value at a union of
                // plain function types it fits more than once: G1.)
                RootConversion::Instantiate { member: plain, .. }
                | RootConversion::Ambiguous { slot: plain } => {
                    EnteredPair::Rejected(Rejection::Nested {
                        generic: value,
                        plain,
                    })
                }
                RootConversion::Rejected(rejection) => EnteredPair::Rejected(rejection),
                // Passed as it is (the walk does not descend into it:
                // its methods' instantiations at each level would make
                // the walk of two generic interfaces exponential; its
                // parameters are read at a value's root, `flow_finding`,
                // and by the tree's check of the lowering).
                RootConversion::Same { .. }
                | RootConversion::None
                | RootConversion::Unrelated { .. } => {
                    self.clean.insert(pair);
                    EnteredPair::Passed
                }
            };
        }
        EnteredPair::Below(self.pairs_within_budget(pair))
    }

    /// The value of `Array.from` or `Object.assign`, with all its
    /// overloads, received at another function type (INT-125): a call
    /// through that type loses the rules of the method's calls
    /// (`lowering::ruled_values`). A plain one is a value's root's to
    /// convert, which reads what the type gives.
    fn ruled_set_received(&mut self, (value, receiver): Pair) -> Option<Rejection> {
        if !self.refuses_ruled_sets || !is_ruled_set(self.checker, self.ast, value) {
            return None;
        }
        let members = union_members(self.checker, receiver);
        if members.contains(&value) {
            return None;
        }
        let plain = members.into_iter().find(|member| {
            let apparent = self.checker.get_apparent_type(*member);
            !self
                .checker
                .get_signatures_of_type(apparent, SignatureKind::CALL)
                .is_empty()
        })?;
        Some(Rejection::Nested {
            generic: value,
            plain,
        })
    }

    /// The pairs below `value` received as `receiver` ([`pairs`]), each
    /// counted against the budget; `None` where the budget is spent, or the
    /// checker has no room for more answers (a cut: the pair is not explored,
    /// so it is never clean).
    fn pairs_within_budget(&mut self, (value, receiver): Pair) -> Option<Vec<Pair>> {
        let relation = self.checker.assignable_relation.try_borrow();
        let has_room = relation.is_ok_and(|answers| answers.size() <= MAX_ANSWERS);
        if self.budget == 0 || !has_room {
            return None;
        }
        let found = pairs(self.checker, self.ast, value, receiver);
        self.budget = self.budget.saturating_sub(found.len());
        Some(found)
    }

    /// What `t` holds within [`HOLDS_MAX_DEPTH`] levels (its call signatures'
    /// parameters and results, its properties, index signatures, union
    /// members, type arguments, a type parameter's constraint): a value of
    /// no call signature, or a flow of two types of no generic one, has no
    /// pair to find. Each type is explored once, whatever the number of
    /// paths to it (types that name each other, as the `Temporal` types do,
    /// are one cycle of many paths, D-1248): depth first, and where a bound
    /// or the checker's nesting stopped that walk, breadth first, by a
    /// shortest path to each. A type below which all is explored is kept
    /// with what it holds for every later walk, whatever ends this one.
    fn holds(&mut self, t: TypeId) -> Holds {
        if let Some(holds) = self.holds.get(&t) {
            return *holds;
        }
        let mut walked = Explored::default();
        // The types that hold a call signature of their own, or in a type
        // an earlier walk kept.
        let mut signatures: Vec<TypeId> = Vec::new();
        let mut generic = self.holds_depth_first(t, &mut walked, &mut signatures);
        if generic.is_none() && walked.stopped {
            generic = self.holds_breadth_first(t, &mut walked, &mut signatures);
        }
        let [signature, unfinished] = reaching(&walked.below, [&signatures, &walked.unfinished]);
        self.holds.extend(
            walked
                .below
                .keys()
                .filter(|explored| !unfinished.contains(*explored))
                .map(|explored| {
                    let holds = Holds {
                        signature: signature.contains(explored),
                        ..Holds::default()
                    };
                    (*explored, holds)
                }),
        );
        // Every type on the path to a generic signature holds one.
        if let Some(path) = generic {
            let holds = Holds {
                signature: true,
                generic: true,
                cut: false,
            };
            self.holds.extend(path.into_iter().map(|t| (t, holds)));
            return holds;
        }
        let holds = Holds {
            signature: signature.contains(&t),
            generic: false,
            cut: unfinished.contains(&t),
        };
        self.holds.insert(t, holds);
        holds
    }

    /// The path from `t` to the first type below it that holds a generic
    /// signature, each type explored once; notes in `walked` what it
    /// explored and where a bound stopped it, and in `signatures` the types
    /// that hold a signature.
    fn holds_depth_first(
        &mut self,
        t: TypeId,
        walked: &mut Explored<TypeId>,
        signatures: &mut Vec<TypeId>,
    ) -> Option<Vec<TypeId>> {
        let mut path: Vec<TypeId> = Vec::new();
        let mut frames: Vec<std::vec::IntoIter<TypeId>> = Vec::new();
        let mut entered = Some(t);
        loop {
            if let Some(at) = entered.take() {
                path.push(at);
                if self.explore_type(at, walked, signatures) {
                    walked.unfinished.extend(path.iter().copied());
                    return Some(path);
                }
                let children = walked.below.get(&at).cloned().unwrap_or_default();
                frames.push(children.into_iter());
            }
            let (Some(children), Some(&parent)) = (frames.last_mut(), path.last()) else {
                return None;
            };
            let Some(child) = children.next() else {
                frames.pop();
                path.pop();
                continue;
            };
            if let Some(known) = self.holds.get(&child) {
                if known.cut {
                    walked.unfinished.push(parent);
                }
            } else if walked.below.contains_key(&child) {
            } else if self
                .checker
                .is_deeply_nested_type(child, &path, MAX_NESTING)
            {
                walked.skip(parent);
            } else if path.len() > HOLDS_MAX_DEPTH || self.budget == 0 {
                walked.cut(parent);
            } else {
                entered = Some(child);
            }
        }
    }

    /// [`Self::holds_depth_first`]'s path where a bound kept that walk (whose
    /// types are `walked`) from a type: each type by a shortest path.
    /// (Deeper expansions of a type nested in itself on such a path hold
    /// what it does.)
    fn holds_breadth_first(
        &mut self,
        t: TypeId,
        walked: &mut Explored<TypeId>,
        signatures: &mut Vec<TypeId>,
    ) -> Option<Vec<TypeId>> {
        let cuts = std::mem::take(&mut walked.unfinished);
        let mut order = BreadthFirst::from(t);
        while let Some(at) = order.queue.pop_front() {
            let path = order.path(at);
            if !walked.below.contains_key(&at) && self.explore_type(at, walked, signatures) {
                walked.end_at(path.clone(), &order, cuts);
                return Some(path);
            }
            let children = walked.below.get(&at).cloned().unwrap_or_default();
            for child in children {
                if let Some(known) = self.holds.get(&child) {
                    if known.cut {
                        walked.unfinished.push(at);
                    }
                    continue;
                }
                if order.is_reached(child)
                    || self
                        .checker
                        .is_deeply_nested_type(child, &path, MAX_NESTING)
                {
                    continue;
                }
                let explored = walked.below.contains_key(&child);
                if path.len() > HOLDS_MAX_DEPTH || (self.budget == 0 && !explored) {
                    walked.cut(at);
                } else {
                    order.reach(child, at);
                }
            }
        }
        walked.below.retain(|t, _| order.is_reached(*t));
        None
    }

    /// Explores the type `at`: notes the types below it in `walked`, and in
    /// `signatures` whether it holds a call signature of its own or in one
    /// of them that an earlier walk kept; whether it so holds a generic one.
    fn explore_type(
        &mut self,
        at: TypeId,
        walked: &mut Explored<TypeId>,
        signatures: &mut Vec<TypeId>,
    ) -> bool {
        let mut own = Holds::default();
        let children = if self.host_types == HostTypes::TypeArguments
            && is_runtimes_own(self.checker, self.ast, at)
        {
            if reference_target(self.checker, at).is_some() {
                self.checker.get_type_arguments(at).to_vec()
            } else {
                Vec::new()
            }
        } else {
            type_children(self.checker, at, &mut own)
        };
        self.budget = self.budget.saturating_sub(children.len().saturating_add(1));
        for known in children.iter().filter_map(|child| self.holds.get(child)) {
            own.merge(*known);
        }
        if own.signature {
            signatures.push(at);
        }
        walked.enter(at, Some(children));
        own.generic
    }

    /// The finding of the call `node`: a call in an optional chain of a
    /// value of a generic function type, or a call of a value of a union
    /// type with a generic member.
    fn call_finding(&mut self, node: Node) -> Option<Finding> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, crate::call_like::callee_of(ast, node));
        if crate::ast::is_optional_chain(ast, node) && !self.is_method(callee) {
            let ty = self.checker.typed_facts().expression(callee)?.ty;
            let ty = self.checker.get_non_nullable_type(ty);
            let generic = self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CALL)
                .iter()
                .any(|signature| !self.checker.sig(*signature).type_parameters.is_empty());
            return (generic && !self.calls_plain_signatures(node))
                .then_some(Finding::ChainCall { callee: ty });
        }
        if self.is_method(callee) {
            return None;
        }
        let leaf = self.union_callee(callee)?;
        let callee = self.checker.typed_facts().expression(leaf)?.ty;
        // A union whose members' signatures TypeScript cannot combine has no
        // call signature: the pin rejects the call (TS2349), and that error
        // is the call's only one (I-406).
        if self
            .checker
            .get_signatures_of_type(callee, SignatureKind::CALL)
            .is_empty()
        {
            return None;
        }
        let generic = generic_member(self.checker, callee)?;
        if self.calls_plain_signatures(node) {
            return None;
        }
        Some(Finding::UnionCallee { callee, generic })
    }

    /// Whether the call `node` resolved to a signature of no type
    /// parameters, of a union each member's: a call by a key of the
    /// prelude's overloaded methods (`xs[k](test)` of a `k: "find" |
    /// "findLast"`), whose first signature is generic and whose last,
    /// which a test of no guard picks, is not. Such a call has no type
    /// arguments to pass (INT-160, D-1020).
    fn calls_plain_signatures(&mut self, node: Node) -> bool {
        let Some(signature) = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.signature)
        else {
            return false;
        };
        let checker = &*self.checker;
        let is_plain = |signature: SignatureId| {
            let signature = checker.sig(signature);
            signature.type_parameters.is_empty()
                && (signature.target.is_nil()
                    || checker.sig(signature.target).type_parameters.is_empty())
        };
        is_plain(signature)
            && checker
                .sig(signature)
                .composite
                .as_ref()
                .is_none_or(|composite| composite.signatures.iter().all(|part| is_plain(*part)))
    }

    /// Whether the callee `callee` names a method, which a chain calls with
    /// its type arguments (the contract's `MethodCall` part).
    fn is_method(&mut self, callee: Node) -> bool {
        let ast = self.ast;
        if !matches!(
            callee.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            return false;
        }
        let Some(symbol) = self
            .checker
            .typed_facts()
            .expression(callee)
            .and_then(|facts| facts.symbol)
        else {
            return false;
        };
        // (A member of a union's receivers is a synthetic property of its
        // members' declarations.)
        let member = self.checker.sym(symbol);
        member.flags.intersects(SymbolFlags::METHOD)
            || (!member.declarations.is_empty()
                && member.declarations.iter().all(|declaration| {
                    matches!(
                        declaration.kind(ast),
                        SyntaxKind::MethodDeclaration | SyntaxKind::MethodSignature
                    )
                }))
    }

    /// The part of the callee `callee` that is a value of a union type
    /// with a generic member: the callee, or a branch of a conditional
    /// that chooses between functions in the call (which the lowering
    /// instantiates where a branch is generic, `callee_parts`).
    fn union_callee(&mut self, callee: Node) -> Option<Node> {
        let ast = self.ast;
        let mut pending = vec![callee];
        while let Some(part) = pending.pop() {
            let part = skip_parentheses(ast, part);
            if part.kind(ast) == SyntaxKind::ConditionalExpression {
                pending.push(part.when_false(ast));
                pending.push(part.when_true(ast));
                continue;
            }
            let Some(facts) = self.checker.typed_facts().expression(part).copied() else {
                continue;
            };
            if generic_member(self.checker, facts.ty).is_some() {
                return Some(part);
            }
        }
        None
    }

    /// G3 or G4 at the generic method `method` of a class: the method of
    /// its name that it overrides (of the base class, or of the base
    /// constructor for a static one), or that it implements, has no type
    /// parameters.
    fn method_finding(&mut self, method: Node) -> Option<Finding> {
        let ast = self.ast;
        let class = method.parent(ast);
        if !matches!(
            class.kind(ast),
            SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
        ) {
            return None;
        }
        let symbol = self.checker.get_symbol_of_declaration(method);
        if symbol.is_nil() {
            return None;
        }
        let name = self.checker.sym(symbol).name.clone();
        let class_symbol = self.checker.get_symbol_of_declaration(class);
        if class_symbol.is_nil() {
            return None;
        }
        let instance = self.checker.get_declared_type_of_symbol(class_symbol);
        let bases: Vec<TypeId> = if crate::ast::is_static(ast, method) {
            let base = self.checker.get_base_constructor_type_of_class(instance);
            if base.is_nil() {
                Vec::new()
            } else {
                vec![base]
            }
        } else {
            self.checker.get_base_types(instance)
        };
        for owner in bases {
            if let Some(mismatch) = self.mismatch(owner, &name, method) {
                return Some(Finding::Override {
                    method,
                    owner,
                    mismatch,
                });
            }
        }
        if crate::ast::is_static(ast, method) {
            return None;
        }
        for element in crate::ast::get_heritage_elements(ast, class, SyntaxKind::ImplementsKeyword)
        {
            let interface = self.checker.get_type_from_type_node(element);
            if let Some(mismatch) = self.mismatch(interface, &name, method) {
                return Some(Finding::Implements {
                    method,
                    interface,
                    mismatch,
                });
            }
        }
        None
    }

    /// How the generic method `method` differs from `owner`'s member of
    /// the name `name`, which it overrides or implements: the member's
    /// call signatures have no type parameters (G3, G4), or its one generic
    /// signature has others by position (G2, [`same_positions`]).
    fn mismatch(
        &mut self,
        owner: TypeId,
        name: &crate::prelude::Name,
        method: Node,
    ) -> Option<Mismatch> {
        if owner.is_nil() {
            return None;
        }
        // (The owner's own members, not its apparent type's: an
        // interface's or a class's, not `Object`'s, which TypeScript's
        // check of an `implements` does not read either.)
        // (`getPropertyOfType` falls back to `Object`'s members: its
        // properties are the owner's own and inherited ones.)
        let member = self
            .checker
            .get_properties_of_type(owner)
            .iter()
            .copied()
            .find(|property| self.checker.sym(*property).name == *name)?;
        let ty = self.checker.get_type_of_symbol(member);
        let ty = self.checker.get_non_nullable_type(ty);
        let signatures = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
        if signatures.is_empty() {
            return None;
        }
        if signatures
            .iter()
            .all(|signature| self.checker.sig(*signature).type_parameters.is_empty())
        {
            return Some(Mismatch::Plain);
        }
        let [target] = signatures.as_ref() else {
            return None;
        };
        let source = self.checker.get_signature_from_declaration(method);
        (!same_positions(self.checker, source, *target)).then_some(Mismatch::OtherPositions)
    }

    /// The finding of an array pattern `pattern` (a binding or an
    /// assignment's): the value it takes apart is iterated by the host.
    fn pattern_iterator(&mut self, pattern: Node) -> Option<Finding> {
        let ast = self.ast;
        let parent = pattern.parent(ast);
        let iterated = match parent.kind(ast) {
            // (What a declaration's pattern takes apart: its declared or
            // inferred type, a parameter's or a nested element's too,
            // `getTypeForBindingElementParent`.)
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::BindingElement
                if parent.name(ast) == pattern =>
            {
                self.checker
                    .get_type_for_binding_element_parent(parent, crate::prelude::CheckMode::NORMAL)
            }
            SyntaxKind::BinaryExpression if parent.left(ast) == pattern => {
                self.checker.typed_facts().expression(parent.right(ast))?.ty
            }
            _ => return None,
        };
        if iterated.is_nil() {
            return None;
        }
        self.host_iterator(iterated)
    }

    /// The finding of the value `iterated`, which the host iterates: its
    /// type's `[Symbol.iterator]` has a call signature with type
    /// parameters.
    fn host_iterator(&mut self, ty: TypeId) -> Option<Finding> {
        let apparent = self.checker.get_apparent_type(ty);
        let name = self
            .checker
            .get_property_name_for_known_symbol_name("iterator");
        // (A name no declaration has is no member: looked up, not interned.)
        let name = self.ast.names.find(&name)?;
        let member = self.checker.get_property_of_type(apparent, &name);
        if member.is_nil() {
            return None;
        }
        let member_ty = self.checker.get_type_of_symbol(member);
        let generic = self
            .checker
            .get_signatures_of_type(member_ty, SignatureKind::CALL)
            .iter()
            .any(|signature| !self.checker.sig(*signature).type_parameters.is_empty());
        generic.then_some(Finding::HostIterator { iterated: ty })
    }

    /// The message and help of `finding`.
    fn message(&mut self, finding: &Finding) -> (String, Vec<String>) {
        match *finding {
            Finding::Flow {
                value,
                slot,
                rejection,
            } => self.flow_message(value, slot, rejection),
            Finding::Override {
                method,
                owner,
                mismatch,
            } => {
                let owner = self.owner_name(owner);
                self.method_message(method, &owner, Role::Overrides, mismatch)
            }
            Finding::Implements {
                method,
                interface,
                mismatch,
            } => {
                let interface = self.owner_name(interface);
                self.method_message(method, &interface, Role::Implements, mismatch)
            }
            Finding::ChainCall { callee } => {
                let callee = self.checker.type_to_string(callee);
                (
                    format!("a call in an optional chain of a value of the generic function type `{callee}`"),
                    vec![
                        "an optional chain calls a function value with no type arguments, and the runtime gives a generic function its type arguments at each call".to_string(),
                        "call the value outside the chain, where it is no `undefined` (after a test of it, or with `!`), which passes the call's type arguments".to_string(),
                    ],
                )
            }
            Finding::UnionCallee { callee, generic } => {
                let callee = self.checker.type_to_string(callee);
                let generic = self.checker.type_to_string(generic);
                (
                    format!(
                        "a call of a value of the union type `{callee}`, which has the generic member `{generic}`"
                    ),
                    vec![
                        "the runtime cannot pass the call's type arguments to whichever function the value holds".to_string(),
                        "choose between the functions in the call itself, `(flag ? f : g)(x)`, which instantiates the generic one there, or call each function where it is known".to_string(),
                    ],
                )
            }
            Finding::HeldResult { result } => {
                let result = self.checker.type_to_string(result);
                (
                    format!(
                        "a call whose generic result `{result}` TypeScript infers from a generic argument is held as a value"
                    ),
                    held_help(&result),
                )
            }
            Finding::HeldAtGeneric { generic } => {
                let generic = self.checker.type_to_string(generic);
                (
                    format!(
                        "a call whose type arguments TypeScript infers from the type parameters of the generic function type `{generic}` is held at that type"
                    ),
                    held_help(&generic),
                )
            }
            Finding::HostIterator { iterated } => {
                let iterated = self.checker.type_to_string(iterated);
                (
                    format!("the iterator of a value of the type `{iterated}` is generic"),
                    vec![
                        "a spread or an array pattern iterates the value with no type arguments, and the runtime gives a generic method its type arguments at each call".to_string(),
                        "declare `[Symbol.iterator]` without type parameters".to_string(),
                    ],
                )
            }
        }
    }

    /// The member of `plain` that has no type parameters, where it is a
    /// union that a value of the generic function type `generic` fits more
    /// than one member of (I-259); else `plain`.
    fn plain_member(&mut self, generic: TypeId, plain: TypeId) -> TypeId {
        if !self.checker.ty(plain).flags.intersects(TypeFlags::UNION) {
            return plain;
        }
        fitting_members(self.checker, generic, plain)
            .into_iter()
            .find(|(_, signatures)| {
                signatures
                    .iter()
                    .all(|signature| self.checker.sig(*signature).type_parameters.is_empty())
            })
            .map_or(plain, |(member, _)| member)
    }

    /// The message and help of a flow of a value of `value` received as
    /// `slot` that the row rejects.
    fn flow_message(
        &mut self,
        value: TypeId,
        slot: TypeId,
        rejection: Rejection,
    ) -> (String, Vec<String>) {
        let value_text = self.checker.type_to_string(value);
        let slot_text = self.checker.type_to_string(slot);
        match rejection {
            Rejection::Nested { generic, plain } => {
                let plain = self.plain_member(generic, plain);
                let generic = self.checker.type_to_string(generic);
                let plain = self.checker.type_to_string(plain);
                (
                    format!(
                        "a value of the type `{value_text}` is used as `{slot_text}`: it holds the generic function type `{generic}` where `{slot_text}` holds `{plain}`, which takes no type arguments"
                    ),
                    vec![
                        "a generic function becomes a function type without type parameters only where it is assigned, passed, returned or cast itself, which fixes its type arguments there; inside an object, an array, a union or a function's parameter or result it keeps its own, and the runtime would call it without them".to_string(),
                        format!(
                            "hold there a function of the type `{plain}` that calls the generic one, which passes it the type arguments its call infers, or declare the place with the generic type `{generic}`"
                        ),
                    ],
                )
            }
            Rejection::OtherPositions { generic, other } => {
                let generic = self.checker.type_to_string(generic);
                let other = self.checker.type_to_string(other);
                (
                    format!(
                        "the generic function type `{generic}` is used as the generic function type `{other}`, whose type parameters differ by position"
                    ),
                    vec![
                        "a generic function takes its type arguments by position: a call through the other type would pass them in its order, count and bounds".to_string(),
                        format!(
                            "declare the place with the type parameters of `{generic}`, in the same order and with the same bounds, or hold there a generic function of the type `{other}` that calls this one with its own type arguments"
                        ),
                    ],
                )
            }
            Rejection::Bound {
                generic,
                plain,
                declared,
            } => {
                let declared = self.checker.type_to_string(declared);
                let member = self.plain_member(generic, plain);
                let plain_text = self.checker.type_to_string(member);
                let generic_text = self.checker.type_to_string(generic);
                let message = if generic == value && member != plain {
                    let bound = self.checker.type_to_string(plain);
                    format!(
                        "a value of the type `{value_text}` is used as `{declared}`, whose bound `{bound}` holds `{plain_text}`, which takes no type arguments"
                    )
                } else if generic == value {
                    format!(
                        "a value of the type `{value_text}` is used as `{declared}`, whose bound `{plain_text}` takes no type arguments"
                    )
                } else {
                    format!(
                        "a value of the type `{value_text}` is used as `{declared}`: it holds the generic function type `{generic_text}` where the bound of `{declared}` holds `{plain_text}`, which takes no type arguments"
                    )
                };
                (
                    message,
                    vec![
                        "a value given to a type parameter is used through its bound: the callee's body calls a generic function it holds as the bound's function type, with no type arguments, and the runtime gives a generic function its type arguments at each call".to_string(),
                        format!(
                            "hold there a function of the type `{plain_text}` that calls the generic one, which passes it the type arguments its call infers, or declare the type parameter's bound with the generic type `{generic_text}` where it holds `{plain_text}`"
                        ),
                    ],
                )
            }
            Rejection::Overloads { generic, slot } => {
                let generic = self.checker.type_to_string(generic);
                let slot = self.checker.type_to_string(slot);
                (
                    format!(
                        "the generic function type `{generic}` is used as `{slot}`, which has several call signatures"
                    ),
                    vec![
                        "TypeScript instantiates the generic function once for each signature, and one function value cannot hold the instances".to_string(),
                        format!(
                            "declare the place with the generic function's own type `{generic}`, or with one call signature; where the signatures are a parameter's of a method of a union (`(xs: A[] | B[]).map`), pass a function whose parameters take every signature's arguments and that calls the generic one"
                        ),
                    ],
                )
            }
        }
    }

    /// The name a class or an interface `owner` is written by in a message:
    /// its symbol's (`Base`, not the `typeof Base` of a static member's
    /// owner), or its text where it has none.
    fn owner_name(&mut self, owner: TypeId) -> String {
        let symbol = self.checker.ty(owner).symbol;
        if symbol.is_nil() {
            return self.checker.type_to_string(owner);
        }
        text_of(self.ast.names.text(&self.checker.sym(symbol).name))
    }

    /// The message and help of a generic method `method` that differs so
    /// from `owner`'s method of its name, which it overrides or implements.
    fn method_message(
        &mut self,
        method: Node,
        owner: &str,
        role: Role,
        mismatch: Mismatch,
    ) -> (String, Vec<String>) {
        let name = self.method_name(method);
        let other = match role {
            Role::Overrides => format!("the method it overrides, `{owner}.{name}`"),
            Role::Implements => format!("`{owner}.{name}`, which it implements"),
        };
        let why = format!(
            "a call through `{owner}` passes the type arguments of `{owner}.{name}`, and the runtime gives a generic method its type arguments at each call, by position"
        );
        match mismatch {
            Mismatch::Plain => (
                format!("method `{name}` declares type parameters, but {other}, does not"),
                vec![
                    why,
                    format!(
                        "declare the same type parameters on `{owner}.{name}`, or declare this method without them, with the types it takes"
                    ),
                ],
            ),
            Mismatch::OtherPositions => (
                format!(
                    "the type parameters of method `{name}` differ by position from those of {other}"
                ),
                vec![
                    why,
                    format!(
                        "declare this method with the type parameters of `{owner}.{name}`, in the same order and with the same bounds"
                    ),
                ],
            ),
        }
    }

    /// The name of the method declaration `method`, as written.
    fn method_name(&self, method: Node) -> String {
        let name = method.name(self.ast);
        if name.is_nil() {
            return String::new();
        }
        text_of(&get_text_of_node(self.ast, name))
    }
}

/// A type a value comes from, with the type that receives it.
type Pair = (TypeId, TypeId);

/// What the walk of a value's pairs finds at one ([`Rule::enter_pair`]).
enum EnteredPair {
    /// A form of the row.
    Rejected(Rejection),
    /// A generic function passed as it is, which the walk does not enter.
    Passed,
    /// The pairs below it; `None` where the budget is spent.
    Below(Option<Vec<Pair>>),
}

/// What a walk of types, or of pairs of them, explored.
struct Explored<N> {
    /// Each one explored, with the ones below it.
    below: FxHashMap<N, Vec<N>>,
    /// Those below which the walk is not known to have explored all.
    unfinished: Vec<N>,
    /// Those above one that the checker's nesting kept the walk from, which
    /// another path may reach.
    skipped: Vec<N>,
    /// Whether a bound, or the checker's nesting, kept the walk from one,
    /// which another path may reach.
    stopped: bool,
}

impl<N> Default for Explored<N> {
    fn default() -> Self {
        Explored {
            below: FxHashMap::default(),
            unfinished: Vec::new(),
            skipped: Vec::new(),
            stopped: false,
        }
    }
}

impl<N: Copy + Eq + Hash> Explored<N> {
    /// `node` entered, `below` the ones below it: explored, unless the
    /// budget is spent (`None`).
    fn enter(&mut self, node: N, below: Option<Vec<N>>) {
        match below {
            Some(below) => {
                self.below.insert(node, below);
            }
            None => self.cut(node),
        }
    }

    /// The walk's depth or the budget kept it from one below `node`.
    fn cut(&mut self, node: N) {
        self.stopped = true;
        self.unfinished.push(node);
    }

    /// The checker's nesting kept the walk from one below `node`.
    fn skip(&mut self, node: N) {
        self.stopped = true;
        self.skipped.push(node);
    }

    /// The walk ends at a finding, met by the breadth-first walk `order` at
    /// the end of `path`: what is below the path is not known, nor below what
    /// that walk had still to explore, nor below what a bound stopped the
    /// walk before it at (`cuts`).
    fn end_at(&mut self, path: Vec<N>, order: &BreadthFirst<N>, cuts: Vec<N>) {
        self.unfinished.extend(path);
        let below = &self.below;
        let unknown = order.queue.iter().filter(|node| !below.contains_key(node));
        self.unfinished.extend(unknown.copied());
        self.unfinished.extend(cuts);
        self.unfinished.append(&mut self.skipped);
    }
}

/// The order of a breadth-first walk of types, or of pairs of them: each
/// reached once, by a shortest path from the root.
struct BreadthFirst<N> {
    queue: VecDeque<N>,
    /// Each node reached, with the one above it on its path (none of the
    /// root).
    above: FxHashMap<N, Option<N>>,
}

impl<N: Copy + Eq + Hash> BreadthFirst<N> {
    fn from(root: N) -> Self {
        BreadthFirst {
            queue: VecDeque::from([root]),
            above: FxHashMap::from_iter([(root, None)]),
        }
    }

    fn is_reached(&self, node: N) -> bool {
        self.above.contains_key(&node)
    }

    fn reach(&mut self, node: N, above: N) {
        self.above.insert(node, Some(above));
        self.queue.push_back(node);
    }

    /// The path from the root to `node`, both included.
    fn path(&self, node: N) -> Vec<N> {
        let mut path: Vec<N> =
            std::iter::successors(Some(node), |at| self.above.get(at).copied().flatten()).collect();
        path.reverse();
        path
    }
}

/// For each of `seeds`, its nodes and those of `below` (each node with the
/// ones below it) from which one of them is reached.
fn reaching<N: Copy + Eq + Hash, const COUNT: usize>(
    below: &FxHashMap<N, Vec<N>>,
    seeds: [&[N]; COUNT],
) -> [FxHashSet<N>; COUNT] {
    let mut above: FxHashMap<N, Vec<N>> = FxHashMap::default();
    if seeds.iter().any(|seeds| !seeds.is_empty()) {
        for (node, children) in below {
            for child in children {
                above.entry(*child).or_default().push(*node);
            }
        }
    }
    seeds.map(|seeds| {
        let mut found = FxHashSet::default();
        let mut stack = seeds.to_vec();
        while let Some(node) = stack.pop() {
            if found.insert(node) {
                stack.extend(above.get(&node).into_iter().flatten().copied());
            }
        }
        found
    })
}

/// The pairs the relation relates below a value of `value` received
/// as `receiver`, each as (the type a value comes from, the type that
/// receives it).
fn pairs(
    checker: &mut Checker<'_>,
    ast: &Ast,
    value: TypeId,
    receiver: TypeId,
) -> Vec<(TypeId, TypeId)> {
    let value_flags = checker.ty(value).flags;
    let receiver_flags = checker.ty(receiver).flags;
    // A union's every member is received.
    if value_flags.intersects(TypeFlags::UNION) {
        return union_members(checker, value)
            .into_iter()
            .map(|member| (member, receiver))
            .collect();
    }
    // A value received by a union is related to its first member it is
    // assignable to, in the union's order (`typeRelatedToSomeType`).
    if receiver_flags.intersects(TypeFlags::UNION) {
        let members = union_members(checker, receiver);
        if members.contains(&value) {
            return Vec::new();
        }
        return members
            .into_iter()
            .find(|member| checker.is_type_assignable_to(value, *member))
            .map(|member| vec![(value, member)])
            .unwrap_or_default();
    }
    // A type parameter's value, or one of a type built from one (an
    // indexed access, a conditional type), is received through its base
    // constraint.
    if value_flags.intersects(TypeFlags::INSTANTIABLE) {
        let constraint = checker.get_base_constraint_of_type(value);
        return if constraint.is_nil() || constraint == value {
            Vec::new()
        } else {
            vec![(constraint, receiver)]
        };
    }
    if !value_flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
        || !receiver_flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
    {
        return Vec::new();
    }
    let mut pairs = Vec::new();
    // Two references to one generic type: their type arguments, by
    // their variances (`structuredTypeRelatedTo`).
    if let (Some(target), Some(receiver_target)) = (
        reference_target(checker, value),
        reference_target(checker, receiver),
    ) && target == receiver_target
        && !checker.is_tuple_type(value)
    {
        let variances = checker.get_variances(target);
        let arguments = checker.get_type_arguments(value);
        let receiver_arguments = checker.get_type_arguments(receiver);
        for ((variance, argument), receiver_argument) in variances
            .iter()
            .zip(arguments.iter())
            .zip(receiver_arguments.iter())
        {
            let variance = *variance & VarianceFlags::VARIANCE_MASK;
            if variance == VarianceFlags::INDEPENDENT {
                continue;
            }
            if variance != VarianceFlags::CONTRAVARIANT {
                pairs.push((*argument, *receiver_argument));
            }
            if variance != VarianceFlags::COVARIANT {
                pairs.push((*receiver_argument, *argument));
            }
        }
        return pairs;
    }
    let value_apparent = checker.get_apparent_type(value);
    let receiver_apparent = checker.get_apparent_type(receiver);
    // Call signatures: the receiver's parameters are what the value's
    // function receives; its result what it gives.
    let value_signatures = checker.get_signatures_of_type(value_apparent, SignatureKind::CALL);
    let receiver_signatures =
        checker.get_signatures_of_type(receiver_apparent, SignatureKind::CALL);
    if let [value_signature] = value_signatures.as_ref() {
        for receiver_signature in receiver_signatures.iter() {
            let count = checker
                .get_parameter_count(*receiver_signature)
                .max(checker.get_parameter_count(*value_signature));
            for position in 0..count {
                let received = checker.get_type_at_position(*receiver_signature, position);
                let parameter = checker.get_type_at_position(*value_signature, position);
                pairs.push((received, parameter));
            }
            pairs.push((
                checker.get_return_type_of_signature(*value_signature),
                checker.get_return_type_of_signature(*receiver_signature),
            ));
        }
    }
    // Properties by name: of an array or a tuple at another its elements
    // alone, as the relation reads them (a read-only array's by their index
    // signatures, a tuple's by position), and no method, whose parameters
    // would give the pair the other way round, which nothing relates.
    let by_elements =
        checker.is_array_or_tuple_type(value) && checker.is_array_or_tuple_type(receiver);
    for property in checker.get_properties_of_type(receiver_apparent).iter() {
        let name = checker.sym(*property).name.clone();
        if by_elements && !crate::checker::is_numeric_literal_name(&text_of(ast.names.text(&name)))
        {
            continue;
        }
        let own = checker.get_property_of_type(value_apparent, &name);
        // (An array's or an iterator's at the prelude's `Iterable`, D-1288.)
        let own = checker.hook_iterable_member(value_apparent, own, *property);
        if own.is_nil() {
            continue;
        }
        pairs.push((
            checker.get_type_of_symbol(own),
            checker.get_type_of_symbol(*property),
        ));
    }
    // Index signatures (`typeRelatedToIndexInfo`): the value's index
    // signature that applies to the key, or where it has none its
    // properties whose names the key takes (`membersRelatedToIndexer`).
    for index in checker.get_index_infos_of_type(receiver_apparent).iter() {
        let (key, received) = {
            let info = checker.index_info(*index);
            (info.key_type, info.value_type)
        };
        let own = checker.get_applicable_index_info(value_apparent, key);
        if own.is_some() {
            pairs.push((checker.index_info(own).value_type, received));
            continue;
        }
        let numeric = key == checker.number_type;
        for property in checker.get_properties_of_type(value_apparent).iter() {
            let name = text_of(ast.names.text(&checker.sym(*property).name));
            let applies = if numeric {
                crate::checker::is_numeric_literal_name(&name)
            } else {
                key == checker.string_type && !name.starts_with("__@")
            };
            if applies {
                pairs.push((checker.get_type_of_symbol(*property), received));
            }
        }
    }
    pairs
}

/// How a value of the generic function type `own` flows into `slot`, as
/// the relation reads it (`compareSignaturesRelated`): its one call
/// signature (of `slot`, or of the callable member of a union that the
/// relation relates the value to) is the target's.
fn conversion_at(checker: &mut Checker<'_>, own: TypeId, slot: TypeId) -> RootConversion {
    if own == slot {
        return RootConversion::None;
    }
    let members = if checker.ty(slot).flags.intersects(TypeFlags::UNION) {
        union_members(checker, slot)
    } else {
        vec![slot]
    };
    if members.contains(&own) {
        return RootConversion::None;
    }
    let mut callable = Vec::new();
    for member in members {
        let apparent = checker.get_apparent_type(member);
        let signatures = checker.get_signatures_of_type(apparent, SignatureKind::CALL);
        if !signatures.is_empty() {
            callable.push((member, signatures));
        }
    }
    // The member the value is converted to: the only callable one, or the
    // one callable member the value is assignable to; none where it is
    // assignable to none (the checker's error). Where it is assignable to
    // several, TypeScript's relation holds by each, and no one instance is
    // what the program means: the union's order (the first member,
    // `typeRelatedToSomeType`) is no fact of the program (review round 2).
    let chosen = match callable.as_slice() {
        [] => return RootConversion::None,
        [only] => only.clone(),
        _ => {
            let fitting: Vec<(TypeId, _)> = callable
                .into_iter()
                .filter(|(member, _)| checker.is_type_assignable_to(own, *member))
                .collect();
            match fitting.as_slice() {
                [one] => one.clone(),
                [] => return RootConversion::Unrelated { slot },
                // Where each member it fits takes it as it is (of its type
                // parameters by position), no instance is chosen: passed
                // as it is (INT-049, D-328).
                [first, ..] => {
                    let source = sole_generic_signature(checker, own);
                    let all_same = source.is_some_and(|source| {
                        fitting
                            .iter()
                            .all(|(_, signatures)| match signatures.as_ref() {
                                [target] => {
                                    !checker.sig(*target).type_parameters.is_empty()
                                        && same_positions(checker, source, *target)
                                }
                                _ => false,
                            })
                    });
                    if all_same {
                        return RootConversion::Same { member: first.0 };
                    }
                    return RootConversion::Ambiguous { slot };
                }
            }
        }
    };
    let (member, signatures) = chosen;
    let [target] = signatures.as_ref() else {
        return RootConversion::Rejected(Rejection::Overloads {
            generic: own,
            slot: member,
        });
    };
    let target = *target;
    if checker.sig(target).type_parameters.is_empty() {
        return RootConversion::Instantiate {
            member,
            signature: target,
        };
    }
    let Some(source) = sole_generic_signature(checker, own) else {
        return RootConversion::None;
    };
    if same_positions(checker, source, target) {
        RootConversion::Same { member }
    } else {
        RootConversion::Rejected(Rejection::OtherPositions {
            generic: own,
            other: member,
        })
    }
}

/// The members of the union `slot` a value of the generic function type
/// `own` fits where [`conversion_at`] finds it fits more than one
/// (`RootConversion::Ambiguous`): each callable member it is assignable
/// to, with its call signatures, in the union's order.
pub(crate) fn fitting_members(
    checker: &mut Checker<'_>,
    own: TypeId,
    slot: TypeId,
) -> Vec<(TypeId, Vec<SignatureId>)> {
    let members = if checker.ty(slot).flags.intersects(TypeFlags::UNION) {
        union_members(checker, slot)
    } else {
        vec![slot]
    };
    // (The same filter as `conversion_at`'s, callable then assignable,
    // which is kept as the rule's own: a change there is one here.)
    let mut fitting = Vec::new();
    for member in members {
        let apparent = checker.get_apparent_type(member);
        let signatures = checker.get_signatures_of_type(apparent, SignatureKind::CALL);
        if !signatures.is_empty() && checker.is_type_assignable_to(own, member) {
            fitting.push((member, signatures.to_vec()));
        }
    }
    fitting
}

/// How the value of the expression `node`, of a generic function type,
/// flows where it is ([`slot_type`]).
pub(crate) fn root_conversion(
    checker: &mut Checker<'_>,
    ast: &Ast,
    positions: &mut ArgumentPositions,
    node: Node,
) -> RootConversion {
    checker.begin_query();
    // (Its own type first, then the slot, as before `root_conversion_at`
    // split off, which reads the own type again from the facts.)
    if value_type_of(checker, ast, node).is_none() {
        return RootConversion::None;
    }
    let Some(slot) = slot_type(checker, ast, node) else {
        return RootConversion::None;
    };
    root_conversion_at(checker, ast, positions, (node, slot))
}

/// [`root_conversion`] of the expression `node` at the slot `slot`: its
/// own, or (the lowering's) the member of a rest parameter's union that
/// TypeScript's relation relates the call's arguments to, an element of
/// which the argument flows into (I-412, D-485).
pub(crate) fn root_conversion_at(
    checker: &mut Checker<'_>,
    ast: &Ast,
    positions: &mut ArgumentPositions,
    (node, slot): (Node, TypeId),
) -> RootConversion {
    // (The caller begins the query: the rule's reads the slot in it.)
    let Some(own) = value_type_of(checker, ast, node) else {
        return RootConversion::None;
    };
    let conversion = conversion_at(checker, own, slot);
    // A flow the checker rejected is its error's, no form of the row's.
    if matches!(conversion, RootConversion::Rejected(_))
        && !checker.is_type_assignable_to(own, slot)
    {
        return RootConversion::Unrelated { slot };
    }
    if !matches!(
        conversion,
        RootConversion::None | RootConversion::Instantiate { .. } | RootConversion::Same { .. }
    ) {
        return conversion;
    }
    // An argument whose parameter names the callee's type parameters is
    // received through their bounds too (I-232).
    if let Some(Through { declared, bounded }) = through_bounds(checker, ast, positions, node) {
        match conversion_at(checker, own, bounded) {
            RootConversion::Instantiate { member, .. }
            | RootConversion::Ambiguous { slot: member } => {
                return RootConversion::Rejected(Rejection::Bound {
                    generic: own,
                    plain: member,
                    declared,
                });
            }
            RootConversion::Rejected(rejection) => return RootConversion::Rejected(rejection),
            RootConversion::None
            | RootConversion::Same { .. }
            | RootConversion::Unrelated { .. } => {}
        }
    }
    conversion
}

/// The parameter an argument is received by, through its callee's type
/// parameters' bounds ([`through_bounds`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Through {
    /// The parameter's declared type, which names the callee's type
    /// parameters (`F`, `{ g: F }`).
    pub(crate) declared: TypeId,
    /// That type with each of them replaced by its base constraint.
    pub(crate) bounded: TypeId,
}

/// The argument `node` (in parentheses or a `satisfies`, or not) of a
/// call or a `new` whose resolved signature instantiates a declaration
/// of type parameters ([`argument_site`]).
pub(crate) struct ArgumentSite {
    /// The declaration's signature.
    target: SignatureId,
    /// The argument's position.
    position: i32,
    /// The declaration's type parameters.
    parameters: Vec<TypeId>,
    /// The type arguments the call resolved them to, one each.
    arguments: Vec<TypeId>,
}

/// The position of each argument of the calls asked about, as
/// TypeScript's `getEffectiveCallArguments` counts them (a spread of a
/// tuple one per element, any other argument one), found once per call.
#[derive(Default)]
pub(crate) struct ArgumentPositions {
    of_call: FxHashMap<Node, Rc<[i32]>>,
    /// Whether each spread argument asked about spreads a tuple literal
    /// of no spread of its own, whose elements are arguments one each.
    literal_spreads: FxHashMap<Node, bool>,
}

impl ArgumentPositions {
    /// Whether the spread argument `spread` spreads a literal of a tuple
    /// type with no spread among its elements (`f(...[a, b])`), whose
    /// elements are effective arguments of their own, at their indexes.
    pub(crate) fn is_tuple_literal_spread(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        spread: Node,
    ) -> bool {
        if let Some(known) = self.literal_spreads.get(&spread) {
            return *known;
        }
        let operand = skip_parentheses(ast, spread.expression(ast));
        let tuple_literal = operand.kind(ast) == SyntaxKind::ArrayLiteralExpression
            && checker
                .typed_facts()
                .expression(operand)
                .is_some_and(|facts| checker.is_tuple_type(facts.ty))
            && !operand
                .elements(ast)
                .iter()
                .any(|element| element.kind(ast) == SyntaxKind::SpreadElement);
        self.literal_spreads.insert(spread, tuple_literal);
        tuple_literal
    }

    /// The position of the first effective argument the argument at
    /// `index` of `call` gives.
    fn of(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        call: Node,
        index: usize,
    ) -> Option<i32> {
        if let Some(positions) = self.of_call.get(&call) {
            return positions.get(index).copied();
        }
        let arguments = call.arguments(ast);
        let mut positions = Vec::with_capacity(arguments.len());
        let mut next = 0i32;
        for argument in arguments.iter() {
            positions.push(next);
            let count = if argument.kind(ast) == SyntaxKind::SpreadElement {
                spread_count(checker, argument.expression(ast))
            } else {
                1
            };
            next = next.saturating_add(count);
        }
        let positions: Rc<[i32]> = positions.into();
        let position = positions.get(index).copied();
        self.of_call.insert(call, positions);
        position
    }
}

/// How many effective arguments the spread of `expression` gives: a
/// tuple's elements, one each, and one for any other value.
fn spread_count(checker: &mut Checker<'_>, expression: Node) -> i32 {
    let Some(ty) = checker
        .typed_facts()
        .expression(expression)
        .map(|facts| facts.ty)
    else {
        return 1;
    };
    if !checker.is_tuple_type(ty) {
        return 1;
    }
    i32::try_from(checker.get_element_types(ty).len()).unwrap_or(i32::MAX)
}

/// The index of `node` in `list`, whose nodes are in source order: a
/// binary search by position.
fn index_in(ast: &Ast, list: crate::prelude::NodeSlice<'_>, node: Node) -> Option<usize> {
    let start = node.pos(ast);
    let (mut low, mut high) = (0usize, list.len());
    while low < high {
        let middle = low.midpoint(high);
        let at = list.get(middle);
        if at.pos(ast) < start {
            low = middle.saturating_add(1);
        } else {
            high = middle;
        }
    }
    // (A read past the end latches an internal failure.)
    (low < list.len() && list.get(low) == node).then_some(low)
}

/// The site of the argument `node` (in parentheses or a `satisfies`, or
/// not), or of an element of a tuple literal spread as arguments
/// (`f(...[id])`), where the call or the `new` resolves to an instance of
/// a declaration of type parameters, at the position TypeScript reads it
/// at (`getEffectiveCallArguments`; [`ArgumentPositions`]).
pub(crate) fn argument_site(
    checker: &mut Checker<'_>,
    ast: &Ast,
    positions: &mut ArgumentPositions,
    node: Node,
) -> Option<ArgumentSite> {
    let mut child = node;
    let mut parent = node.parent(ast);
    while is_value_wrapper(ast, parent) {
        child = parent;
        parent = parent.parent(ast);
    }
    // A substitution of a tagged template, the call of its tag (INT-045):
    // its position is after the template object's and the substitutions
    // before it (`getEffectiveCallArguments`).
    if parent.kind(ast) == SyntaxKind::TemplateSpan {
        let template = parent.parent(ast);
        let tagged = template.parent(ast);
        if tagged.kind(ast) != SyntaxKind::TaggedTemplateExpression {
            return None;
        }
        let index = index_in(ast, template.template_spans(ast).nodes(ast), parent)?;
        let position = i32::try_from(index).ok()?.checked_add(1)?;
        return site_at(checker, tagged, position);
    }
    // An element of an array literal spread as arguments: its position
    // is the spread's and its index in a tuple literal.
    let mut element = None;
    if parent.kind(ast) == SyntaxKind::ArrayLiteralExpression
        && parent.parent(ast).kind(ast) == SyntaxKind::SpreadElement
    {
        let literal = parent;
        let spread = literal.parent(ast);
        // (Any other literal is the spread's operand as a whole,
        // `SpreadCall`.)
        if !positions.is_tuple_literal_spread(checker, ast, spread) {
            return None;
        }
        let index = index_in(ast, literal.elements(ast), child)?;
        element = Some(i32::try_from(index).ok()?);
        child = spread;
        parent = spread.parent(ast);
    }
    if !matches!(
        parent.kind(ast),
        SyntaxKind::CallExpression | SyntaxKind::NewExpression
    ) {
        return None;
    }
    // (Its signature first: a call of no generic declaration reads no
    // positions.)
    let site = site_at(checker, parent, 0)?;
    let index = index_in(ast, parent.arguments(ast), child)?;
    let start = positions.of(checker, ast, parent, index)?;
    Some(ArgumentSite {
        position: start.saturating_add(element.unwrap_or(0)),
        ..site
    })
}

/// The site at the effective argument `position` of the call-like `call`,
/// where it resolves to an instance of a declaration of type parameters.
fn site_at(checker: &mut Checker<'_>, call: Node, position: i32) -> Option<ArgumentSite> {
    let resolved = checker.typed_facts().expression(call)?.signature?;
    let target = checker.sig(resolved).target;
    if target.is_nil() {
        return None;
    }
    let parameters = checker.sig(target).type_parameters.to_vec();
    if parameters.is_empty() {
        return None;
    }
    let arguments = checker
        .resolved_type_arguments(resolved)
        .filter(|arguments| arguments.len() == parameters.len())?
        .to_vec();
    Some(ArgumentSite {
        target,
        position,
        parameters,
        arguments,
    })
}

impl ArgumentSite {
    /// The type arguments the call resolved, one per type parameter.
    pub(crate) fn type_arguments(&self) -> &[TypeId] {
        &self.arguments
    }

    /// The declaration's type parameters, one per type argument.
    pub(crate) fn type_parameters(&self) -> &[TypeId] {
        &self.parameters
    }

    /// Where the argument is received through the bounds of the type
    /// parameters `read` marks (by position): TypeScript infers such a
    /// type argument from the value (`F` as the value's own generic type,
    /// I-232), the slot there is the value's own type, and the callee's
    /// body reads the parameter through the type parameter's base
    /// constraint (`getBaseConstraintOfType`, `getApparentType`), so a
    /// generic function the value holds is called there as the bound
    /// holds it. The declared type of the declaration at the argument's
    /// position (`getTypeAtPosition`), and that type instantiated with
    /// each marked type parameter mapped to its base constraint (`unknown`
    /// for one of none) at the call's type arguments, and each other to its
    /// type argument; `None` where none is marked. (The rule reads the
    /// bound whatever the body does with the value, as G1 reads a type:
    /// a body that never calls it through the bound is rejected too.)
    pub(crate) fn through(&self, checker: &mut Checker<'_>, read: &[bool]) -> Option<Through> {
        if !read.iter().any(|read| *read) {
            return None;
        }
        // A bound is read at the call's type arguments (`F extends (x: A)
        // => B` at the call's `A` and `B`), as the callee's body reads it
        // for the call.
        let at_call = checker.new_type_mapper(&self.parameters, &self.arguments);
        let mut targets = Vec::with_capacity(self.parameters.len());
        for ((parameter, argument), read) in self.parameters.iter().zip(&self.arguments).zip(read) {
            if !*read {
                targets.push(*argument);
                continue;
            }
            let bound = checker.get_base_constraint_of_type(*parameter);
            targets.push(if bound.is_nil() {
                checker.unknown_type
            } else {
                checker.instantiate_type(bound, at_call)
            });
        }
        let declared = checker.get_type_at_position(self.target, self.position);
        let mapper = checker.new_type_mapper(&self.parameters, &targets);
        let bounded = checker.instantiate_type(declared, mapper);
        // A parameter that names no type parameter read so is received
        // at the call's own type (`b` of `f<F>(b: (x: string) => string,
        // g: F)`), as any argument.
        let at_call_type = checker.instantiate_type(declared, at_call);
        (bounded != at_call_type).then_some(Through { declared, bounded })
    }
}

/// A spread argument of a call or a `new` ([`SpreadCall::of`]).
pub(crate) struct SpreadCall {
    call: Node,
    /// The spread's index among the call's arguments.
    index: usize,
    /// The spread's operand.
    operand: Node,
    /// The call's resolved signature.
    resolved: SignatureId,
    /// The declaration's signature, its type parameters and the call's
    /// type arguments, where it has type parameters.
    generic: Option<(SignatureId, Vec<TypeId>, Vec<TypeId>)>,
}

/// One element of a spread argument and where it is received.
pub(crate) struct SpreadFlow {
    /// The element's type: a tuple's element, or an array's.
    pub(crate) element: TypeId,
    /// The parameter's type at its position, at the call.
    pub(crate) slot: TypeId,
    /// That parameter received through its type parameters' bounds.
    pub(crate) through: Option<Through>,
}

impl SpreadCall {
    /// The spread argument `spread` (a `SpreadElement` among a call's or a
    /// `new`'s arguments) with its call's facts.
    pub(crate) fn of(checker: &mut Checker<'_>, ast: &Ast, spread: Node) -> Option<SpreadCall> {
        let call = spread.parent(ast);
        if !matches!(
            call.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) {
            return None;
        }
        let resolved = checker.typed_facts().expression(call)?.signature?;
        let index = index_in(ast, call.arguments(ast), spread)?;
        let target = checker.sig(resolved).target;
        let generic = if target.is_nil() {
            None
        } else {
            let parameters = checker.sig(target).type_parameters.to_vec();
            let arguments = checker
                .resolved_type_arguments(resolved)
                .filter(|arguments| arguments.len() == parameters.len())
                .map(|arguments| arguments.to_vec());
            match arguments {
                Some(arguments) if !parameters.is_empty() => Some((target, parameters, arguments)),
                _ => None,
            }
        };
        Some(SpreadCall {
            call,
            index,
            operand: spread.expression(ast),
            resolved,
            generic,
        })
    }

    /// The call's type arguments, one per type parameter (none where its
    /// callee has no type parameters).
    pub(crate) fn type_arguments(&self) -> &[TypeId] {
        self.generic
            .as_ref()
            .map_or(&[], |(_, _, arguments)| arguments.as_slice())
    }

    /// The declaration's type parameters, one per type argument.
    pub(crate) fn type_parameters(&self) -> &[TypeId] {
        self.generic
            .as_ref()
            .map_or(&[], |(_, parameters, _)| parameters.as_slice())
    }

    /// Each element of the spread with where it is received: a tuple's
    /// element at the spread's position and on, one each; an array's
    /// element at the rest parameter; through the bounds of the type parameters `read`
    /// marks (by position, as [`ArgumentSite::through`] reads them).
    pub(crate) fn flows(
        &self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        positions: &mut ArgumentPositions,
        read: &[bool],
    ) -> Vec<SpreadFlow> {
        let Some(operand) = checker
            .typed_facts()
            .expression(self.operand)
            .map(|facts| facts.ty)
        else {
            return Vec::new();
        };
        let Some(start) = positions.of(checker, ast, self.call, self.index) else {
            return Vec::new();
        };
        let elements: Vec<(TypeId, i32)> = if checker.is_tuple_type(operand) {
            // TypeScript's effective arguments: the tuple's elements (its
            // arity, `getElementTypes`), a rest element's as its array.
            let element_types = checker.get_element_types(operand);
            let mut elements = Vec::with_capacity(element_types.len());
            for ((index, element), position) in element_types.iter().enumerate().zip(start..) {
                let rest = checker
                    .target_tuple_type(operand)
                    .element_infos
                    .get(index)
                    .is_some_and(|info| info.flags.intersects(crate::prelude::ElementFlags::REST));
                let element = if rest {
                    checker.create_array_type(*element)
                } else {
                    *element
                };
                elements.push((element, position));
            }
            elements
        } else if checker.is_array_type(operand) {
            // An array is spread into the rest parameter (TypeScript
            // rejects one at a fixed parameter, TS2556): its element at the
            // rest's position, or at the spread's where there is none (a
            // program with that error); one flow, whatever the count.
            let element = checker.get_element_type_of_array_type(operand);
            let position = if checker.has_effective_rest_parameter(self.resolved) {
                let rest = checker.get_parameter_count(self.resolved).saturating_sub(1);
                start.max(rest)
            } else {
                start
            };
            vec![(element, position)]
        } else if let Some(element) = iterated_type(checker, operand) {
            // Any other iterable gives its iterated type's elements, at the
            // rest parameter as an array's (`checkSpreadExpression`).
            let position = if checker.has_effective_rest_parameter(self.resolved) {
                let rest = checker.get_parameter_count(self.resolved).saturating_sub(1);
                start.max(rest)
            } else {
                start
            };
            vec![(element, position)]
        } else {
            return Vec::new();
        };
        let mut flows = Vec::with_capacity(elements.len());
        for (element, position) in elements {
            let slot = checker.get_type_at_position(self.resolved, position);
            let through = self
                .generic
                .as_ref()
                .and_then(|(target, parameters, arguments)| {
                    ArgumentSite {
                        target: *target,
                        position,
                        parameters: parameters.clone(),
                        arguments: arguments.clone(),
                    }
                    .through(checker, read)
                });
            flows.push(SpreadFlow {
                element,
                slot,
                through,
            });
        }
        flows
    }
}

/// [`ArgumentSite::through`] of the argument `node` of a generic function
/// type ([`root_conversion`]): the type arguments read through their
/// bounds are those of a type with a generic call signature (a generic
/// function type, an interface of one), or a union or an intersection with
/// a member of one (`call<typeof load | typeof plain>(
/// load)`: the value reaches the bound there too, INT-050's review, round
/// 11).
pub(crate) fn through_bounds(
    checker: &mut Checker<'_>,
    ast: &Ast,
    positions: &mut ArgumentPositions,
    node: Node,
) -> Option<Through> {
    let site = argument_site(checker, ast, positions, node)?;
    let read: Vec<bool> = site
        .type_arguments()
        .iter()
        .map(|argument| {
            has_generic_call_signature(checker, *argument)
                || match &checker.ty(*argument).data {
                    TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
                    TypeData::Intersection(intersection) => {
                        intersection.union_or_intersection.types.to_vec()
                    }
                    _ => Vec::new(),
                }
                .into_iter()
                .any(|member| has_generic_call_signature(checker, member))
        })
        .collect();
    site.through(checker, &read)
}

impl Rejection {
    /// The type that receives the generic function the rejection names.
    pub(crate) fn slot(self) -> TypeId {
        match self {
            Rejection::Nested { plain, .. } => plain,
            Rejection::OtherPositions { other, .. } => other,
            Rejection::Overloads { slot, .. } => slot,
            Rejection::Bound { plain, .. } => plain,
        }
    }
}

/// Whether a value of the generic signature `source` runs at the generic
/// signature `target` as it is: the runtime passes a call's type arguments
/// by position, so `source`'s type parameters must be `target`'s by
/// position, of the same count and bounds (`compareTypeParametersIdentical`),
/// and `source` instantiated at `target`'s type parameters, in order, must
/// be assignable to `target` instantiated at its own (TypeScript's
/// relation of the two then holds by position, whatever its inference maps
/// a type parameter that no parameter or result names to).
pub(crate) fn same_positions(
    checker: &mut Checker<'_>,
    source: SignatureId,
    target: SignatureId,
) -> bool {
    let source_parameters = checker.sig(source).type_parameters.to_vec();
    let target_parameters = checker.sig(target).type_parameters.to_vec();
    if !checker.compare_type_parameters_identical(&source_parameters, &target_parameters) {
        return false;
    }
    let by_position = checker.get_signature_instantiation(source, &target_parameters, &[], 0);
    let own = checker.get_signature_instantiation(target, &target_parameters, &[], 0);
    let by_position = checker.get_or_create_type_from_signature(by_position);
    let own = checker.get_or_create_type_from_signature(own);
    checker.is_type_assignable_to(by_position, own)
}

/// A generic value of the type `own` and the generic function type
/// `member` it is passed at as it is (of its type parameters by position,
/// [`same_positions`]), each as its signature instantiated at `member`'s
/// type parameters, in order: what the relation compares their
/// parameters and results under (one type parameter for both sides).
fn by_position(checker: &mut Checker<'_>, own: TypeId, member: TypeId) -> Option<(TypeId, TypeId)> {
    let source = sole_generic_signature(checker, own)?;
    let apparent = checker.get_apparent_type(member);
    let target = match checker
        .get_signatures_of_type(apparent, SignatureKind::CALL)
        .as_ref()
    {
        [signature] => *signature,
        _ => return None,
    };
    let parameters = checker.sig(target).type_parameters.to_vec();
    if parameters.is_empty() {
        return None;
    }
    let value = checker.get_signature_instantiation(source, &parameters, &[], 0);
    let receiver = checker.get_signature_instantiation(target, &parameters, &[], 0);
    Some((
        checker.get_or_create_type_from_signature(value),
        checker.get_or_create_type_from_signature(receiver),
    ))
}

/// The one call signature, with type parameters, of the checker's type `t`.
pub(crate) fn sole_generic_signature(checker: &mut Checker<'_>, t: TypeId) -> Option<SignatureId> {
    match checker
        .get_signatures_of_type(t, SignatureKind::CALL)
        .as_ref()
    {
        [signature] if !checker.sig(*signature).type_parameters.is_empty() => Some(*signature),
        _ => None,
    }
}

/// Whether the checker's type `t` is a generic function type: an object
/// type of one call signature with type parameters, and nothing else (no
/// member, index or construct signature), as the lowering writes one
/// (`lowering::structures`).
pub(crate) fn is_generic_function_type(checker: &mut Checker<'_>, t: TypeId) -> bool {
    if !checker.ty(t).flags.intersects(TypeFlags::OBJECT) {
        return false;
    }
    if !checker
        .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
        .is_empty()
        || !checker.get_properties_of_type(t).is_empty()
        || !checker.get_index_infos_of_type(t).is_empty()
    {
        return false;
    }
    sole_generic_signature(checker, t).is_some()
}

/// Whether the checker's type `t` is that of the prelude's `Array.from` or
/// `Object.assign`: its overloads, not one instance of them.
fn is_ruled_set(checker: &mut Checker<'_>, ast: &Ast, t: TypeId) -> bool {
    let signatures = checker.get_signatures_of_type(t, SignatureKind::CALL);
    let [first, _, ..] = signatures.as_ref() else {
        return false;
    };
    checker.is_object_assign(*first) || crate::array_rules::is_array_from(checker, ast, *first)
}

/// Whether the checker's type `t` is that of a function or a method a
/// package declares, or an instance of one (`Array.from<number>`): each
/// call signature of it is a function's or a method's declaration in a
/// library file. (A program's own overloads, and a type of several call
/// signatures written as one, are row `overloads`'.)
pub(crate) fn is_package_function_type(checker: &mut Checker<'_>, ast: &Ast, t: TypeId) -> bool {
    let signatures = checker.get_signatures_of_type(t, SignatureKind::CALL);
    !signatures.is_empty()
        && signatures.iter().all(|signature| {
            let declaration = checker.sig(*signature).declaration;
            !declaration.is_nil()
                && matches!(
                    declaration.kind(ast),
                    SyntaxKind::FunctionDeclaration
                        | SyntaxKind::MethodDeclaration
                        | SyntaxKind::MethodSignature
                )
                && is_library_file(
                    FileLike::Source(get_source_file_of_node(ast, declaration)).file_name(ast),
                )
        })
}

/// Whether the checker's type `t` is a package's overloaded function's or
/// method's ([`is_package_function_type`]) with a signature that has type
/// parameters (`lowering::overload_sets`).
pub(crate) fn is_generic_overload_set(checker: &mut Checker<'_>, ast: &Ast, t: TypeId) -> bool {
    has_generic_call_signature(checker, t)
        && checker.get_signatures_of_type(t, SignatureKind::CALL).len() > 1
        && is_package_function_type(checker, ast, t)
}

/// Whether a value of the checker's type `t` is converted at its root where
/// it flows to a function type: a generic function type's
/// ([`is_generic_function_type`]), or a generic overload set's
/// ([`is_generic_overload_set`]), which the lowering receives as one of its
/// signatures.
fn is_converted_at_its_root(checker: &mut Checker<'_>, ast: &Ast, t: TypeId) -> bool {
    is_generic_function_type(checker, t) || is_generic_overload_set(checker, ast, t)
}

/// Whether the checker's type `t` has a call signature with type
/// parameters, a generic function type's or an interface's beside its
/// properties (`interface Tagged { <T>(key: string): T; t?: 1 }`): a value
/// of it reaches a bound as a generic function (INT-050's review, round
/// 12).
pub(crate) fn has_generic_call_signature(checker: &mut Checker<'_>, t: TypeId) -> bool {
    if !checker.ty(t).flags.intersects(TypeFlags::OBJECT) {
        return false;
    }
    let apparent = checker.get_apparent_type(t);
    checker
        .get_signatures_of_type(apparent, SignatureKind::CALL)
        .iter()
        .any(|signature| !checker.sig(*signature).type_parameters.is_empty())
}

/// Whether the checker's type `t` is an object type with call signatures,
/// none of them with type parameters.
pub(crate) fn has_plain_call_signatures_only(checker: &mut Checker<'_>, t: TypeId) -> bool {
    if !checker
        .ty(t)
        .flags
        .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
    {
        return false;
    }
    let apparent = checker.get_apparent_type(t);
    let signatures = checker.get_signatures_of_type(apparent, SignatureKind::CALL);
    !signatures.is_empty()
        && signatures
            .iter()
            .all(|signature| checker.sig(*signature).type_parameters.is_empty())
}

/// A member of the union type `t` that is a generic function type, where
/// `t` (its apparent type) is a union.
fn generic_member(checker: &mut Checker<'_>, t: TypeId) -> Option<TypeId> {
    let apparent = checker.get_apparent_type(t);
    if !checker.ty(apparent).flags.intersects(TypeFlags::UNION) {
        return None;
    }
    // (An interface of a generic call signature beside properties too,
    // INT-050's review, round 12.)
    union_members(checker, apparent).into_iter().find(|member| {
        is_generic_function_type(checker, *member) || has_generic_call_signature(checker, *member)
    })
}

/// The generic type that the reference type `t` instantiates.
fn reference_target(checker: &Checker<'_>, t: TypeId) -> Option<TypeId> {
    checker
        .ty(t)
        .object_flags
        .intersects(ObjectFlags::REFERENCE)
        .then(|| checker.get_target_type(t))
        .filter(|target| *target != t)
}

/// Whether a type holds call signatures, and one with type parameters
/// ([`Rule::holds`]).
#[derive(Clone, Copy, Debug, Default)]
struct Holds {
    signature: bool,
    generic: bool,
    /// Whether the walk was cut by its depth or the budget, so what it
    /// found may not be all the type holds.
    cut: bool,
}

impl Holds {
    /// What `other` holds, added to this.
    fn merge(&mut self, other: Holds) {
        self.signature |= other.signature;
        self.generic |= other.generic;
        self.cut |= other.cut;
    }
}

/// The types [`Rule::holds`] looks into below `t`; records in `holds` a
/// call signature of `t`, and one with type parameters.
fn type_children(checker: &mut Checker<'_>, t: TypeId, holds: &mut Holds) -> Vec<TypeId> {
    let flags = checker.ty(t).flags;
    if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
        return match &checker.ty(t).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => Vec::new(),
        };
    }
    // A type parameter's value, or one of a type built from one, is used
    // as its base constraint.
    if flags.intersects(TypeFlags::INSTANTIABLE) {
        let constraint = checker.get_base_constraint_of_type(t);
        return if constraint.is_nil() || constraint == t {
            Vec::new()
        } else {
            vec![constraint]
        };
    }
    if !flags.intersects(TypeFlags::OBJECT) {
        return Vec::new();
    }
    let mut children = Vec::new();
    if reference_target(checker, t).is_some() {
        children.extend(checker.get_type_arguments(t).iter().copied());
    }
    let apparent = checker.get_apparent_type(t);
    for signature in checker
        .get_signatures_of_type(apparent, SignatureKind::CALL)
        .iter()
    {
        holds.signature = true;
        if !checker.sig(*signature).type_parameters.is_empty() {
            holds.generic = true;
            return Vec::new();
        }
        let count = checker.get_parameter_count(*signature);
        for position in 0..count {
            children.push(checker.get_type_at_position(*signature, position));
        }
        children.push(checker.get_return_type_of_signature(*signature));
    }
    for property in checker.get_properties_of_type(apparent).iter() {
        children.push(checker.get_type_of_symbol(*property));
    }
    for index in checker.get_index_infos_of_type(apparent).iter() {
        children.push(checker.index_info(*index).value_type);
    }
    children
}

/// Whether the checker's type `t` is an array, a tuple, or an interface or a
/// class that the runtime alone declares: in the prelude, or in the module of
/// a `submilli:` package (the tree's `mangle::is_builtin`).
fn is_runtimes_own(checker: &mut Checker<'_>, ast: &Ast, t: TypeId) -> bool {
    if checker.is_array_or_tuple_type(t) {
        return true;
    }
    let symbol = checker.ty(t).symbol;
    if symbol.is_nil() {
        return false;
    }
    let symbol = checker.sym(symbol);
    symbol
        .flags
        .intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE)
        && !symbol.declarations.is_empty()
        && symbol
            .declarations
            .iter()
            .all(|declaration| is_runtimes_declaration(ast, *declaration))
}

/// Whether `declaration` is in the file of the prelude's globals, in the
/// internal one outside a namespace (a package's hidden declarations are in
/// one), or in the ambient module of a `submilli:` package.
fn is_runtimes_declaration(ast: &Ast, declaration: Node) -> bool {
    let file = get_source_file_of_node(ast, declaration);
    let name = FileLike::Source(file).file_name(ast);
    let Some(name) = name
        .strip_prefix(LIBRARY_DIRECTORY)
        .and_then(|name| name.strip_prefix('/'))
    else {
        return false;
    };
    let mut holder = declaration.parent(ast);
    if name == GLOBALS_FILE || name == INTERNAL_FILE && holder == file {
        return true;
    }
    while holder.is_some() && holder != file {
        if holder.kind(ast) == SyntaxKind::ModuleDeclaration
            && holder.name(ast).kind(ast) == SyntaxKind::StringLiteral
        {
            return mangle::is_builtin_name(&literal_text(holder.name(ast).text(ast)));
        }
        holder = holder.parent(ast);
    }
    false
}

/// Whether the expression `node` is a flow the walk relates on its own:
/// not a value made of parts that flow themselves ([`is_composite`]), and
/// not the operand of a `satisfies` or a const assertion, whose value
/// flows on at its own type.
fn is_flow_leaf(ast: &Ast, node: Node) -> bool {
    !is_composite(ast, node) && !is_wrapped_operand(ast, node)
}

/// Whether the expression `node` is a value made of parts that flow
/// themselves: parentheses, a conditional, `&&`, `||`, `??`, a comma, `!`,
/// an object or an array literal.
fn is_composite(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ParenthesizedExpression
        | SyntaxKind::ConditionalExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::ObjectLiteralExpression
        | SyntaxKind::ArrayLiteralExpression => true,
        SyntaxKind::BinaryExpression => matches!(
            node.operator_token(ast).kind(ast),
            SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::CommaToken
        ),
        _ => false,
    }
}

/// Where the value of the expression `node` flows, as the lowering reads
/// it before it writes the value as it is ([`flow_place`]; D-339, the
/// operator's fail-safe default): every place is one it recognizes, or
/// [`FlowPlace::Unrecognized`], where a value that may hold a generic
/// function type is refused, never written as a flow that would run with
/// no type arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlowPlace {
    /// Where no function the value holds can be called through another
    /// type: discarded (a statement, a comma's left operand), tested or
    /// compared (a condition, `typeof`, `!`, an operator that gives a
    /// number, a string or a boolean, a `switch`), made a string or a key
    /// (a template's span, an element's key), read from (a member's
    /// receiver: the member read is a value of its own) or called (a
    /// callee: the call passes its own type arguments), or an assignment's
    /// target. (What the runtime calls on its own there, a `toString` or
    /// a `valueOf`, is never of a generic function type: the lowering
    /// refuses such a type, `structures`.)
    Nowhere,
    /// A composite ([`is_composite`]) of a contextual type: TypeScript
    /// gives each part its slot there, and each part flows on its own.
    Parts,
    /// The slot the value flows to ([`slot_type`]): its contextual type,
    /// or the type of what holds it.
    Slot(TypeId),
    /// A part of a composite of the part's own generic function type (a
    /// branch of `c ? load : load`): the composite is the value converted,
    /// once.
    Whole,
    /// The operand of a spread argument of a call, received element by
    /// element (`generic_values::check_spread_argument`).
    SpreadArgument,
    /// A flow of none of these places, under the parent of this kind.
    Unrecognized(SyntaxKind),
}

/// [`FlowPlace`] of the expression `node` (in parentheses or under a
/// `satisfies` or not, which a value flows through as it is).
pub(crate) fn flow_place(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> FlowPlace {
    let mut child = node;
    let mut parent = node.parent(ast);
    while is_value_wrapper(ast, parent) {
        child = parent;
        parent = parent.parent(ast);
    }
    // (Not an overload set's: a part of the set's own type is `Whole`, which
    // leaves the question to the composite, and one no root converts is
    // asked at its slot here.)
    let own = checker.typed_facts().expression(node).map(|facts| facts.ty);
    let is_set = own.is_some_and(|own| is_generic_overload_set(checker, ast, own));
    if is_composite(ast, node)
        && !is_set
        && checker
            .get_contextual_type(child, ContextFlags::NONE)
            .is_some()
    {
        return FlowPlace::Parts;
    }
    let nowhere = match parent.kind(ast) {
        SyntaxKind::ExpressionStatement
        | SyntaxKind::IfStatement
        | SyntaxKind::WhileStatement
        | SyntaxKind::DoStatement
        | SyntaxKind::ForStatement
        | SyntaxKind::ForInStatement
        | SyntaxKind::SwitchStatement
        | SyntaxKind::CaseClause
        | SyntaxKind::TypeOfExpression
        | SyntaxKind::VoidExpression
        | SyntaxKind::DeleteExpression
        | SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::ComputedPropertyName
        | SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ElementAccessExpression => true,
        // (A tagged template's spans are its tag's arguments.)
        SyntaxKind::TemplateSpan => {
            parent.parent(ast).parent(ast).kind(ast) != SyntaxKind::TaggedTemplateExpression
        }
        // A `for…of`'s iterated value: its elements flow into the loop
        // variable, of TypeScript's iterated type where the head declares
        // it, and the lowering asks of one declared outside the loop
        // (`loops`, INT-022).
        SyntaxKind::ForOfStatement => parent.expression(ast) == child,
        SyntaxKind::ConditionalExpression => parent.condition(ast) == child,
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => parent.expression(ast) == child,
        SyntaxKind::TaggedTemplateExpression => parent.tag(ast) == child,
        // An instantiation expression's operand: instantiated there, at the
        // type arguments it writes (`generic_values`' instantiation, which
        // refuses a value it does not instantiate), or, as a call's callee
        // (`(o.f<number>)(4)`, `(o.f<number>)?.(4)`), called at them (I-395).
        SyntaxKind::ExpressionWithTypeArguments => parent.expression(ast) == child,
        SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
            // (The parts of a value that flows on: at their slots.)
            SyntaxKind::AmpersandAmpersandToken
            | SyntaxKind::BarBarToken
            | SyntaxKind::QuestionQuestionToken => false,
            SyntaxKind::CommaToken
            | SyntaxKind::EqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken => parent.left(ast) == child,
            // Every other operator gives a number, a bigint, a string or a
            // boolean (an arithmetic, bitwise, relational or equality one,
            // `instanceof`, `in`, a compound arithmetic assignment).
            _ => true,
        },
        _ => false,
    };
    if nowhere {
        return FlowPlace::Nowhere;
    }
    if parent.kind(ast) == SyntaxKind::SpreadElement
        && matches!(
            parent.parent(ast).kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        )
    {
        return FlowPlace::SpreadArgument;
    }
    if is_part_of(ast, parent, child) {
        let whole = checker
            .typed_facts()
            .expression(parent)
            .map(|facts| facts.ty);
        if let (Some(whole), Some(own)) = (whole, own)
            && whole == own
            && is_converted_at_its_root(checker, ast, whole)
        {
            return FlowPlace::Whole;
        }
    }
    match slot_type(checker, ast, node) {
        Some(slot) => FlowPlace::Slot(slot),
        None => FlowPlace::Unrecognized(parent.kind(ast)),
    }
}

/// The part of the value of `node`, of `own`, that flows on through the
/// expressions around it, as the checker types them
/// (`checkBinaryLikeExpressionWorker`, `checkNonNullExpression`): the
/// left operand of `??` and the operand of `!` without `null` and
/// `undefined` (`getNonNullableType`), the left operand of `||` without
/// its definitely falsy members, `null` and `undefined` where it may be
/// falsy (`removeDefinitelyFalsyTypes`, `getNonNullableType`: a type
/// parameter's `T & {}`, I-927), the left operand of `&&` its definitely
/// falsy members only (`extractDefinitelyFalsyTypes`); parentheses and the other parts
/// (a branch, the right operand) pass it whole.
fn flowing_part(checker: &mut Checker<'_>, ast: &Ast, node: Node, own: TypeId) -> TypeId {
    let mut part = own;
    let mut child = node;
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression || is_part_of(ast, parent, child)
    {
        match parent.kind(ast) {
            SyntaxKind::NonNullExpression => part = checker.get_non_nullable_type(part),
            SyntaxKind::BinaryExpression if parent.left(ast) == child => {
                match parent.operator_token(ast).kind(ast) {
                    SyntaxKind::QuestionQuestionToken => {
                        part = checker.get_non_nullable_type(part);
                    }
                    SyntaxKind::BarBarToken => {
                        if checker.has_type_facts(part, crate::prelude::TypeFacts::FALSY) {
                            let truthy = checker.remove_definitely_falsy_types(part);
                            part = checker.get_non_nullable_type(truthy);
                        }
                    }
                    SyntaxKind::AmpersandAmpersandToken => {
                        part = checker.extract_definitely_falsy_types(part);
                    }
                    _ => {}
                }
                // (The operators of a chain after the first keep the same part
                // of it: a part of each operand of a long chain is found in
                // the time of its own operator, D-2113.)
                parent = ast.outermost_of_same_operator(parent);
            }
            _ => {}
        }
        child = parent;
        parent = parent.parent(ast);
    }
    part
}

/// Whether the checker relates the value of `node`, of `own`, to its
/// slot `slot` ([`slot_type`]): a flow it rejected is its error's, which
/// the rule does not report again. A spread into a literal gives it some
/// of its members, each related by name, not the spread value as a whole:
/// the literal's own type is what the checker relates to the slot (a
/// literal of no recorded type is walked).
fn flow_is_related(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    own: TypeId,
    slot: TypeId,
) -> bool {
    if !is_literal_spread(checker, ast, node) {
        return checker.is_type_assignable_to(own, slot);
    }
    let literal = spread_parent(ast, node).parent(ast);
    checker
        .typed_facts()
        .expression(literal)
        .map(|facts| facts.ty)
        .is_none_or(|whole| whole == slot || checker.is_type_assignable_to(whole, slot))
}

/// Whether `node` is spread into an object literal, or as an array or a
/// tuple into an array literal (any other iterable gives the literal its
/// elements, not itself).
fn is_literal_spread(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> bool {
    let parent = spread_parent(ast, node);
    match parent.kind(ast) {
        SyntaxKind::SpreadAssignment => true,
        SyntaxKind::SpreadElement
            if parent.parent(ast).kind(ast) == SyntaxKind::ArrayLiteralExpression =>
        {
            let own = checker.typed_facts().expression(node).map(|facts| facts.ty);
            own.is_some_and(|own| {
                checker.is_array_or_tuple_type(own) || iterated_type(checker, own).is_some()
            })
        }
        _ => false,
    }
}

/// The element type a spread of a value of `t` that is no array or tuple
/// gives (a `Set`'s, a `Map`'s entries, any iterable's), as the checker
/// reads a spread (`checkSpreadExpression`,
/// `getIteratedTypeOrElementType`); `None` for an array or a tuple, whose
/// elements are read as they are, and for a value it cannot iterate.
fn iterated_type(checker: &mut Checker<'_>, t: TypeId) -> Option<TypeId> {
    if checker.is_array_or_tuple_type(t) {
        return None;
    }
    let undefined = checker.undefined_type;
    let iterated = checker.get_iterated_type_or_element_type(
        crate::prelude::IterationUse::SPREAD,
        t,
        undefined,
        Node::NIL,
        false,
    );
    (!iterated.is_nil()).then_some(iterated)
}

/// The value the expression `node`, of `own`, gives where it is spread
/// (in parentheses or not) into an array literal or a call's arguments: an
/// array of its iterated type where it is an iterable that is no array or
/// tuple (`[...set]` gives the set's elements); a tuple spread into an
/// array literal whose type is an array, an array of its elements as the
/// checker writes them there (`checkArrayLiteral`'s
/// `getIndexedAccessTypeOrUndefined(t, numberType)`: `[number, ...V]`
/// gives `[number, ...V][number]`, which the pin's relation does not
/// relate to the literal's element type through its members, INT-091);
/// else `own`.
fn spread_value(checker: &mut Checker<'_>, ast: &Ast, node: Node, own: TypeId) -> TypeId {
    let spread = spread_parent(ast, node);
    if spread.kind(ast) != SyntaxKind::SpreadElement {
        return own;
    }
    if let Some(element) = iterated_type(checker, own) {
        return checker.create_array_type(element);
    }
    let literal = spread.parent(ast);
    if literal.kind(ast) != SyntaxKind::ArrayLiteralExpression || !checker.is_tuple_type(own) {
        return own;
    }
    let Some(whole) = checker
        .typed_facts()
        .expression(literal)
        .map(|facts| facts.ty)
    else {
        return own;
    };
    if checker.is_tuple_type(whole) {
        // (A tuple or const context: the literal's tuple holds the
        // spread's elements as they are.)
        return own;
    }
    let number = checker.number_type;
    let element = checker.get_indexed_access_type_or_undefined(
        own,
        number,
        crate::prelude::AccessFlags::NONE,
        Node::NIL,
        None,
    );
    let element = if element.is_nil() {
        checker.any_type
    } else {
        element
    };
    checker.create_array_type(element)
}

/// The parent of the expression `node` past the parentheses and the
/// `satisfies` around it, through which a value flows as it is (a spread's
/// operand `...(xs)` is `xs`, as `argument_site` reads an argument).
pub(crate) fn spread_parent(ast: &Ast, node: Node) -> Node {
    let mut parent = node.parent(ast);
    while is_value_wrapper(ast, parent) {
        parent = parent.parent(ast);
    }
    parent
}

/// Whether `node` (in parentheses or not) is the operand of a `satisfies`
/// or of a const assertion ([`is_value_wrapper`]), whose value flows on
/// at its own type.
fn is_wrapped_operand(ast: &Ast, node: Node) -> bool {
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
        parent = parent.parent(ast);
    }
    parent.kind(ast) == SyntaxKind::SatisfiesExpression
        || crate::prelude::is_const_assertion(ast, parent)
}

/// Whether the expression `node` is one a value flows through as it is,
/// at the type of the place around it: parentheses, a `satisfies`, and a
/// const assertion (`[x] as const`, `<const>[x]`), whose operand's
/// contextual type is the assertion's own (TypeScript's
/// `getContextualType` of an assertion's operand,
/// `tryFindWhenConstTypeReference`; I-470).
pub(crate) fn is_value_wrapper(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
    ) || crate::prelude::is_const_assertion(ast, node)
}

/// Whether the array literal `node` is the target of a destructuring
/// assignment.
fn is_assignment_pattern(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    parent.kind(ast) == SyntaxKind::BinaryExpression
        && parent.left(ast) == node
        && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
}

/// The help of a call whose type arguments are free at it and whose
/// result is held, as a generic value or at the generic function type
/// `generic` (`higher_order`, D-347).
fn held_help(generic: &str) -> Vec<String> {
    vec![
        "TypeScript infers this call's type arguments from a generic function's own type parameters, so they are free at the call: each call of the held value would instantiate it again, while the call runs once, and the runtime passes a call its type arguments where it runs".to_string(),
        format!(
            "declare the place with the function type it is called at, without type parameters (an instance of `{generic}`), from which TypeScript then infers the call's type arguments, or call the result where the call makes it (`f(g)(x)`)"
        ),
    ]
}

/// A conditional callee of a call, a branch of which is a value of a
/// generic function type (INT-048), as the lowering instantiates it
/// ([`conditional_callee`]).
pub(crate) struct ConditionalCallee {
    /// The call's type arguments.
    pub(crate) type_args: Vec<TypeId>,
    /// Each conditional, outer ones last, with the union of its branches'
    /// types.
    pub(crate) unions: Vec<(Node, TypeId)>,
    /// Each generic branch, with the checker's type of its instance.
    pub(crate) instances: Vec<(Node, TypeId)>,
}

/// The conditional callee `callee` (through parentheses, a `!` or a comma
/// or not, [`skip_passing`]; its branches through parentheses) of a call that
/// resolved to `resolved`, a branch of which is a value of a generic
/// function type: JavaScript calls the function of the branch the
/// condition takes, at what TypeScript's union signature takes
/// (`getUnionSignatures`: the generic members' type parameters, identical
/// by position, `compareTypeParametersIdentical`), the call's `resolved`.
/// So each generic branch is instantiated where it is at the call's type
/// arguments, the checker's instance of its signature at them
/// (`getSignatureInstantiation`, as the lowering's `generic_values`
/// builds it), and each conditional is of the union of its branches'
/// types, as TypeScript types a conditional (`checkConditionalExpression`,
/// by subtype reduction), which the call views as its signature as any
/// union of function types. `None` for any other callee, and where the
/// call has no type arguments a generic branch takes (the callee is then
/// a value of a union type with a generic member, STC0036, or one generic
/// value whose branches are held, [`higher_order`]).
pub(crate) fn conditional_callee(
    checker: &mut Checker<'_>,
    ast: &Ast,
    callee: Node,
    resolved: Option<SignatureId>,
) -> Option<ConditionalCallee> {
    let root = skip_passing(ast, callee);
    if root.kind(ast) != SyntaxKind::ConditionalExpression {
        return None;
    }
    // The conditionals, each before its branches, and the branches.
    let mut conditionals = Vec::new();
    let mut branches = Vec::new();
    let mut pending = vec![root];
    while let Some(part) = pending.pop() {
        let part = skip_parentheses(ast, part);
        if part.kind(ast) == SyntaxKind::ConditionalExpression {
            conditionals.push(part);
            pending.push(part.when_false(ast));
            pending.push(part.when_true(ast));
        } else {
            branches.push(part);
        }
    }
    let type_args: Vec<TypeId> = checker.resolved_type_arguments(resolved?)?.to_vec();
    let mut types: FxHashMap<Node, TypeId> = FxHashMap::default();
    let mut instances = Vec::new();
    for branch in branches {
        let ty = checker.typed_facts().expression(branch)?.ty;
        if !is_generic_function_type(checker, ty) {
            types.insert(branch, ty);
            continue;
        }
        let signature = match checker
            .get_signatures_of_type(ty, SignatureKind::CALL)
            .as_ref()
        {
            [signature] => *signature,
            _ => return None,
        };
        if checker.sig(signature).type_parameters.len() != type_args.len() {
            return None;
        }
        let instance = checker.get_signature_instantiation(signature, &type_args, &[], 0);
        let instance = checker.get_or_create_type_from_signature(instance);
        types.insert(branch, instance);
        instances.push((branch, instance));
    }
    if instances.is_empty() {
        return None;
    }
    // Every union first, so that nothing is recorded where one fails.
    let mut unions = Vec::with_capacity(conditionals.len());
    for conditional in conditionals.into_iter().rev() {
        let branch_type = |types: &FxHashMap<Node, TypeId>, branch: Node| {
            types.get(&skip_parentheses(ast, branch)).copied()
        };
        let when_true = branch_type(&types, conditional.when_true(ast))?;
        let when_false = branch_type(&types, conditional.when_false(ast))?;
        let union = checker.get_union_type_ex(
            &[when_true, when_false],
            UnionReduction::SUBTYPE,
            None,
            TypeId::NIL,
        );
        types.insert(conditional, union);
        unions.push((conditional, union));
    }
    Some(ConditionalCallee {
        type_args,
        unions,
        instances,
    })
}

/// `node` out of what passes a value on as it is: parentheses, a `!`, a
/// comma (to its right operand), as a callee or a conditional callee's
/// branch is called through them.
pub(crate) fn skip_passing(ast: &Ast, mut node: Node) -> Node {
    loop {
        node = match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {
                node.expression(ast)
            }
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
            {
                node.right(ast)
            }
            _ => return node,
        };
    }
}

/// `node` out of its parentheses.
fn skip_parentheses(ast: &Ast, mut node: Node) -> Node {
    while node.kind(ast) == SyntaxKind::ParenthesizedExpression {
        node = node.expression(ast);
    }
    node
}

/// The type of the place the expression `node`'s value flows to, as
/// TypeScript relates it there: its contextual type (an argument's
/// parameter, an annotated initializer, an assignment's target, a return
/// of a function of a declared or contextual result, a default, a cast's
/// type); where it has none, the type of what holds it, which TypeScript
/// wrote from the value's type and may have reduced to another (`c ? load
/// : loadNum` of a plain `loadNum` a generic `load` is a subtype of, by
/// the relation): an array literal's element, an object literal's
/// property (a shorthand one too), the result of a function whose result
/// TypeScript infers, an unannotated variable, parameter, property or
/// binding element's initializer. A part of a value of its own (a branch of a
/// conditional, an operand of `&&`, `||`, `??`, `!` or the last of a
/// comma, in parentheses or not) flows to its parent's type: where that
/// is a generic function type, the parent is the value converted, once
/// (`None` here); otherwise to the part's contextual type, or the
/// parent's type. The operand of a `satisfies` flows where the
/// `satisfies` does, which TypeScript types as its operand. `None` where
/// the value flows nowhere (a callee, an operand, a statement).
pub(crate) fn slot_type(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> Option<TypeId> {
    // An object literal's method flows into the literal's property: the
    // contextual type's (`getContextualTypeForObjectLiteralMethod`), else
    // the property's own, as a property's value does (INT-039).
    if crate::ast::is_object_literal_method(ast, node) {
        let contextual =
            checker.get_contextual_type_for_object_literal_method(node, ContextFlags::NONE);
        if contextual.is_some() {
            return Some(contextual);
        }
        let symbol = checker.get_symbol_of_declaration(node);
        return (!symbol.is_nil()).then(|| checker.get_type_of_symbol(symbol));
    }
    let mut child = node;
    let mut parent = node.parent(ast);
    while is_value_wrapper(ast, parent) {
        child = parent;
        parent = parent.parent(ast);
    }
    // A spread into an object or an array literal flows where the literal
    // does: its contextual type, else its own type (a spread has no
    // contextual type of its own).
    if is_literal_spread(checker, ast, node) {
        let literal = parent.parent(ast);
        let contextual = checker.get_contextual_type(literal, ContextFlags::NONE);
        if contextual.is_some() {
            return Some(contextual);
        }
        return checker
            .typed_facts()
            .expression(literal)
            .map(|facts| facts.ty);
    }
    // The default of a pattern's element that binds a name flows into the
    // name, of the type of its symbol (`getTypeForBindingElement`: the
    // element's type, less `undefined`, or the default's), not into its
    // contextual type, the element's (INT-060, I-292).
    if parent.kind(ast) == SyntaxKind::BindingElement
        && parent.initializer(ast) == child
        && parent.name(ast).kind(ast) == SyntaxKind::Identifier
    {
        checker.begin_query();
        let symbol = checker.get_symbol_of_declaration(parent);
        return (!symbol.is_nil()).then(|| checker.get_type_of_symbol(symbol));
    }
    // The initializer of a pattern's declaration (a declaration's, a
    // parameter's default, a nested element's default) flows into the
    // value the pattern takes apart, held at TypeScript's type of it
    // (`getTypeForBindingElementParent`, the lowering's `patterns`): the
    // pattern's implied type is only its contextual type, which a default
    // widens (INT-057's review, round 2).
    if matches!(
        parent.kind(ast),
        SyntaxKind::VariableDeclaration | SyntaxKind::Parameter | SyntaxKind::BindingElement
    ) && parent.initializer(ast) == child
        && matches!(
            parent.name(ast).kind(ast),
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
        )
    {
        checker.begin_query();
        let held = if parent.kind(ast) == SyntaxKind::BindingElement {
            checker.get_type_for_binding_element(parent)
        } else {
            checker.get_type_for_binding_element_parent(parent, crate::prelude::CheckMode::NORMAL)
        };
        return (!held.is_nil()).then_some(held);
    }
    // The right operand of an assignment whose target is a pattern (a
    // default of a nested one too) flows into the value the pattern takes
    // apart, held at its own type (`checkDestructuringAssignment` of the
    // operand's type, the lowering's `assignment_patterns`): the pattern's
    // type is only its contextual type (INT-059).
    if parent.kind(ast) == SyntaxKind::BinaryExpression
        && parent.right(ast) == child
        && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && matches!(
            parent.left(ast).kind(ast),
            SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
        )
    {
        return checker.typed_facts().expression(node).map(|facts| facts.ty);
    }
    let contextual = checker.get_contextual_type(child, ContextFlags::NONE);
    if is_part_of(ast, parent, child) {
        let whole = checker.typed_facts().expression(parent)?.ty;
        let own = checker.typed_facts().expression(node)?.ty;
        // A part of the whole's own generic type: the whole is converted.
        // One of another (TypeScript reduced the whole to one of its parts
        // by the subtype relation, `c ? k1 : k2`) is related to the
        // whole's, as any value at a generic slot.
        if is_converted_at_its_root(checker, ast, whole) {
            return (own != whole).then_some(whole);
        }
        // (The right operand of a `||` or a `??` of no context is only typed in
        // that of the left one's type, `getContextualTypeForBinaryOperand`,
        // which is no place its value flows to: of a type parameter's, `a || b`
        // of an `a: T`, it is no value of it, I-927.)
        let is_left_generic =
            contextual.is_some() && checker.maybe_type_of_kind(contextual, TypeFlags::INSTANTIABLE);
        let mut outermost = parent;
        while is_left_generic
            && (is_value_wrapper(ast, outermost.parent(ast))
                || is_part_of(ast, outermost.parent(ast), outermost))
        {
            outermost = outermost.parent(ast);
        }
        let is_uncontexted = is_left_generic
            && checker
                .get_contextual_type(outermost, ContextFlags::NONE)
                .is_nil();
        return Some(if contextual.is_some() && !is_uncontexted {
            contextual
        } else {
            whole
        });
    }
    // A result at a generic contextual type: TypeScript converts no value
    // there (`instantiateTypeWithSingleGenericCallSignature` instantiates
    // at a plain one only); the function's own result is what the value
    // flows to, which the function's own flow relates to its context.
    let returns = match parent.kind(ast) {
        SyntaxKind::ReturnStatement => Some(get_containing_function(ast, parent)),
        SyntaxKind::ArrowFunction if parent.body(ast) == child => Some(parent),
        _ => None,
    };
    if let Some(function) = returns
        && contextual.is_some()
        && is_generic_function_type(checker, contextual)
    {
        return result_type_of(checker, function);
    }
    if contextual.is_some() {
        return Some(contextual);
    }
    match parent.kind(ast) {
        SyntaxKind::ArrayLiteralExpression => {
            let array = checker.typed_facts().expression(parent)?.ty;
            if checker.is_tuple_type(array) {
                let position = parent
                    .elements(ast)
                    .iter()
                    .position(|element| element == child)?;
                return checker.get_type_arguments(array).get(position).copied();
            }
            if checker.is_array_type(array) {
                return Some(checker.get_element_type_of_array_type(array));
            }
            None
        }
        SyntaxKind::PropertyAssignment if parent.initializer(ast) == child => {
            property_value_type(checker, ast, parent)
        }
        // (A binding pattern declares no symbol of its own.)
        SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::BindingElement
            if parent.initializer(ast) == child =>
        {
            let symbol = checker.get_symbol_of_declaration(parent);
            (!symbol.is_nil()).then(|| checker.get_type_of_symbol(symbol))
        }
        // A shorthand property holds its name's value (D-339).
        SyntaxKind::ShorthandPropertyAssignment if parent.name(ast) == child => {
            let symbol = checker.get_symbol_of_declaration(parent);
            (!symbol.is_nil()).then(|| checker.get_type_of_symbol(symbol))
        }
        SyntaxKind::ReturnStatement => {
            result_type_of(checker, get_containing_function(ast, parent))
        }
        SyntaxKind::ArrowFunction if parent.body(ast) == child => result_type_of(checker, parent),
        // A thrown value flows into the variable of whatever catch clause
        // receives it, which the checker types `unknown`, or `any` without
        // `useUnknownInCatchVariables` (`getTypeOfVariableOrParameterOrProperty`;
        // an annotation may say either and nothing else, TS1196; INT-056).
        SyntaxKind::ThrowStatement => Some(if checker.use_unknown_in_catch_variables {
            checker.unknown_type
        } else {
            checker.any_type
        }),
        _ => None,
    }
}

/// The type of the property that the assignment `property` declares in its
/// object literal: the literal's own, of its recorded type, which the check
/// made from the value. Where the literal's type holds another there (a later
/// spread's, a later property's of the name) or keeps none by that name (a
/// computed one), its symbol's, for which the checker checks the value again:
/// asked at each level of nested literals, that is the literal as many times
/// as it is deep (I-616).
fn property_value_type(checker: &mut Checker<'_>, ast: &Ast, property: Node) -> Option<TypeId> {
    let symbol = checker.get_symbol_of_declaration(property);
    if symbol.is_nil() {
        return None;
    }
    let literal = checker
        .typed_facts()
        .expression(property.parent(ast))
        .map(|facts| facts.ty);
    if let Some(literal) = literal {
        let name = checker.sym(symbol).name.clone();
        let held = checker.get_property_of_type(literal, &name);
        if !held.is_nil() && checker.sym(held).declarations.iter().eq([&property]) {
            return Some(checker.get_type_of_symbol(held));
        }
    }
    Some(checker.get_type_of_symbol(symbol))
}

/// The checker's type of the value of `node`: an expression's recorded
/// type, or an object literal's method's, its symbol's, which the check
/// gives it (`checkObjectLiteralMethod`) and records no expression of
/// (INT-039).
pub(crate) fn value_type_of(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> Option<TypeId> {
    if let Some(facts) = checker.typed_facts().expression(node) {
        return Some(facts.ty);
    }
    if !crate::ast::is_object_literal_method(ast, node) {
        return None;
    }
    let symbol = checker.get_symbol_of_declaration(node);
    (!symbol.is_nil()).then(|| checker.get_type_of_symbol(symbol))
}

/// The result's type of the function `function`, as the checker reads its
/// signature (inferred from its returns where it declares none).
fn result_type_of(checker: &mut Checker<'_>, function: Node) -> Option<TypeId> {
    if function.is_nil() {
        return None;
    }
    let signature = checker.get_signature_from_declaration(function);
    Some(checker.get_return_type_of_signature(signature))
}

/// The result TypeScript infers of the function that returns the value of
/// `node`: the type the value is held at there (a part of the value flows
/// into the whole first, [`slot_type`]). `None` where `node` is no returned
/// value, or the function declares its result.
pub(crate) fn inferred_result_of(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
) -> Option<TypeId> {
    let mut child = node;
    let mut parent = node.parent(ast);
    while is_value_wrapper(ast, parent) {
        child = parent;
        parent = parent.parent(ast);
    }
    let function = match parent.kind(ast) {
        SyntaxKind::ReturnStatement => get_containing_function(ast, parent),
        SyntaxKind::ArrowFunction if parent.body(ast) == child => parent,
        _ => return None,
    };
    if function.is_nil() || !function.type_(ast).is_nil() {
        return None;
    }
    result_type_of(checker, function)
}

/// Whether `child` is a part of `parent` whose value is the parent's (a
/// branch of a conditional, an operand of `&&`, `||`, `??` or `!`, the
/// last operand of a comma).
pub(crate) fn is_part_of(ast: &Ast, parent: Node, child: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::ConditionalExpression => parent.condition(ast) != child,
        SyntaxKind::NonNullExpression => true,
        SyntaxKind::BinaryExpression => {
            matches!(
                parent.operator_token(ast).kind(ast),
                SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
            ) || (parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                && parent.right(ast) == child)
        }
        _ => false,
    }
}
