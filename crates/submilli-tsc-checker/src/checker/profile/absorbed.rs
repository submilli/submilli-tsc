//! The values TypeScript's union reduction absorbs (PRF-019, D-924): sites
//! of the strict check (D-906).
//!
//! Where TypeScript makes a union with subtype reduction
//! (`UnionReduction.Subtype`), a member that is a subtype of another is
//! dropped, and its values are then held at the other's type, though no
//! relation is checked or reported there: an array literal's elements, a
//! conditional's branches, the operands of `||`, `??`, `||=` and `??=`,
//! the returns of a function of no written return type, the writes of an
//! evolving array at a read of it (`getFinalArrayType`), a reference's
//! types where branches of the flow join (but where each value was held at
//! the joined type before, `Checker::join_ways`), a union of signatures'
//! return types, a spread's optional properties, a union's property or iterated
//! element. `[new K(), { x: 3 }]` is a `K[]` where `class K { x = 1; }`,
//! and `c ? new K() : { x: 1 }` a `K`: the object literal's value is held
//! at the class's type, which row `nominal-classes` (O-30) forbids, and no
//! site of D-906 relates it.
//!
//! So the union's construction notes, in `submilli` mode, each member the
//! reduction dropped, with the union it was dropped from and the node the
//! check was at (`getUnionTypeEx`, an intervention): the reduction is the
//! pin's own, and the note is made whatever answered it (its cache of a
//! union with a union too, which keeps what the reduction dropped with its
//! entry: the notes of one reduction share its members, and a pair that
//! held is not checked again). A union that holds no value of the program
//! notes nothing: an inference's, a failed call's combined signature, an
//! evolving array's final type (`with_absorbing_held`, at the node being
//! checked and the depth of type resolutions where it is made; a check of
//! another node that starts there, of a declaration's initializer, and a
//! resolution, of a function's return type from its body, note their
//! own). An evolving
//! array made final at a read is noted with the read instead, by the
//! read's source file (`getFlowTypeOfReference`): its element type's
//! members the final type drops are held at the final type there. As the
//! source file's check ends, each dropped member is a site of the strict
//! check at the union, reported (TS2322, naming the row) at the operand
//! that gave it: an object literal inside the node at the literal, once
//! (each check of it makes a new type); else where the node is one whose
//! operands make the union, at the operand (an array literal's element or
//! spread, a conditional's branch, a logical operator's operand, a
//! function's return, whichever node asked for its return type first,
//! `Checker::uniting_at`); an evolving array's member at its write, else at
//! the read; else at the node. A pair that holds only by what the value there
//! is (one made there, that no other place holds) is checked at each other
//! operand of the member's type too (D-1393). Every row's hooks run there, as at any
//! site (but the predicates' where the operand is held at its context's
//! type alone, `context_places`, D-1012). A union made where no node is being checked (after the check)
//! is noted nowhere.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin; its calls in the pin's code (`getUnionTypeEx`
//! and its cache, `checkSourceFile`, `getFlowTypeOfReference`,
//! `getTypeAtFlowBranchLabel`, `getTypeAtFlowLoopLabel`,
//! `getFinalArrayType`, the inference's unions in `getCovariantInference`,
//! `unionObjectAndArrayLiteralCandidates` and `getTypeFromInference`, and
//! `getCandidateForOverloadFailure`) are marked and listed in
//! `docs/interventions.md`; Go: none.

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

use super::relations::Outcome;
use super::walk_ends::WalkKind;
use super::written_values::{object_ways, past_transparent, read_of};
use crate::checker::flow::{FlowState, SharedFlow};
use crate::prelude::*;

/// The ways that lead to a join of the flow.
#[derive(Clone, Copy)]
pub(crate) enum JoinedWays<'w> {
    /// A branch label's antecedents.
    Branches(&'w [FlowNodeId]),
    /// A loop's: the type the reference has where the loop is entered.
    Loop(TypeId),
}

/// The members that the reductions of a join's own union dropped, with where
/// that union is made: the node being checked and the depth of type
/// resolutions there.
pub(crate) struct Joining {
    at: (Node, usize),
    noted: Vec<AbsorbingUnion>,
}

/// A join of what a walk finds of a name: the name (nil of `this`), the
/// joined type, the walk's own initial type and kind, and the ways into it.
#[derive(PartialEq, Eq, Hash)]
pub(super) struct Join {
    named: SymbolId,
    joined: TypeId,
    initial: TypeId,
    walk: WalkKind,
    ways: Box<[FlowNodeId]>,
}

/// Most flow nodes that [`Checker::was_held_before`] looks at; past it a
/// join's dropped members are noted.
const WAYS: usize = 256;

/// A union of subtype reduction that dropped members: the node the check
/// was at and what the reduction dropped.
pub(crate) struct AbsorbingUnion {
    node: Node,
    dropped: Dropped,
}

/// The members a subtype reduction dropped from a set, shared by each note
/// of it (the union's cache answers it again, the pin's cache of a
/// reduction reduces the set again), with the list's index among the
/// checker's lists, and the union of those kept.
#[derive(Clone)]
pub(crate) struct Dropped {
    members: Rc<[TypeId]>,
    list: usize,
    union: TypeId,
}

/// The writes of the evolving arrays of a source file, by the array's
/// symbol, in source order: each value `xs.push(v)`, `xs.unshift(v)` or
/// `xs[k] = v` passes (a spread argument whole, as
/// `addEvolvingArrayElementType` takes it).
type Writes = FxHashMap<SymbolId, Vec<Node>>;

/// The operands of the conditionals, binary operators, array literals and
/// functions met, by owner ([`Checker::operand_values`]), indexed on the
/// first ask.
type Operands = FxHashMap<Node, OperandIndex>;

/// An owner's operands (or an evolving array's writes) in order, the
/// positions of those of each of their types' keys, the positions of
/// those of each key of a union's type (an operand of one gives the
/// union its members), and those keys and union keys, sorted: what places
/// a member (at the first, and at the others where the first holds it by
/// what its value is, [`Met::HeldHere`]) (a site's union keys are scanned by their chains in a base;
/// its own keys' members are checked at its operands).
#[derive(Default)]
struct OperandIndex {
    nodes: Vec<Node>,
    by_key: FxHashMap<TypeId, Vec<usize>>,
    by_union: FxHashMap<TypeId, Vec<usize>>,
    keys: Vec<TypeId>,
    unions: Vec<TypeId>,
}

/// Where the members of a note (or of an evolving array at a read) are
/// reported: the noted node (or the read), its owner's operands (or the
/// array's writes), whether an object literal inside the node is its own
/// place, and a logical operator's left.
struct Place<'i> {
    node: Node,
    index: Option<&'i OperandIndex>,
    literals: bool,
    left: Option<Node>,
}

/// Where a dropped member is reported, relative to the noted node: an
/// object literal inside it, its owner's first operand of a type's key,
/// its owner's first operand of a union's key (whose member it is), the
/// left of a logical operator, or the node. (A slot names an operand by
/// its key, not its position, so that it is the same at every owner of
/// the same keys, in any order or number.)
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Literal(Node),
    Key(TypeId),
    Union(TypeId),
    Left,
    Node,
}

/// The base of a reduction's sites: what each site's members are, and
/// what holds of them, whatever the site (a note's list of dropped members
/// and union: the pin's cache of a union answers many sites; an evolving
/// type, made final at many reads).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum BaseKey {
    Note(usize, TypeId),
    Evolving(TypeId),
}

/// Indices of a base's members in order, as a chain from which a member
/// is cut once its pair is found to hold (each once: a later scan passes
/// no member that held).
#[derive(Default)]
struct Chain {
    items: Vec<usize>,
    next: Vec<Option<usize>>,
    head: Option<usize>,
    tail: Option<usize>,
}

impl Chain {
    fn push(&mut self, item: usize) {
        let at = self.items.len();
        self.items.push(item);
        self.next.push(None);
        match self.tail {
            Some(tail) => {
                if let Some(link) = self.next.get_mut(tail) {
                    *link = Some(at);
                }
            }
            None => self.head = Some(at),
        }
        self.tail = Some(at);
    }

    /// Cuts the item at `at`, after `previous` (the head where none),
    /// whose next is `next`.
    fn cut(&mut self, previous: Option<usize>, at: usize, next: Option<usize>) {
        match previous {
            Some(previous) => {
                if let Some(link) = self.next.get_mut(previous) {
                    *link = next;
                }
            }
            None => self.head = next,
        }
        if self.tail == Some(at) {
            self.tail = previous;
        }
    }

    /// The items left, in order.
    #[cfg(test)]
    fn left(&self) -> Vec<usize> {
        let mut left = Vec::new();
        let mut current = self.head;
        while let Some(at) = current {
            let (Some(&item), Some(&next)) = (self.items.get(at), self.next.get(at)) else {
                break;
            };
            left.push(item);
            current = next;
        }
        left
    }
}

/// A base's members with their keys, in order, which of them were found
/// to hold, and the count of those not (none: every pair held).
#[derive(Default)]
struct Members {
    list: Vec<(TypeId, TypeId)>,
    held: Vec<bool>,
    live: usize,
}

impl Members {
    /// Marks the member at `item` held, once.
    fn mark(&mut self, item: usize) {
        if let Some(held) = self.held.get_mut(item) {
            if !*held {
                *held = true;
                self.live = self.live.saturating_sub(1);
            }
        }
    }
}

/// A base's members that had not held when it was made, with their keys,
/// and every chain of them its sites scan (D-929): by key (checked at a
/// site's operand of the key, where it has one), by each union key a site
/// had an operand of (the members of its keys: checked at the first such
/// operand, in the keys' order, where the site has no operand of their
/// key); the union keys with a chain each member key's is; the object
/// literals among them, by file and position (a note with one inside its
/// node is walked); and, for each list of union keys a site had, a scan
/// per slot (each union key's, then the left or node's: the members none
/// of them has). What a site adds is its operands': a union key's
/// members, found once per base, a list of union keys, and the members
/// its slots kept.
#[derive(Default)]
struct Base {
    members: Members,
    by_key: FxHashMap<TypeId, Chain>,
    by_union: FxHashMap<TypeId, Vec<usize>>,
    containing: FxHashMap<TypeId, Vec<TypeId>>,
    literals: FxHashMap<Node, Vec<(i32, Node)>>,
    lists: FxHashMap<Vec<TypeId>, Vec<Scan>>,
}

/// A list's scan of a slot: where in the slot's members (its union key's,
/// or all the base's for the left or node) the scans stopped, every member
/// before it passed by every site of the list or kept; and those kept, in
/// order (a member the slot takes for the list that did not hold: a site's
/// own key's, or reported), each cut once its pair holds.
#[derive(Default)]
struct Scan {
    next: usize,
    kept: Chain,
}

/// A slot of a site: its union key's members (none: all the base's), its
/// position among the site's union keys (none: the left or node), its
/// operand, and the site's place.
struct SlotScan<'s> {
    items: Option<&'s [usize]>,
    position: Option<usize>,
    operand: Node,
    place: &'s Place<'s>,
}

/// The union key a site's member of a key is checked at, for one site:
/// none where the site has an operand of the key; else the first of the
/// site's union keys (`unions`, sorted, with their keys `keysets`) with a
/// member of the key, found by the base's union keys that have one
/// (`containing`) or by the site's, whichever are fewer, once per key.
struct Claims<'s> {
    own: Option<&'s FxHashMap<TypeId, Vec<usize>>>,
    unions: &'s [TypeId],
    keysets: Vec<Rc<FxHashSet<TypeId>>>,
    containing: &'s FxHashMap<TypeId, Vec<TypeId>>,
    first: FxHashMap<TypeId, Option<usize>>,
}

impl Claims<'_> {
    /// Whether the site has an operand of the key `key`.
    fn own(&self, key: TypeId) -> bool {
        self.own.is_some_and(|own| own.contains_key(&key))
    }

    /// The position among the site's union keys of the first with a
    /// member of the key `key`, if any.
    fn first_union(&mut self, key: TypeId) -> Option<usize> {
        if let Some(&first) = self.first.get(&key) {
            return first;
        }
        let containing = self
            .containing
            .get(&key)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let first = if containing.len() <= self.unions.len() {
            containing
                .iter()
                .filter_map(|union| self.unions.binary_search(union).ok())
                .min()
        } else {
            self.keysets.iter().position(|keys| keys.contains(&key))
        };
        self.first.insert(key, first);
        first
    }
}

/// What [`Checker::strict_check_dropped`] did.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Met {
    /// The pair holds, whatever value of the member's type an operand is.
    Held,
    /// The pair holds of the operand, by what its value is (one made there,
    /// that no other place holds): another of the type may not.
    HeldHere,
    /// The pair's error was reported at the operand.
    Reported,
    /// The operand's triple or error met before (an undecided pair is
    /// unreachable here since D-931: the check runs under `deciding`;
    /// the arm stays as a defence).
    Other,
}

/// What the strict check of the dropped members keeps for the whole
/// program, as the pin's caches that answer its sites are the program's (a
/// union of one module's types made again in each module that imports
/// them): the pairs that held of any value, and those that only what an
/// operand's value is made hold; the notes of one reduction whose pairs all
/// held, by list and union; each evolving type's dropped members and final
/// union, and those whose pairs all held; each base; each union key's
/// members' keys.
#[derive(Default)]
pub(crate) struct Shared {
    held: FxHashSet<(TypeId, TypeId)>,
    held_by_value: FxHashSet<(TypeId, TypeId)>,
    held_notes: FxHashSet<(usize, TypeId)>,
    finals: FxHashMap<TypeId, Option<(Rc<[TypeId]>, TypeId)>>,
    held_finals: FxHashSet<TypeId>,
    bases: FxHashMap<BaseKey, Base>,
    keysets: FxHashMap<TypeId, Rc<FxHashSet<TypeId>>>,
}

/// The strict checks of the dropped members of a source file: the
/// program's state (`shared`, taken for the file's check), and each
/// operand's triple checked (`strict_check_dropped`).
#[derive(Default)]
struct Checked {
    shared: Shared,
    /// Each operand and union a member was reported at: the operand's
    /// error, one (a union-typed operand gives the union many members,
    /// each of no operand of its own).
    reported: FxHashSet<(Node, TypeId)>,
    /// Each triple of operand, member (`None` where the operand is the
    /// object literal the member is the type of) and union.
    seen: FxHashSet<(Node, Option<TypeId>, TypeId)>,
}

/// The key of `getUnionTypeEx`'s cache of a union of two types, without
/// its reduction (only a subtype reduction's are kept) and alias (that
/// names the union, of the same members): the pair in order.
fn cached_key(types: &[TypeId]) -> Option<(TypeId, TypeId)> {
    let &[a, b] = types else {
        return None;
    };
    Some(if a <= b { (a, b) } else { (b, a) })
}

impl<'a> Checker<'a> {
    /// The members of a union's set before its subtype reduction, where
    /// what the reduction drops is to be kept: in `submilli` mode, of a set
    /// the reduction may shrink.
    pub(crate) fn absorption_snapshot(&self, set: &[TypeId]) -> Option<TypeSet> {
        if set.len() < 2 || self.compiler_options.submilli_scope().is_none() {
            return None;
        }
        Some(set.iter().copied().collect())
    }

    /// Keeps the members of `before` that the subtype reduction dropped
    /// from the set, now `after`, with the union of those kept, as the
    /// last reduction's (for the cache of a union with a union,
    /// [`Checker::keep_cached_absorbed`]), and notes them with the node
    /// being checked, if any, unless a union that holds no value is being
    /// made. A reduction that failed (`reduced` false: the union is the
    /// error type) drops nothing.
    pub(crate) fn note_absorbed(
        &mut self,
        before: Option<TypeSet>,
        after: &[TypeId],
        reduced: bool,
    ) {
        self.strict_check.last_dropped = None;
        let Some(before) = before else {
            return;
        };
        if !reduced || before.len() == after.len() {
            return;
        }
        let kept: FxHashSet<TypeId> = after.iter().copied().collect();
        let members: Vec<TypeId> = before
            .iter()
            .copied()
            .filter(|member| !kept.contains(member))
            .collect();
        if members.is_empty() {
            return;
        }
        // (One list per content: a set reduced again, at another node,
        // drops the same members, and its notes share them.)
        let lists = &mut self.strict_check.dropped_lists;
        let (members, list) = match lists.get_key_value(members.as_slice()) {
            Some((members, &list)) => (Rc::clone(members), list),
            None => {
                let list = lists.len();
                let members: Rc<[TypeId]> = members.into();
                lists.insert(Rc::clone(&members), list);
                (members, list)
            }
        };
        // (The set is reduced already: the union of it reduces nothing,
        // and notes nothing.)
        let union = self.get_union_type_ex(after, UnionReduction::NONE, None, TypeId::NIL);
        let dropped = Dropped {
            members,
            list,
            union,
        };
        self.note_dropped(&dropped);
        self.strict_check.last_dropped = Some(dropped);
    }

    /// Notes `dropped` with the node being checked: while a node is being
    /// checked, unless a union that holds no value is being made at it.
    fn note_dropped(&mut self, dropped: &Dropped) {
        if !self.notes_absorbed() {
            return;
        }
        self.note_union_at(self.current_node, dropped.union);
        let at = (self.current_node, self.type_resolutions.len());
        let node = match self.strict_check.uniting_at {
            Some((noted_at, uniting)) if uniting == at => noted_at,
            _ => self.current_node,
        };
        let noted = AbsorbingUnion {
            node,
            dropped: dropped.clone(),
        };
        match &mut self.strict_check.joining {
            Some(joining) if joining.at == at => joining.noted.push(noted),
            _ => self.strict_check.absorbing.push(noted),
        }
    }

    /// Before `getUnionTypeEx` makes the union its cache of a union with
    /// another type keeps: no reduction is the last yet.
    pub(crate) fn begin_cached_absorbed(&mut self) {
        self.strict_check.last_dropped = None;
    }

    /// Keeps what the subtype reduction of the union of `types` that
    /// `getUnionTypeEx`'s cache now keeps dropped (the last reduction's,
    /// [`Checker::note_absorbed`]), for the cache's answers.
    pub(crate) fn keep_cached_absorbed(
        &mut self,
        types: &[TypeId],
        union_reduction: UnionReduction,
    ) {
        let dropped = self.strict_check.last_dropped.take();
        if union_reduction != UnionReduction::SUBTYPE {
            return;
        }
        let (Some(dropped), Some(key)) = (dropped, cached_key(types)) else {
            return;
        };
        self.strict_check.cached_dropped.insert(key, dropped);
    }

    /// Notes what the subtype reduction of the union of `types` that
    /// `getUnionTypeEx`'s cache answered with `union` dropped, as
    /// [`Checker::note_absorbed`] does where the union is made: the
    /// reduction's own members, kept with the cache's entry (none where
    /// the union is `any`, `unknown` or the error type).
    pub(crate) fn note_absorbed_cached(
        &mut self,
        types: &[TypeId],
        union_reduction: UnionReduction,
        union: TypeId,
    ) {
        if union_reduction != UnionReduction::SUBTYPE
            || !self.notes_absorbed()
            || self.compiler_options.submilli_scope().is_none()
            || self.ty(union).flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
        {
            return;
        }
        let Some(dropped) = cached_key(types)
            .and_then(|key| self.strict_check.cached_dropped.get(&key))
            .cloned()
        else {
            return;
        };
        self.note_dropped(&dropped);
    }

    /// Whether a union is noted now: while a node is being checked, but
    /// not one a union that holds no value is being made at, by the run
    /// itself (at its depth of type resolutions).
    fn notes_absorbed(&self) -> bool {
        !self.current_node.is_nil()
            && self.strict_check.absorbing_held
                != Some((self.current_node, self.type_resolutions.len()))
    }

    /// `run`'s result, noting no union it makes itself: the unions it makes
    /// at the node being checked, at the depth of type resolutions where it
    /// starts, hold no value of the program (an inference, a failed call's
    /// combined signature, an evolving array's final type). A check of
    /// another node it starts (a declaration's initializer resolved first
    /// there), and a resolution it starts (a function's return type from
    /// its body, resolved first while its reduction relates two classes),
    /// note their own: those unions hold values, and the pin makes each
    /// once.
    pub(crate) fn with_absorbing_held<R>(&mut self, run: impl FnOnce(&mut Self) -> R) -> R {
        let held = std::mem::replace(
            &mut self.strict_check.absorbing_held,
            Some((self.current_node, self.type_resolutions.len())),
        );
        let result = run(self);
        self.strict_check.absorbing_held = held;
        result
    }

    /// `unite`'s result, the union that is made for `node`: what it drops is noted
    /// there, whichever node asked for the type first. A `function` of no written
    /// return type unites what it returns (a call of it, written above it or in it,
    /// may ask), so that each return is checked as the value it is; the name of a
    /// pattern its default and what the value has (the function whose parameter the
    /// pattern is may ask, or a name within it).
    pub(crate) fn uniting_at<R>(&mut self, node: Node, unite: impl FnOnce(&mut Self) -> R) -> R {
        let at = (self.current_node, self.type_resolutions.len());
        let outer = self.strict_check.uniting_at.replace((node, at));
        let result = unite(self);
        self.strict_check.uniting_at = outer;
        result
    }

    /// The type `union` makes of the types that the reference of the walk `f`
    /// has on `ways` into a join, in `submilli` mode with no member that it
    /// drops noted where each value was held at that type before
    /// ([`Checker::was_held_before`]): the tests on the ways gave other views
    /// of it, and the join gives back the first (I-882).
    pub(crate) fn join_ways(
        &mut self,
        f: &mut FlowState<'a>,
        ways: JoinedWays<'_>,
        union: impl FnOnce(&mut Self, &mut FlowState<'a>) -> TypeId,
    ) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() {
            return union(self, f);
        }
        let around = self.strict_check.joining.replace(Joining {
            at: (self.current_node, self.type_resolutions.len()),
            noted: Vec::new(),
        });
        let joined = union(self, f);
        let joining = std::mem::replace(&mut self.strict_check.joining, around);
        let noted = joining.map(|joining| joining.noted).unwrap_or_default();
        if !noted.is_empty() && !self.was_held_before(f, joined, ways) {
            self.strict_check.absorbing.extend(noted);
        }
        joined
    }

    /// Whether each value that `ways` lead to a join of the walk `f` with was
    /// held at `joined` before the tests on them: it is the reference's
    /// declared type, or the reference is a name, and each way passes a
    /// point where the walk found that very type, with no assignment after
    /// it. Not where that is not known.
    fn was_held_before(
        &mut self,
        f: &mut FlowState<'a>,
        joined: TypeId,
        ways: JoinedWays<'_>,
    ) -> bool {
        if joined == f.declared_type {
            return true;
        }
        let reference = f.reference;
        let (constant, named) = match f.reference_kind {
            SyntaxKind::ThisKeyword => (true, SymbolId::NIL),
            SyntaxKind::Identifier => {
                let symbol = self.get_resolved_symbol(reference);
                let constant = self.is_constant_reference(reference);
                if !constant
                    && (f.call_ends.is_some()
                        || !self.is_parameter_or_mutable_local_variable(symbol))
                {
                    return false;
                }
                (constant, symbol)
            }
            _ => return false,
        };
        let ways = match ways {
            // (Each turn of a loop starts from where it was entered.)
            JoinedWays::Loop(entered) => return constant && entered == joined,
            JoinedWays::Branches(ways) => ways,
        };
        let join = Join {
            named,
            joined,
            initial: f.initial_type,
            walk: f.walk,
            ways: Box::from(ways),
        };
        if let Some(&known) = self.strict_check.joins_held.get(&join) {
            return known;
        }
        let held = self.passes_the_type(f, joined, ways);
        // (Where a loop on the way is not finished, the answer is of what
        // the walk has found of it so far.)
        if self
            .walk_entries(f)
            .iter()
            .all(|entry| entry.dependency.is_none())
        {
            self.strict_check.joins_held.insert(join, held);
        }
        held
    }

    /// The types that the walk `f` keeps of the shared nodes it passed.
    fn walk_entries(&self, f: &FlowState<'a>) -> &[SharedFlow] {
        usize::try_from(f.shared_flow_start)
            .ok()
            .and_then(|start| self.shared_flows.get(start..))
            .unwrap_or(&[])
    }

    /// Whether each of `ways`, back from a join of the walk `f`, passes a
    /// point where the walk found its reference, a name, of the type
    /// `joined`, before any assignment of it.
    fn passes_the_type(
        &mut self,
        f: &mut FlowState<'a>,
        joined: TypeId,
        ways: &[FlowNodeId],
    ) -> bool {
        let ast = self.ast;
        let reference = f.reference;
        let mut pending = ways.to_vec();
        // (The points where the walk found the type, among those that more
        // than one way passes, which it keeps: not a type of a loop whose
        // analysis has ended since, which found another.)
        let held: FxHashSet<FlowNodeId> = self
            .walk_entries(f)
            .iter()
            .filter(|entry| entry.flow_type.t == joined && self.is_of_now(entry.dependency))
            .map(|entry| entry.flow)
            .collect();
        if held.is_empty() {
            return false;
        }
        let mut seen = FxHashSet::default();
        // (A way around a loop is one only after a way into it.)
        while let Some(flow) = pending.pop() {
            if !seen.insert(flow) {
                continue;
            }
            if seen.len() > WAYS || flow.is_nil() {
                return false;
            }
            let mut guard = None;
            let data = self.flow_data(f, flow, &mut guard);
            let flags = data.flags;
            if held.contains(&flow) {
                continue;
            }
            if flags.intersects(
                FlowFlags::START | FlowFlags::UNREACHABLE | FlowFlags::SUBMILLI_CASE_WRITES,
            ) {
                return false;
            }
            if flags.intersects(FlowFlags::BRANCH_LABEL | FlowFlags::LOOP_LABEL) {
                if data.antecedents.is_empty() {
                    return false;
                }
                pending.extend_from_slice(&data.antecedents);
                continue;
            }
            // (Its declaration, before which it has no value, or a write.)
            let (node, antecedent) = (data.node, data.antecedent);
            if flags.intersects(FlowFlags::ASSIGNMENT)
                && self.is_matching_reference_kind(reference, node, node.kind(ast))
            {
                return false;
            }
            pending.push(antecedent);
        }
        true
    }

    /// Notes, in `submilli` mode, the evolving array `evolving` the flow
    /// walk of the read `reference` makes final, where its element type is
    /// a union (whose subtype reduction may drop a member), by the read's
    /// source file, each pair once.
    pub(crate) fn note_evolving_read(&mut self, reference: Node, evolving: TypeId) {
        let TypeData::EvolvingArray(data) = &self.ty(evolving).data else {
            return;
        };
        if !self
            .ty(data.element_type)
            .flags
            .intersects(TypeFlags::UNION)
            || self.compiler_options.submilli_scope().is_none()
            || !self
                .strict_check
                .evolving_seen
                .insert((reference, evolving))
        {
            return;
        }
        let file = get_source_file_of_node(self.ast, reference);
        self.strict_check
            .evolving_reads
            .entry(file)
            .or_default()
            .push((reference, evolving));
    }

    /// The strict check of the members the unions noted while
    /// `source_file` was checked dropped, and of those the final types of
    /// its evolving arrays dropped at the reads whose type is one (D-924),
    /// in `submilli` mode, as its check ends: each member at its union,
    /// once per operand.
    pub(crate) fn strict_check_absorbed(&mut self, source_file: Node) {
        let absorbing = std::mem::take(&mut self.strict_check.absorbing);
        if self.compiler_options.submilli_scope().is_none()
            || with_source_file_info(self.ast, source_file, |info| info.is_declaration_file)
        {
            return;
        }
        self.note_checked_file(source_file);
        let mut checked = Checked {
            shared: std::mem::take(&mut self.strict_check.absorbed),
            ..Checked::default()
        };
        // (As the deferred sites are checked again, just after: no
        // resolution is in progress, and a pair is decided once, not
        // deferred at each site of it, D-931.)
        self.deciding(|checker| {
            checker.strict_check_notes(absorbing, &mut checked);
            checker.strict_check_evolving_reads(source_file, &mut checked);
        });
        self.strict_check.absorbed = checked.shared;
    }

    /// The strict check of the members of the notes `absorbing`: a note of
    /// one reduction whose members each held at the union holds again; the
    /// notes of one reduction share its base.
    fn strict_check_notes(&mut self, absorbing: Vec<AbsorbingUnion>, checked: &mut Checked) {
        let mut operands = Operands::default();
        for AbsorbingUnion { node, dropped } in absorbing {
            let Dropped {
                members,
                list,
                union,
            } = dropped;
            let note = (list, union);
            if checked.shared.held_notes.contains(&note) {
                continue;
            }
            let owner = self.absorbed_owner(node);
            if let Some(owner) = owner {
                if !operands.contains_key(&owner) {
                    let values = self.operand_values(node, owner);
                    let index = self.index_values(values);
                    operands.insert(owner, index);
                }
            }
            let place = self.note_place(node, owner.and_then(|owner| operands.get(&owner)));
            let key = BaseKey::Note(list, union);
            let mut base = match checked.shared.bases.remove(&key) {
                Some(base) => base,
                None => self.make_base(&members, union, checked),
            };
            // (An object literal inside the node is no other site's: its
            // member is reported at it, by a walk.)
            let all_held = if self.literal_inside(&base, node) {
                self.walk_members(&members, union, &place, checked)
            } else {
                self.check_by_base(&mut base, union, &place, checked)
            };
            checked.shared.bases.insert(key, base);
            if all_held {
                checked.shared.held_notes.insert(note);
            }
        }
    }

    /// The strict check of the members the final types of the evolving
    /// arrays of `source_file` dropped, at the reads whose type is one: an
    /// evolving type's dropped members found once, and none again where
    /// each held; the reads of one evolving type share its base.
    fn strict_check_evolving_reads(&mut self, source_file: Node, checked: &mut Checked) {
        let reads = self
            .strict_check
            .evolving_reads
            .remove(&source_file)
            .unwrap_or_default();
        for pair in &reads {
            self.strict_check.evolving_seen.remove(pair);
        }
        if reads.is_empty() {
            return;
        }
        let symbols: FxHashSet<SymbolId> = reads
            .iter()
            .filter_map(|&(read, _)| self.typed_facts().expression(read)?.symbol)
            .collect();
        let writes = evolving_writes(self, source_file, &symbols);
        let mut done: FxHashSet<(SymbolId, TypeId)> = FxHashSet::default();
        let mut write_index: FxHashMap<SymbolId, OperandIndex> = FxHashMap::default();
        for (read, evolving) in reads {
            let TypeData::EvolvingArray(data) = &self.ty(evolving).data else {
                continue;
            };
            let (element_type, final_array_type) = (data.element_type, data.final_array_type);
            // (Only where the read's type is the final type: the flow walk
            // also makes an array final where it narrows.)
            if self.recorded_type(read) != Some(final_array_type) {
                continue;
            }
            let Some(symbol) = self.typed_facts().expression(read).and_then(|f| f.symbol) else {
                continue;
            };
            if checked.shared.held_finals.contains(&evolving) || !done.insert((symbol, evolving)) {
                continue;
            }
            let dropped = match checked.shared.finals.get(&evolving) {
                Some(dropped) => dropped.clone(),
                None => {
                    let dropped = self.final_dropped(element_type, final_array_type);
                    checked.shared.finals.insert(evolving, dropped.clone());
                    dropped
                }
            };
            let Some((members, union)) = dropped else {
                continue;
            };
            if !write_index.contains_key(&symbol) {
                let values: Vec<(Node, Option<TypeId>)> = writes
                    .get(&symbol)
                    .map(|values| {
                        values
                            .iter()
                            .map(|&value| (value, self.context_free_types.get(&value).copied()))
                            .collect()
                    })
                    .unwrap_or_default();
                let index = self.index_values(values);
                write_index.insert(symbol, index);
            }
            let place = Place {
                node: read,
                index: write_index.get(&symbol),
                literals: false,
                left: None,
            };
            let key = BaseKey::Evolving(evolving);
            let mut base = match checked.shared.bases.remove(&key) {
                Some(base) => base,
                None => self.make_base(&members, union, checked),
            };
            let all_held = self.check_by_base(&mut base, union, &place, checked);
            checked.shared.bases.insert(key, base);
            if all_held {
                checked.shared.held_finals.insert(evolving);
            }
        }
    }

    /// The strict check of the members `members` dropped at `union`, at
    /// their places (a note with an object literal inside its node): each
    /// slot's members that did not hold, up to the first reported (a later
    /// one at the slot is the same operand's error). Whether every pair
    /// held.
    fn walk_members(
        &mut self,
        members: &[TypeId],
        union: TypeId,
        place: &Place<'_>,
        checked: &mut Checked,
    ) -> bool {
        let mut all_held = true;
        // (The keys of the members of the operands of a union's type, made
        // for this walk alone.)
        let mut by_member: Option<FxHashMap<TypeId, TypeId>> = None;
        for &source in members {
            if checked.shared.held.contains(&(source, union)) {
                continue;
            }
            let slot = self.absorbed_slot(place, source, &mut by_member);
            let operand = slot_node(place, slot);
            if self.strict_check_member(source, union, operand, place, checked) != Met::Held {
                all_held = false;
            }
        }
        all_held
    }

    /// The base of the members of `members` that did not hold at `union`:
    /// each in the chain of its key, its key found once.
    fn make_base(&mut self, members: &[TypeId], union: TypeId, checked: &Checked) -> Base {
        let mut base = Base::default();
        for &member in members {
            if checked.shared.held.contains(&(member, union)) {
                continue;
            }
            if let Some(literal) = self.object_literal_of(member) {
                let file = get_source_file_of_node(self.ast, literal);
                base.literals
                    .entry(file)
                    .or_default()
                    .push((literal.pos(self.ast), literal));
            }
            let key = self.absorbed_key(member);
            let item = base.members.list.len();
            base.members.list.push((member, key));
            base.by_key.entry(key).or_default().push(item);
        }
        for literals in base.literals.values_mut() {
            literals.sort_unstable();
        }
        base.members.held = vec![false; base.members.list.len()];
        base.members.live = base.members.list.len();
        base
    }

    /// The keys of the members of the union key `union`, made once for the
    /// program.
    fn keyset(&mut self, union: TypeId, shared: &mut Shared) -> Rc<FxHashSet<TypeId>> {
        if let Some(keys) = shared.keysets.get(&union) {
            return Rc::clone(keys);
        }
        let mut keys = FxHashSet::default();
        for member in self.union_members(union) {
            keys.insert(self.absorbed_key(member));
        }
        let keys = Rc::new(keys);
        shared.keysets.insert(union, Rc::clone(&keys));
        keys
    }

    /// Whether an object literal of `base` is inside `node`: of those of
    /// its file, by position (a descendant starts within the node's span),
    /// those that start there, each asked; so a site costs the literals
    /// within its own text, not the base's.
    fn literal_inside(&self, base: &Base, node: Node) -> bool {
        if base.literals.is_empty() {
            return false;
        }
        let ast = self.ast;
        let Some(literals) = base.literals.get(&get_source_file_of_node(ast, node)) else {
            return false;
        };
        let (start, end) = (node.pos(ast), node.end(ast));
        let from = literals.partition_point(|&(pos, _)| pos < start);
        literals
            .get(from..)
            .unwrap_or_default()
            .iter()
            .take_while(|&&(pos, _)| pos < end)
            .any(|&(_, literal)| is_node_descendant_of(ast, literal, node))
    }

    /// The strict check of the note (or read) at `place` by its base, as a
    /// walk of it: the members of each key of its operands at the first
    /// operand of the key; then, in the union keys' order, the members of
    /// each union key's at the first operand of it, but those of an own
    /// key or an earlier union key's; then, unless one union key has every
    /// member, the others at a logical operator's left or the node; each
    /// up to that operand's error, each slot from where its list's scans
    /// stopped passing members. Whether every pair held.
    fn check_by_base(
        &mut self,
        base: &mut Base,
        union: TypeId,
        place: &Place<'_>,
        checked: &mut Checked,
    ) -> bool {
        let unions: &[TypeId] = place
            .index
            .map(|index| index.unions.as_slice())
            .unwrap_or_default();
        let mut keysets = Vec::with_capacity(unions.len());
        for &site_union in unions {
            let keys = self.keyset(site_union, &mut checked.shared);
            union_chain(base, site_union, &keys);
            keysets.push(keys);
        }
        let Base {
            members,
            by_key,
            by_union,
            containing,
            lists,
            ..
        } = base;
        let mut claims = Claims {
            own: place.index.map(|index| &index.by_key),
            unions,
            keysets,
            containing,
            first: FxHashMap::default(),
        };
        if let Some(index) = place.index {
            for &key in &index.keys {
                let Some(chain) = by_key.get_mut(&key) else {
                    continue;
                };
                let operand = slot_node(place, Slot::Key(key));
                self.scan_chain(chain, members, union, (operand, place), checked);
            }
        }
        // (A slot per union key, in their order, and the left or node:
        // each list's own scans.)
        if !lists.contains_key(unions) {
            let slots = std::iter::repeat_with(Scan::default)
                .take(unions.len().saturating_add(1))
                .collect();
            lists.insert(unions.to_vec(), slots);
        }
        let Some(scans) = lists.get_mut(unions) else {
            return members.live == 0;
        };
        let mut scans = scans.iter_mut();
        for (position, &site_union) in unions.iter().enumerate() {
            let (Some(scan), Some(items)) = (scans.next(), by_union.get(&site_union)) else {
                continue;
            };
            let slot = SlotScan {
                items: Some(items),
                position: Some(position),
                operand: slot_node(place, Slot::Union(site_union)),
                place,
            };
            self.scan_slot(scan, &slot, members, union, &mut claims, checked);
        }
        // (None is checked at the left or node where one of the site's
        // union keys has every member.)
        let whole = unions.iter().any(|site_union| {
            by_union
                .get(site_union)
                .is_some_and(|items| items.len() == members.list.len())
        });
        if let (false, Some(scan)) = (whole, scans.next()) {
            let rest = if place.left.is_some() {
                Slot::Left
            } else {
                Slot::Node
            };
            let slot = SlotScan {
                items: None,
                position: None,
                operand: slot_node(place, rest),
                place,
            };
            self.scan_slot(scan, &slot, members, union, &mut claims, checked);
        }
        members.live == 0
    }

    /// The strict check at a slot's operand of the members the slot takes
    /// at the site, in order, up to the operand's error: first those its
    /// list's scans kept (a held one cut), then those of its source from
    /// where they stopped. A member every site of the list passes (held,
    /// or an earlier slot's: a union key's before the slot's, or any for
    /// the left or node) is passed once for the list; another is kept,
    /// whether the site's own key's (checked at its own operand), checked
    /// or not.
    fn scan_slot(
        &mut self,
        scan: &mut Scan,
        slot: &SlotScan<'_>,
        members: &mut Members,
        union: TypeId,
        claims: &mut Claims<'_>,
        checked: &mut Checked,
    ) {
        let operand = slot.operand;
        let held = |members: &Members, checked: &Checked, item: usize, member: TypeId| {
            members.held.get(item).copied().unwrap_or(true)
                || checked.shared.held.contains(&(member, union))
        };
        let mut previous: Option<usize> = None;
        let mut current = scan.kept.head;
        while let Some(at) = current {
            if checked.reported.contains(&(operand, union)) {
                return;
            }
            let (Some(&item), Some(&next)) = (scan.kept.items.get(at), scan.kept.next.get(at))
            else {
                break;
            };
            let Some(&(member, key)) = members.list.get(item) else {
                break;
            };
            let cut = held(members, checked, item, member)
                || (!claims.own(key)
                    && self.strict_check_member(member, union, operand, slot.place, checked)
                        == Met::Held);
            if cut {
                members.mark(item);
                scan.kept.cut(previous, at, next);
            } else {
                previous = Some(at);
            }
            current = next;
        }
        loop {
            if checked.reported.contains(&(operand, union)) {
                return;
            }
            let item = match slot.items {
                Some(items) => items.get(scan.next).copied(),
                None => (scan.next < members.list.len()).then_some(scan.next),
            };
            let Some(item) = item else {
                return;
            };
            let Some(&(member, key)) = members.list.get(item) else {
                return;
            };
            scan.next = scan.next.saturating_add(1);
            if held(members, checked, item, member) {
                members.mark(item);
                continue;
            }
            let earlier = match slot.position {
                Some(position) => claims.first_union(key) != Some(position),
                None => claims.first_union(key).is_some(),
            };
            if earlier {
                continue;
            }
            if !claims.own(key)
                && self.strict_check_member(member, union, operand, slot.place, checked)
                    == Met::Held
            {
                members.mark(item);
            } else {
                scan.kept.push(item);
            }
        }
    }

    /// The strict check of the members of `chain` at `operand`, in order,
    /// up to the operand's error; a member whose pair held is cut, and
    /// marked.
    fn scan_chain(
        &mut self,
        chain: &mut Chain,
        members: &mut Members,
        union: TypeId,
        (operand, place): (Node, &Place<'_>),
        checked: &mut Checked,
    ) {
        let mut previous: Option<usize> = None;
        let mut current = chain.head;
        while let Some(at) = current {
            if checked.reported.contains(&(operand, union)) {
                break;
            }
            let (Some(&item), Some(&next)) = (chain.items.get(at), chain.next.get(at)) else {
                break;
            };
            let Some(&(member, _)) = members.list.get(item) else {
                break;
            };
            if self.strict_check_member(member, union, operand, place, checked) == Met::Held {
                chain.cut(previous, at, next);
                members.mark(item);
            } else {
                previous = Some(at);
            }
            current = next;
        }
    }

    /// The members of the element type of an evolving array that its
    /// final type `final_array_type` dropped, with the final type's
    /// union, if any.
    fn final_dropped(
        &mut self,
        element_type: TypeId,
        final_array_type: TypeId,
    ) -> Option<(Rc<[TypeId]>, TypeId)> {
        let &union = self.get_type_arguments(final_array_type).first()?;
        let kept: FxHashSet<TypeId> = self.union_members(union).into_iter().collect();
        let members: Vec<TypeId> = self
            .union_members(element_type)
            .into_iter()
            .filter(|member| !kept.contains(member))
            .collect();
        (!members.is_empty()).then(|| (members.into(), union))
    }

    /// [`Checker::strict_check_dropped`] at `operand`, the first of `place`
    /// that gives the member `source`; where what that operand's value is
    /// made the pair hold, at each other operand that gives it too, in
    /// order, up to the first error.
    fn strict_check_member(
        &mut self,
        source: TypeId,
        union: TypeId,
        operand: Node,
        place: &Place<'_>,
        checked: &mut Checked,
    ) -> Met {
        let met = self.strict_check_dropped(source, union, operand, checked);
        // (A literal that is an operand gives its type to no other; what a call
        // makes by one, and a variable that holds an earlier result of it, have
        // one type, I-2008.)
        let literal = self.object_literal_of(source);
        if met != Met::HeldHere
            || literal.is_some_and(|literal| is_operand(self.ast, literal, place.node))
        {
            return met;
        }
        for other in self.operands_of(source, place, checked) {
            if other == operand || literal.is_some() && !names_a_value(self.ast, other) {
                continue;
            }
            match self.strict_check_dropped(source, union, other, checked) {
                Met::HeldHere | Met::Other => {}
                met => return met,
            }
        }
        met
    }

    /// The operands of `place` whose type is `member`'s or a union with it,
    /// in order; then a logical operator's left, where its is.
    fn operands_of(
        &mut self,
        member: TypeId,
        place: &Place<'_>,
        checked: &mut Checked,
    ) -> Vec<Node> {
        let key = self.absorbed_key(member);
        let mut operands = Vec::new();
        if let Some(index) = place.index {
            let mut positions = index.by_key.get(&key).cloned().unwrap_or_default();
            for (&union, of_union) in &index.by_union {
                if self.keyset(union, &mut checked.shared).contains(&key) {
                    positions.extend(of_union);
                }
            }
            positions.sort_unstable();
            operands.extend(
                positions
                    .into_iter()
                    .filter_map(|position| index.nodes.get(position).copied()),
            );
        }
        if let Some(left) = place.left
            && let Some(ty) = self.recorded_type(left)
            && self.keyset(ty, &mut checked.shared).contains(&key)
        {
            operands.push(left);
        }
        operands
    }

    /// The strict check of the member `source` a union dropped at the
    /// union `union`, reported at `operand`, once per triple; once per
    /// operand and union where the operand is the object literal `source`
    /// is the type of (a check of it again makes another type); not again
    /// where the pair held of any value (a site's own check: its operand
    /// only places the report), but again at another operand where what the
    /// operand's value is made it hold; none where a member was reported at the operand and
    /// union already (its error is the operand's). (No `any` reaches
    /// here: a union with `any` is `any`, reduced by nothing.)
    fn strict_check_dropped(
        &mut self,
        source: TypeId,
        union: TypeId,
        operand: Node,
        checked: &mut Checked,
    ) -> Met {
        if checked.shared.held.contains(&(source, union)) {
            return Met::Held;
        }
        if checked.reported.contains(&(operand, union)) {
            return Met::Other;
        }
        let key = (self.object_literal_of(source) != Some(operand)).then_some(source);
        if !checked.seen.insert((operand, key, union)) {
            return Met::Other;
        }
        if self.is_of_its_default(operand, source) {
            return Met::Other;
        }
        let mut errors = Vec::new();
        match self.strict_check_value(source, union, operand, &mut errors) {
            Outcome::Held => {
                let pair = (source, union);
                if !checked.shared.held_by_value.contains(&pair) {
                    if self.holds_of_any_value(source, union) {
                        checked.shared.held.insert(pair);
                        return Met::Held;
                    }
                    checked.shared.held_by_value.insert(pair);
                }
                return Met::HeldHere;
            }
            Outcome::Reported => {}
            Outcome::Undecided => return Met::Other,
        }
        // (A guard whose value no one calls by the union's type is related
        // with its predicate trusted; another site of the pair may not be
        // one.)
        if errors.iter().any(Self::is_of_predicates) && self.is_held_at_its_context(source, operand)
        {
            let mut others = Vec::new();
            let saved = std::mem::replace(&mut self.strict_check.trusts_guards, true);
            let outcome = self.strict_check_value(source, union, operand, &mut others);
            self.strict_check.trusts_guards = saved;
            if outcome != Outcome::Reported {
                return Met::Other;
            }
            errors = others;
        }
        self.report_value_errors(errors, operand);
        self.note_dropped_report(operand);
        checked.reported.insert((operand, union));
        Met::Reported
    }

    /// Whether the member `ty` that the union of the pattern's name `element` dropped
    /// is its default's, not that of the value the pattern takes apart: the pin relates
    /// each default to the type of its name, which is a site.
    fn is_of_its_default(&mut self, element: Node, ty: TypeId) -> bool {
        let ast = self.ast;
        if element.kind(ast) != SyntaxKind::BindingElement {
            return false;
        }
        let default = element.initializer(ast);
        default.is_some() && self.type_of_value(default) == ty
    }

    /// The object literal expression whose type `ty` is (its symbol's
    /// declaration), if any.
    pub(super) fn object_literal_of(&self, ty: TypeId) -> Option<Node> {
        let symbol = self.ty(ty).symbol;
        if symbol.is_nil()
            || !self
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::OBJECT_LITERAL)
        {
            return None;
        }
        let declaration = self.sym(symbol).value_declaration;
        (!declaration.is_nil() && declaration.kind(self.ast) == SyntaxKind::ObjectLiteralExpression)
            .then_some(declaration)
    }

    /// The members of `ty`: of a union its types, else itself.
    pub(super) fn union_members(&self, ty: TypeId) -> Vec<TypeId> {
        if self.ty(ty).flags.intersects(TypeFlags::UNION) {
            self.ty(ty).types_list().to_vec()
        } else {
            vec![ty]
        }
    }

    /// The node whose operands give the union noted at `node` its members:
    /// `node` itself where it is a conditional, a binary operator, an
    /// array literal or a function; the function a return `node` is in (a
    /// function's return type is inferred where a return of it is checked
    /// first, or where it is called or declared); else none.
    fn absorbed_owner(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ConditionalExpression
            | SyntaxKind::BinaryExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor => Some(node),
            SyntaxKind::ReturnStatement => {
                let container = get_containing_function(ast, node);
                (!container.is_nil()).then_some(container)
            }
            _ => None,
        }
    }

    /// The place of the note at `node`, of its owner's operands `index`:
    /// an object literal inside it is its own place, and a logical
    /// operator's left is one (of which the union takes the part that is
    /// not falsy, or not nullish).
    fn note_place<'i>(&self, node: Node, index: Option<&'i OperandIndex>) -> Place<'i> {
        let ast = self.ast;
        let logical = node.kind(ast) == SyntaxKind::BinaryExpression
            && matches!(
                node.operator_token(ast).kind(ast),
                SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken
            );
        Place {
            node,
            index,
            literals: true,
            left: logical.then(|| node.left(ast)),
        }
    }

    /// Where the member `source` is reported at `place`: an object literal
    /// inside the node at itself, where the place takes them (each check
    /// of it, as an argument of each candidate, makes a new type, of which
    /// the check recorded one); else the first operand of its key (an
    /// array literal's element or spread, a conditional's branch, a binary
    /// operator's right, a function's own return, an evolving array's
    /// write); else the first operand of the first union's key, in the
    /// keys' order, with a member of its key (`by_member`, made on the
    /// first ask); else the left of a logical operator; else the node.
    fn absorbed_slot(
        &mut self,
        place: &Place<'_>,
        source: TypeId,
        by_member: &mut Option<FxHashMap<TypeId, TypeId>>,
    ) -> Slot {
        if place.literals {
            if let Some(literal) = self.object_literal_of(source) {
                if is_node_descendant_of(self.ast, literal, place.node) {
                    return Slot::Literal(literal);
                }
            }
        }
        let key = self.absorbed_key(source);
        if place
            .index
            .is_some_and(|index| index.by_key.contains_key(&key))
        {
            return Slot::Key(key);
        }
        self.other_slot(place, key, by_member)
    }

    /// Where a member of key `key` is reported at `place` where it has no
    /// operand of the key: the first operand of the first union's key, in
    /// the keys' order, with a member of the key (`by_member`, made on the
    /// first ask); else the left of a logical operator; else the node.
    fn other_slot(
        &mut self,
        place: &Place<'_>,
        key: TypeId,
        by_member: &mut Option<FxHashMap<TypeId, TypeId>>,
    ) -> Slot {
        if let Some(index) = place.index {
            if !index.unions.is_empty() {
                if by_member.is_none() {
                    let mut map = FxHashMap::default();
                    for &union in &index.unions {
                        for member in self.union_members(union) {
                            let member_key = self.absorbed_key(member);
                            map.entry(member_key).or_insert(union);
                        }
                    }
                    *by_member = Some(map);
                }
                if let Some(&union) = by_member.as_ref().and_then(|map| map.get(&key)) {
                    return Slot::Union(union);
                }
            }
        }
        if place.left.is_some() {
            return Slot::Left;
        }
        Slot::Node
    }

    /// The operands of `owner` with their recorded types: a conditional's
    /// branches, a binary operator's right, an array literal's elements (a
    /// spread's by its iterated elements), or a function's own returns (an
    /// arrow's expression body).
    fn operand_values(&mut self, node: Node, owner: Node) -> Vec<(Node, Option<TypeId>)> {
        let ast = self.ast;
        let mut values: Vec<(Node, Option<TypeId>)> = Vec::new();
        if node.kind(ast) == SyntaxKind::ConditionalExpression {
            for branch in [node.when_true(ast), node.when_false(ast)] {
                values.push((branch, self.recorded_type(branch)));
            }
        } else if node.kind(ast) == SyntaxKind::BinaryExpression {
            let right = node.right(ast);
            values.push((right, self.recorded_type(right)));
        } else if node.kind(ast) == SyntaxKind::ArrayLiteralExpression {
            let elements: Vec<Node> = owner.elements(ast).iter().collect();
            for element in elements {
                let ty = if element.kind(ast) == SyntaxKind::SpreadElement {
                    self.recorded_type(element.expression(ast)).map(|spread| {
                        self.get_iteration_type_of_iterable(
                            IterationUse::SPREAD,
                            IterationTypeKind::YIELD,
                            spread,
                            Node::NIL,
                        )
                    })
                } else {
                    self.recorded_type(element)
                };
                values.push((element, ty));
            }
        } else {
            let body = owner.body(ast);
            if is_arrow_function(ast, owner)
                && !body.is_nil()
                && body.kind(ast) != SyntaxKind::Block
            {
                values.push((body, self.recorded_type(body)));
            } else if !body.is_nil() {
                let mut returned = Vec::new();
                for_each_return_statement(ast, body, |statement| {
                    let expression = statement.expression(ast);
                    if !expression.is_nil() {
                        returned.push(expression);
                    }
                    false
                });
                for expression in returned {
                    values.push((expression, self.recorded_type(expression)));
                }
            }
        }
        values
    }

    /// The index of operands `values` (nil or no type where none is
    /// recorded).
    fn index_values(&mut self, values: Vec<(Node, Option<TypeId>)>) -> OperandIndex {
        let mut index = OperandIndex::default();
        for (position, (operand, ty)) in values.into_iter().enumerate() {
            index.nodes.push(operand);
            let Some(ty) = ty.filter(|ty| !ty.is_nil()) else {
                continue;
            };
            let key = self.absorbed_key(ty);
            index.by_key.entry(key).or_default().push(position);
            // (An operand of a union's type gives the union each of its
            // members: found by them after the operands' own types. By the
            // union's key, its literals widened, as the pin's union takes
            // an element: `1 | P` and `2 | P` are one.)
            if self.ty(ty).flags.intersects(TypeFlags::UNION) {
                index.by_union.entry(key).or_default().push(position);
            }
        }
        index.keys = index.by_key.keys().copied().collect();
        index.keys.sort_unstable();
        index.unions = index.by_union.keys().copied().collect();
        index.unions.sort_unstable();
        index
    }

    /// A type as a union's member compares to an operand's: an object
    /// literal's regular type, a literal's base type.
    fn absorbed_key(&mut self, ty: TypeId) -> TypeId {
        let base = self.get_base_type_of_literal_type(ty);
        self.get_regular_type_of_object_literal(base)
    }

    /// The type the check recorded of the expression `node`, if any.
    fn recorded_type(&self, node: Node) -> Option<TypeId> {
        self.typed_facts()
            .expression(node)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())
    }
}

/// Finds the members of the union key `union` of `base`, once: its members
/// of a key of the union's members (`keys`), in order, found by the fewer
/// of the base's keys and the union's; each such key is recorded with the
/// union.
fn union_chain(base: &mut Base, union: TypeId, keys: &FxHashSet<TypeId>) {
    if base.by_union.contains_key(&union) {
        return;
    }
    let mut found: Vec<TypeId> = if base.by_key.len() <= keys.len() {
        base.by_key
            .keys()
            .copied()
            .filter(|key| keys.contains(key))
            .collect()
    } else {
        keys.iter()
            .copied()
            .filter(|key| base.by_key.contains_key(key))
            .collect()
    };
    found.sort_unstable();
    let mut items: Vec<usize> = Vec::new();
    for key in found {
        if let Some(chain) = base.by_key.get(&key) {
            items.extend(chain.items.iter().copied());
        }
        base.containing.entry(key).or_default().push(union);
    }
    items.sort_unstable();
    base.by_union.insert(union, items);
}

/// Whether `value` is, through parentheses and a `satisfies`, an operand that `owner` unites:
/// an element, a branch, an operand of an operator, or what the function
/// returns.
fn is_operand(ast: &Ast, value: Node, owner: Node) -> bool {
    let mut parent = value.parent(ast);
    while parent.is_some()
        && matches!(
            parent.kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
        )
    {
        parent = parent.parent(ast);
    }
    parent.is_some()
        && (parent == owner
            || parent.kind(ast) == SyntaxKind::ReturnStatement
                && get_containing_function(ast, parent) == owner)
}

/// Whether a way out of `operand`, or of what it spreads, reads a value by a
/// name, or assigns it, which another place then holds. What a call gives is
/// taken for a value that it makes (I-1862).
fn names_a_value(ast: &Ast, operand: Node) -> bool {
    let mut pending = vec![operand];
    while let Some(node) = pending.pop() {
        let node = past_transparent(ast, node);
        if node.is_nil() || object_ways(ast, node, &mut pending) {
            continue;
        }
        match node.kind(ast) {
            SyntaxKind::SpreadElement
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression => pending.push(node.expression(ast)),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                pending.push(read_of(ast, node));
            }
            SyntaxKind::Identifier | SyntaxKind::ThisKeyword | SyntaxKind::BinaryExpression => {
                return true;
            }
            SyntaxKind::ArrayLiteralExpression => pending.extend(node.elements(ast)),
            _ => {}
        }
    }
    false
}

/// The node of `slot` at `place`.
fn slot_node(place: &Place<'_>, slot: Slot) -> Node {
    let operand = |positions: Option<&Vec<usize>>| {
        place
            .index
            .and_then(|index| index.nodes.get(*positions?.first()?).copied())
    };
    match slot {
        Slot::Literal(literal) => Some(literal),
        Slot::Key(key) => operand(place.index.and_then(|index| index.by_key.get(&key))),
        Slot::Union(union) => operand(place.index.and_then(|index| index.by_union.get(&union))),
        Slot::Left => place.left,
        Slot::Node => None,
    }
    .unwrap_or(place.node)
}

/// The writes of the evolving arrays of `symbols` in `source_file`, by
/// syntax and the recorded symbols: the values passed to `push` or
/// `unshift` of an identifier of one, or written at its element (`xs[k] =
/// v`), in source order (each indexed by the type the flow walk added, its
/// context-free type, [`Checker::index_values`]). One walk, an explicit
/// stack, each node once.
fn evolving_writes(
    checker: &Checker<'_>,
    source_file: Node,
    symbols: &FxHashSet<SymbolId>,
) -> Writes {
    let ast = checker.ast;
    let mut writes = Writes::default();
    let mut stack = vec![source_file];
    while let Some(node) = stack.pop() {
        // (In reverse, so that the children are visited in source order:
        // the writes are kept in it.)
        let start = stack.len();
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
        if let Some(children) = stack.get_mut(start..) {
            children.reverse();
        }
        if node.kind(ast) != SyntaxKind::Identifier {
            continue;
        }
        let Some(symbol) = checker
            .typed_facts()
            .expression(node)
            .and_then(|f| f.symbol)
        else {
            continue;
        };
        if !symbols.contains(&symbol) {
            continue;
        }
        let parent = node.parent(ast);
        let values: Vec<Node> = if is_property_access_expression(ast, parent)
            && parent.expression(ast) == node
            && is_call_expression(ast, parent.parent(ast))
            && parent.parent(ast).expression(ast) == parent
            && is_push_or_unshift_identifier(ast, parent.name(ast))
        {
            parent.parent(ast).arguments(ast).iter().collect()
        } else if is_element_access_expression(ast, parent)
            && parent.expression(ast) == node
            && is_binary_expression(ast, parent.parent(ast))
            && parent.parent(ast).operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
            && parent.parent(ast).left(ast) == parent
        {
            vec![parent.parent(ast).right(ast)]
        } else {
            continue;
        };
        writes.entry(symbol).or_default().extend(values);
    }
    writes
}

#[cfg(test)]
mod tests {
    use super::{Chain, Members};

    #[test]
    fn a_chain_cuts_its_head_a_middle_member_and_its_tail() {
        let mut chain = Chain::default();
        for item in [1, 2, 3, 4] {
            chain.push(item);
        }
        // (Items 1, 2, 3, 4 at 0, 1, 2, 3.)
        chain.cut(None, 0, Some(1));
        assert_eq!(chain.left(), [2, 3, 4]);
        chain.cut(Some(1), 2, Some(3));
        assert_eq!(chain.left(), [2, 4]);
        chain.cut(Some(1), 3, None);
        assert_eq!(chain.left(), [2]);
        // (An item pushed after the tail's cut follows the new tail.)
        chain.push(5);
        assert_eq!(chain.left(), [2, 5]);
        chain.cut(None, 1, Some(4));
        chain.cut(None, 4, None);
        assert_eq!(chain.left(), Vec::<usize>::new());
        assert_eq!(chain.tail, None);
    }

    #[test]
    fn members_count_each_member_once_to_none_live() {
        let mut marks = Members {
            list: Vec::new(),
            held: vec![false; 3],
            live: 3,
        };
        marks.mark(1);
        marks.mark(1);
        assert_eq!(marks.live, 2);
        marks.mark(0);
        // (An item out of the members marks nothing.)
        marks.mark(7);
        assert_eq!(marks.live, 1);
        marks.mark(2);
        assert_eq!(marks.live, 0);
        assert_eq!(marks.held, [true, true, true]);
    }
}
