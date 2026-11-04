//! `InferenceState`, its caches and key types, and the inference stack.

use crate::prelude::*;

// PORT: Go `*InferenceState` is pooled on the checker
// (`Checker::freeinference_state: Option<Rc<RefCell<InferenceState>>>`).
// PERF: `infer_types` holds the one mutable borrow of the pooled state for
// the whole inference, and every inference function takes
// `n: &mut InferenceState`, so the hot paths make no `RefCell` checks. A
// nested inference takes another state from the pool, never this one.

// Go: checker/inference.go:11 InferenceKey
// ts#64553 (Go N' inference.go:11 InferenceKey): the key also holds the
// priority and the variance of the inference state, so a cached inference
// from type arguments is reused only in the same state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InferenceKey {
    pub source: TypeId,
    pub target: TypeId,
    pub priority: InferencePriority,
    pub contravariant: bool,
    pub bivariant: bool,
}

impl InferenceKey {
    /// PORT: perf. The two ids as one word.
    #[inline]
    fn ids_word(&self) -> u64 {
        ((self.source.0 as u64) << 32) | self.target.0 as u64
    }

    /// PORT: perf. The priority bits and the two variance flags as one word.
    #[inline]
    fn state_word(&self) -> u64 {
        ((self.priority.bits() as u32 as u64) << 2)
            | ((self.contravariant as u64) << 1)
            | self.bivariant as u64
    }
}

// PORT: the ids are hashed as one word and the state as a second word. No
// code iterates maps with these keys.
impl std::hash::Hash for InferenceKey {
    #[inline]
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.ids_word());
        state.write_u64(self.state_word());
    }
}

// PORT: perf. The same words through an Fx mix, which is the hash that
// `FxHashMap` computes for this key.
impl FlatKey for InferenceKey {
    #[inline]
    fn flat_hash(&self) -> u64 {
        use std::hash::Hasher;
        let mut h = rustc_hash::FxHasher::default();
        h.write_u64(self.ids_word());
        h.write_u64(self.state_word());
        h.finish()
    }
}

/// PORT: perf. Not in Go. `InferenceState::definitely_unrelated`: a
/// direct-mapped cache of `types_definitely_unrelated` for the source and
/// target pairs of `infer_from_object_types` in one inference. A slot holds
/// the pair as one word and `(generation << 1) | answer`; a slot of an
/// earlier inference on this pooled state has another generation, so
/// nothing is cleared between inferences.
pub struct DefinitelyUnrelatedCache {
    slots: Box<[(u64, u64); Self::SLOTS]>,
}

impl DefinitelyUnrelatedCache {
    const SLOTS: usize = 1024;

    #[inline]
    fn slot(pair: u64) -> usize {
        // The murmur3 finalizer, as for `RecursionKey`.
        let mut x = pair;
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        (x ^ (x >> 33)) as usize & (Self::SLOTS - 1)
    }

    #[inline]
    #[must_use]
    pub fn get(&self, pair: u64, generation: u64) -> Option<bool> {
        let (p, g) = self.slots[Self::slot(pair)];
        (p == pair && g >> 1 == generation).then_some(g & 1 != 0)
    }

    #[inline]
    pub fn put(&mut self, pair: u64, generation: u64, unrelated: bool) {
        self.slots[Self::slot(pair)] = (pair, (generation << 1) | u64::from(unrelated));
    }
}

impl Default for DefinitelyUnrelatedCache {
    fn default() -> Self {
        Self {
            slots: Box::new([(0, 0); Self::SLOTS]),
        }
    }
}

/// PORT: perf. Not in Go. `InferenceState::visited`, Go
/// `map[InferenceKey]InferencePriority`. Open addressing with linear probing
/// like `FlatMap`, but each slot keeps the generation that wrote it, and a
/// slot of another generation is empty. So `clear` (Go `clear(n.visited)`,
/// once per inference) starts a new generation and writes no slot. The
/// pooled maps keep the slots of their largest inference: on T3 server a
/// `FlatMap::clear` wrote 454 slots per inference for 5 keys on average.
/// The map is never iterated, so its layout cannot change any output.
pub struct InferenceVisitedMap {
    /// Empty until the first insert; else a power of two.
    slots: Box<[VisitedSlot]>,
    /// Keys of the current generation.
    used: usize,
    /// Never 0: new slots have generation 0, so they are empty.
    generation: u32,
}

#[derive(Clone, Copy, Default)]
struct VisitedSlot {
    key: InferenceKey,
    value: InferencePriority,
    generation: u32,
}

impl Default for InferenceVisitedMap {
    fn default() -> Self {
        Self {
            slots: Box::default(),
            used: 0,
            generation: 1,
        }
    }
}

impl InferenceVisitedMap {
    /// Slot count of the first allocation.
    const MIN_SLOTS: usize = 8;

    #[inline]
    #[must_use]
    pub fn get(&self, key: &InferenceKey) -> Option<InferencePriority> {
        if self.used == 0 {
            return None;
        }
        let mask = self.slots.len() - 1;
        let mut i = (key.flat_hash() as usize) & mask;
        loop {
            let slot = &self.slots[i];
            if slot.generation != self.generation {
                return None;
            }
            if slot.key == *key {
                return Some(slot.value);
            }
            i = (i + 1) & mask;
        }
    }

    /// Inserts or overwrites. The table grows before it is half full.
    #[inline]
    pub fn insert(&mut self, key: InferenceKey, value: InferencePriority) {
        let generation = self.generation;
        if !self.slots.is_empty() {
            let max_used = self.slots.len() / 2;
            let mask = self.slots.len() - 1;
            let mut i = (key.flat_hash() as usize) & mask;
            loop {
                let slot = &mut self.slots[i];
                if slot.generation != generation {
                    if self.used < max_used {
                        *slot = VisitedSlot {
                            key,
                            value,
                            generation,
                        };
                        self.used += 1;
                        return;
                    }
                    break;
                }
                if slot.key == key {
                    slot.value = value;
                    return;
                }
                i = (i + 1) & mask;
            }
        }
        // The key is absent and the table is empty or full to its load.
        self.grow();
        self.insert_absent(VisitedSlot {
            key,
            value,
            generation,
        });
        self.used += 1;
    }

    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.used
    }

    /// Removes all keys: the slots of the old generation become empty.
    #[inline]
    pub fn clear(&mut self) {
        if self.used == 0 {
            return;
        }
        self.used = 0;
        self.generation = self.generation.wrapping_add(1);
        if self.generation == 0 {
            // After 2^32 - 1 clears, old slots would match a generation again.
            self.slots.fill(VisitedSlot::default());
            self.generation = 1;
        }
    }

    /// Doubles the slot count and puts back the keys of this generation.
    #[cold]
    fn grow(&mut self) {
        let len = (self.slots.len() * 2).max(Self::MIN_SLOTS);
        let old = std::mem::replace(
            &mut self.slots,
            vec![VisitedSlot::default(); len].into_boxed_slice(),
        );
        for &slot in &*old {
            if slot.generation == self.generation {
                self.insert_absent(slot);
            }
        }
    }

    /// Writes a slot whose key is absent into the first empty slot of its
    /// probe run. The caller keeps `used` and makes sure an empty slot exists.
    #[inline]
    fn insert_absent(&mut self, slot: VisitedSlot) {
        let mask = self.slots.len() - 1;
        let mut i = (slot.key.flat_hash() as usize) & mask;
        while self.slots[i].generation == self.generation {
            i = (i + 1) & mask;
        }
        self.slots[i] = slot;
    }
}

/// PORT: perf. Not in Go. A `RecursionId` as one word, so the inference
/// stacks store and compare ids with plain 8-byte moves. 0 is `None`. A node
/// handle has nonzero low 32 bits, so it is its own key. A symbol or type
/// id goes in the high 32 bits with zero low bits: a symbol as its id, a
/// type as its id with bit 31 set. An id that does not fit (a node with
/// zero low bits, a nil symbol, or a symbol or type id of 2^31 or more) has
/// no key, and the entry is stored as an entry with unknown ids
/// (`inference_stack_ids`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecursionKey(u64);

impl RecursionKey {
    pub const NONE: Self = Self(0);
    const TYPE_BIT: u32 = 1 << 31;

    #[inline]
    #[must_use]
    pub fn new(id: Option<RecursionId>) -> Self {
        match id {
            Some(RecursionId::Node(n)) if n.0 as u32 != 0 => Self(n.0),
            Some(RecursionId::Symbol(s)) if s.0 != 0 && s.0 < Self::TYPE_BIT => {
                Self(u64::from(s.0) << 32)
            }
            Some(RecursionId::Type(t)) if t.0 < Self::TYPE_BIT => {
                Self(u64::from(t.0 | Self::TYPE_BIT) << 32)
            }
            _ => Self::NONE,
        }
    }
}

impl From<RecursionKey> for Option<RecursionId> {
    #[inline]
    fn from(key: RecursionKey) -> Self {
        let high = (key.0 >> 32) as u32;
        if key.0 as u32 != 0 {
            Some(RecursionId::Node(Node(key.0)))
        } else if high == 0 {
            None
        } else if high & RecursionKey::TYPE_BIT != 0 {
            Some(RecursionId::Type(TypeId(high & !RecursionKey::TYPE_BIT)))
        } else {
            Some(RecursionId::Symbol(SymbolId(high)))
        }
    }
}

impl FlatKey for RecursionKey {
    // The murmur3 finalizer: node keys differ in both halves and symbol and
    // type keys only in the high half, so both halves are mixed into the
    // low bits.
    #[inline]
    fn flat_hash(&self) -> u64 {
        let mut x = self.0;
        x ^= x >> 33;
        x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
        x ^ (x >> 33)
    }
}

/// `StackEntry::prev` of an entry with no earlier same-id entry.
const NO_PREV: u32 = u32::MAX;

/// `StackEntry::steps` of an entry whose ids are unknown.
const UNKNOWN_IDS: u32 = u32::MAX;

/// PORT: perf. Not in Go. The recursion identities of an inference stack
/// entry (`inference_stack_ids`).
pub enum StackIds {
    /// One id: the entry's Go `getRecursionIdentity`.
    One(RecursionKey),
    /// Several ids, pushed on the output list: an entry whose Go
    /// `getRecursionIdentityTarget` is an intersection.
    Many,
    /// Not known without the Go code (see `inference_stack_ids`).
    Unknown,
}

/// PORT: perf. Not in Go. Per entry of an `InferenceStack`. An entry with
/// one id: `id` is it, `prev` is the index of the next lower entry with the
/// same id (or `NO_PREV`), and `steps` counts the same-id entry pairs up to
/// this entry whose type id does not go down. Any other entry: `id` is
/// `RecursionKey::NONE`, and `prev` and `steps` are the start and the length
/// of its ids in `InferenceStack::set_ids`, or `NO_PREV` and `UNKNOWN_IDS`
/// when its ids are unknown.
// PERF: the three fields share one 16-byte element, so a push reads the id
// and the steps of `prev` from one cache line.
#[derive(Clone, Copy, Debug)]
struct StackEntry {
    id: RecursionKey,
    prev: u32,
    steps: u32,
}

/// PORT: perf. Not in Go. Go `sourceStack` or `targetStack` of
/// `InferenceState`, with the recursion ids of each entry and the data that
/// gives `is_deeply_nested_type` for the top entry in O(1) when every entry
/// has one id.
///
/// The Go scan counts the first entry with the probe's id, then each later
/// entry with that id whose type id is not lower than the one before it.
/// The count only grows. When the probe is the top entry, `1 + steps` of the
/// top entry is that count, and each push finds the entry before it through
/// `top`. `top[id]` is the index of the topmost entry with `id` whenever
/// `id` is on the stack. An index left from a popped entry fails the
/// `prev < idx && entries[prev].id == id` test, so keys of `top` are never
/// removed.
#[derive(Default)]
pub struct InferenceStack {
    /// The entry types, in their own list for the scan.
    pub types: Vec<TypeId>,
    entries: Vec<StackEntry>,
    top: FlatMap<RecursionKey, u32>,
    /// Entries whose id is `RecursionKey::NONE` (several or unknown ids).
    none: u32,
    /// The ids of the entries with several ids, in entry order.
    pub set_ids: Vec<RecursionKey>,
}

// PERF: `inline(always)` on push and pop, because `#[inline]` left them out
// of line.
impl InferenceStack {
    /// Pushes `t` with the ids that `inference_stack_ids` gave for it.
    /// `first` is the length of `set_ids` before that call.
    #[inline(always)]
    pub fn push_ids(&mut self, t: TypeId, ids: StackIds, first: usize) {
        match ids {
            StackIds::One(id) => self.push(t, id),
            StackIds::Many => {
                self.none += 1;
                self.types.push(t);
                self.entries.push(StackEntry {
                    id: RecursionKey::NONE,
                    prev: first as u32,
                    steps: (self.set_ids.len() - first) as u32,
                });
            }
            StackIds::Unknown => {
                self.set_ids.truncate(first);
                self.push(t, RecursionKey::NONE);
            }
        }
    }

    /// Pushes `t` with one id, or with unknown ids when `id` is
    /// `RecursionKey::NONE`.
    #[inline(always)]
    pub fn push(&mut self, t: TypeId, id: RecursionKey) {
        let idx = self.types.len() as u32;
        let mut entry = StackEntry {
            id,
            prev: NO_PREV,
            steps: 0,
        };
        if id == RecursionKey::NONE {
            self.none += 1;
            entry.steps = UNKNOWN_IDS;
        } else if let Some(prev) = self.top.insert(id, idx)
            && prev < idx
        {
            let prev_entry = self.entries[prev as usize];
            if prev_entry.id == id {
                entry.prev = prev;
                entry.steps = prev_entry.steps + u32::from(t >= self.types[prev as usize]);
            }
        }
        self.types.push(t);
        self.entries.push(entry);
    }

    #[inline(always)]
    pub fn pop(&mut self) {
        self.types.pop();
        let entry = self.entries.pop().unwrap();
        if entry.id == RecursionKey::NONE {
            self.none -= 1;
            if entry.steps != UNKNOWN_IDS {
                self.set_ids.truncate(entry.prev as usize);
            }
        } else if entry.prev != NO_PREV {
            self.top.insert(entry.id, entry.prev);
        }
    }

    /// Whether the entry at `i` matches the Go `identity` (as `key`, which is
    /// `NONE` when the identity has no key), when that needs no Go code:
    /// `None` for an entry with unknown ids.
    #[inline]
    fn entry_matches(&self, i: usize, key: RecursionKey) -> Option<bool> {
        let entry = self.entries[i];
        if entry.id != RecursionKey::NONE {
            return Some(entry.id == key);
        }
        if entry.steps == UNKNOWN_IDS {
            return None;
        }
        let ids = &self.set_ids[entry.prev as usize..(entry.prev + entry.steps) as usize];
        Some(key != RecursionKey::NONE && ids.contains(&key))
    }

    /// The Go deeply nested answer for the top entry as the probe, when it
    /// needs no scan: every entry has one id.
    #[inline]
    #[must_use]
    pub fn top_deeply_nested(&self, max_depth: i32) -> Option<bool> {
        let top = self.entries.last()?;
        if top.id == RecursionKey::NONE || self.none != 0 {
            return None;
        }
        let steps = top.steps;
        let max_depth = i64::from(max_depth);
        Some(self.types.len() as i64 >= max_depth && 1 + i64::from(steps) >= max_depth)
    }

    /// Empties the stack and keeps the allocations. `top` keeps its stale
    /// indexes (they fail the validity test), but a large `top` is dropped
    /// so ids of earlier root inferences do not fill it.
    pub fn clear(&mut self) {
        self.types.clear();
        self.entries.clear();
        self.set_ids.clear();
        self.none = 0;
        if self.top.len() > 1024 {
            self.top = FlatMap::default();
        }
    }
}

// Go: checker/inference.go:19 InferenceState
// PORT: Go `inferences []*InferenceInfo` is the inference list of an inference
// context, so it is the `InferenceContextId` that owns the list (nil when the
// state is in the free pool). Callers that pass a fresh list in Go push a
// scratch context first. Go nil `visited` map is an empty map: a lookup
// misses in both.
#[derive(Default)]
pub struct InferenceState {
    pub inferences: InferenceContextId,
    pub original_source: TypeId,
    pub original_target: TypeId,
    pub priority: InferencePriority,
    pub inference_priority: InferencePriority,
    pub contravariant: bool,
    pub bivariant: bool,
    pub expanding_flags: ExpandingFlags,
    pub propagation_type: TypeId,
    pub visited: InferenceVisitedMap,
    // PORT: perf. Go `sourceStack` and `targetStack` with the recursion id
    // of each entry (see `InferenceStack`).
    pub source_stack: InferenceStack,
    pub target_stack: InferenceStack,
    // PORT: perf. Not in Go. `types_definitely_unrelated` of the source and
    // target pairs of `infer_from_object_types` in this inference (see
    // there), made at the first use. `generation` counts the inferences on
    // this pooled state. An empty slot holds pair 0, which no real pair is.
    pub definitely_unrelated: Option<DefinitelyUnrelatedCache>,
    pub generation: u64,
    pub next: Option<Rc<RefCell<InferenceState>>>,
}

impl<'a> Checker<'a> {
    // Go: checker/inference.go:35 getInferenceState
    pub fn get_inference_state(&mut self) -> Rc<RefCell<InferenceState>> {
        match self.freeinference_state.take() {
            // PERF: the pool link moves to the pool head, without a clone.
            Some(n) => {
                self.freeinference_state = n.borrow_mut().next.take();
                n
            }
            None => Rc::new(RefCell::new(InferenceState::default())),
        }
    }

    // Go: checker/inference.go:44 putInferenceState
    // PERF: the fields are reset in place, so the buffers stay where they
    // are and no old value is dropped. The pattern lists every field, so a
    // new field must be reset here too.
    pub fn put_inference_state(&mut self, n: Rc<RefCell<InferenceState>>) {
        {
            let mut guard = n.borrow_mut();
            let InferenceState {
                inferences,
                original_source,
                original_target,
                priority,
                inference_priority,
                contravariant,
                bivariant,
                expanding_flags,
                propagation_type,
                visited,
                source_stack,
                target_stack,
                definitely_unrelated: _,
                generation,
                next,
            } = &mut *guard;
            // Go `clear(n.visited)`. It writes no slot (see
            // `InferenceVisitedMap`).
            visited.clear();
            source_stack.clear();
            target_stack.clear();
            // The cache slots of this inference are stale from here on.
            *generation += 1;
            // PORT: Go `inferences: n.inferences[:0]` keeps only the slice
            // capacity; the context id has none, so it becomes nil.
            *inferences = InferenceContextId::NIL;
            *original_source = TypeId::default();
            *original_target = TypeId::default();
            *priority = InferencePriority::default();
            *inference_priority = InferencePriority::default();
            *contravariant = false;
            *bivariant = false;
            *expanding_flags = ExpandingFlags::default();
            *propagation_type = TypeId::default();
            *next = self.freeinference_state.take();
        }
        self.freeinference_state = Some(n);
    }

    // PORT: perf. Go `isDeeplyNestedType(t, stack, maxDepth)` where `t` is
    // the entry just pushed on `stack`. When every entry has one id, the Go
    // scan only compares ids, so the answer comes from `InferenceStack`
    // with no scan (debug builds also scan and compare). Else the scan
    // compares the known ids and runs the Go code for the probe and the
    // entries with unknown ids, so `get_recursion_identity_target` runs for
    // the same types in Go order.
    // Go: checker/relater.go:766 isDeeplyNestedType
    #[inline]
    pub(super) fn is_deeply_nested_inference_top(
        &mut self,
        stack: &InferenceStack,
        max_depth: i32,
    ) -> bool {
        let fast = stack.top_deeply_nested(max_depth);
        if let Some(nested) = fast
            && !cfg!(debug_assertions)
        {
            return nested;
        }
        let nested = if (stack.types.len() as i32) < max_depth {
            false
        } else {
            let top = *stack.entries.last().unwrap();
            if top.id != RecursionKey::NONE {
                self.inference_stack_scan(stack, top.id, max_depth)
            } else if top.steps != UNKNOWN_IDS {
                // Go `isDeeplyNestedType` on each intersection member in
                // turn, here on their ids.
                (top.prev..top.prev + top.steps)
                    .any(|i| self.inference_stack_scan(stack, stack.set_ids[i as usize], max_depth))
            } else {
                self.is_deeply_nested_inference_type(*stack.types.last().unwrap(), stack, max_depth)
            }
        };
        debug_assert!(fast.is_none_or(|fast| fast == nested));
        nested
    }

    // PORT: perf. Go `isDeeplyNestedType(t, stack, maxDepth)` on an
    // inference stack of at least `max_depth` entries, for a probe whose ids
    // are unknown: the Go code.
    // Go: checker/relater.go:766 isDeeplyNestedType
    fn is_deeply_nested_inference_type(
        &mut self,
        t: TypeId,
        stack: &InferenceStack,
        max_depth: i32,
    ) -> bool {
        let target = self.get_recursion_identity_target(t);
        if self.ty(target).flags.intersects(TypeFlags::INTERSECTION) {
            for i in 0..self.ty(target).types().len() {
                let t = self.type_at(target, i);
                if self.is_deeply_nested_inference_type(t, stack, max_depth) {
                    return true;
                }
            }
            return false;
        }
        let identity = self.get_recursion_identity_from_target(target);
        let key = RecursionKey::new(Some(identity));
        self.inference_stack_scan_id(stack, identity, key, max_depth)
    }

    // PORT: perf. The scan of Go `isDeeplyNestedType` for an identity that
    // has a key.
    fn inference_stack_scan(
        &mut self,
        stack: &InferenceStack,
        key: RecursionKey,
        max_depth: i32,
    ) -> bool {
        let identity = Option::<RecursionId>::from(key).unwrap();
        self.inference_stack_scan_id(stack, identity, key, max_depth)
    }

    // PORT: perf. The scan of Go `isDeeplyNestedType` for `identity` (as
    // `key`, `NONE` when it has none): known ids are compared, and an entry
    // with unknown ids runs Go `hasMatchingRecursionIdentity`.
    // Go: checker/relater.go:766 isDeeplyNestedType
    fn inference_stack_scan_id(
        &mut self,
        stack: &InferenceStack,
        identity: RecursionId,
        key: RecursionKey,
        max_depth: i32,
    ) -> bool {
        let mut count: i32 = 0;
        let mut last_type_id = TypeId(0);
        for (i, &t) in stack.types.iter().enumerate() {
            let matching = match stack.entry_matches(i, key) {
                Some(matching) => matching,
                None => self.has_matching_recursion_identity(t, identity),
            };
            if matching {
                // We only count occurrences with a higher type id than the previous occurrence, since higher
                // type ids are an indicator of newer instantiations caused by recursion.
                if t >= last_type_id {
                    count += 1;
                    if count >= max_depth {
                        return true;
                    }
                }
                last_type_id = t;
            }
        }
        false
    }

    // PORT: perf. Not in Go. The recursion ids of an inference stack entry
    // `t`, for the deeply nested checks of `invoke_once`. Go reads them with
    // `getRecursionIdentityTarget` and `getRecursionIdentityFromTarget` (in
    // `hasMatchingRecursionIdentity`, and in `isDeeplyNestedType` when `t`
    // is the probe), and the ids here are the same when those calls only
    // read: each instantiated mapped type on the way has its modifiers type
    // already, so the Go call makes no type. `One` is the id of a target
    // that is not an intersection. `Many` pushes on `out`, in Go order, the
    // ids of the members of a target that is an intersection (the Go code
    // matches an identity against any of them). `Unknown` (`out` as it was
    // or longer; `push_ids` cuts it) when a mapped type on the way has no
    // modifiers type yet or an id has no `RecursionKey`: the scan then runs
    // the Go code for the entry, so the modifiers type is made at the same
    // point as in Go. Type data does not change after the type is made, and
    // a modifiers type does not change once it is set, so the ids stay
    // valid while the entry is on the stack.
    #[inline]
    pub fn inference_stack_ids(&self, t: TypeId, out: &mut Vec<RecursionKey>) -> StackIds {
        let ty = self.ty(t);
        if !ty.object_flags.contains(ObjectFlags::INSTANTIATED_MAPPED)
            && !ty
                .flags
                .intersects(TypeFlags::INTERSECTION | TypeFlags::INDEXED_ACCESS)
        {
            // `t` is its own recursion identity target.
            let key = RecursionKey::new(Some(self.get_recursion_identity_from_target(t)));
            return if key == RecursionKey::NONE {
                StackIds::Unknown
            } else {
                StackIds::One(key)
            };
        }
        let first = out.len();
        if !self.push_recursion_identities(t, out) {
            return StackIds::Unknown;
        }
        if out.len() == first + 1 {
            return StackIds::One(out.pop().unwrap());
        }
        StackIds::Many
    }

    // PORT: perf. Not in Go. `inference_stack_ids` for any type: pushes the
    // ids that Go `hasMatchingRecursionIdentity(t, identity)` compares
    // `identity` with, in Go order. False when they are unknown.
    // Go: checker/relater.go:797 hasMatchingRecursionIdentity
    // Go: checker/relater.go:820 getRecursionIdentityTarget
    fn push_recursion_identities(&self, t: TypeId, out: &mut Vec<RecursionKey>) -> bool {
        let mut target = t;
        loop {
            let ty = self.ty(target);
            if ty.flags.intersects(TypeFlags::INDEXED_ACCESS) {
                target = ty.as_indexed_access_type().object_type;
                continue;
            }
            if ty.object_flags.contains(ObjectFlags::INSTANTIATED_MAPPED) {
                let modifiers = ty.as_mapped_type().modifiers_type;
                if modifiers.is_nil() {
                    return false;
                }
                let m = self.ty(modifiers);
                if m.symbol.is_some()
                    || m.flags.intersects(TypeFlags::INTERSECTION)
                        && m.types().iter().any(|&t| self.ty(t).symbol.is_some())
                {
                    target = modifiers;
                    continue;
                }
            } else if ty.flags.intersects(TypeFlags::INTERSECTION) {
                return ty
                    .types()
                    .iter()
                    .all(|&t| self.push_recursion_identities(t, out));
            }
            break;
        }
        let key = RecursionKey::new(Some(self.get_recursion_identity_from_target(target)));
        if key == RecursionKey::NONE {
            return false;
        }
        out.push(key);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The candidate lists of an `InferenceInfo` against two plain lists:
    /// the inline first candidate keeps the order of both lists. The clear
    /// comes before any candidate, after the inline one only, after the
    /// box is made, or not at all.
    #[test]
    fn inference_info_candidates_match_lists() {
        for (pattern, clear_at) in (0u32..64).flat_map(|p| [0, 1, 2, 4, 6].map(|c| (p, c))) {
            let mut info = InferenceInfo::default();
            let (mut co, mut contra) = (Vec::new(), Vec::new());
            for i in 0..6u32 {
                if i == clear_at {
                    info.clear_candidates();
                    co.clear();
                    contra.clear();
                }
                let t = TypeId(100 + i);
                if pattern >> i & 1 != 0 {
                    info.push_candidate(t, true);
                    contra.push(t);
                } else {
                    info.push_candidate(t, false);
                    co.push(t);
                }
                assert_eq!(info.candidates(), &co[..]);
                assert_eq!(info.contra_candidates(), &contra[..]);
                let copy = clone_inference_info(&info);
                assert_eq!(copy.candidates(), &co[..]);
                assert_eq!(copy.contra_candidates(), &contra[..]);
            }
        }
    }

    /// The visited map against a `HashMap` over many clears, with growth and a
    /// generation wrap: a clear must hide every key of the earlier inference.
    #[test]
    fn inference_visited_map_matches_hash_map() {
        let key = |n: u32| InferenceKey {
            source: TypeId(n % 37),
            target: TypeId(n % 11),
            priority: InferencePriority((n % 3) as i32),
            contravariant: n % 2 == 0,
            bivariant: n % 5 == 0,
        };
        let mut map = InferenceVisitedMap::default();
        let mut std_map = std::collections::HashMap::new();
        let mut rng: u32 = 0x9e37_79b9;
        for round in 0..300u32 {
            if round == 200 {
                map.generation = u32::MAX;
            }
            for _ in 0..(round % 50) {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                let k = key(rng % 4000);
                let v = InferencePriority((rng >> 20) as i32);
                assert_eq!(map.get(&k), std_map.get(&k).copied());
                map.insert(k, v);
                std_map.insert(k, v);
                assert_eq!(map.len(), std_map.len());
            }
            for n in 0..4000 {
                assert_eq!(map.get(&key(n)), std_map.get(&key(n)).copied());
            }
            map.clear();
            std_map.clear();
            assert_eq!(map.len(), 0);
            assert_ne!(map.generation, 0);
        }
    }

    /// The clear that wraps the generation to 0 must empty the old slots:
    /// a slot of generation 1 would read as a key of the new generation 1.
    /// The insert at the last generation can take the slot of one of the
    /// three old keys, not of all of them.
    #[test]
    fn inference_visited_map_wrap_empties_old_slots() {
        let key = |n: u32| InferenceKey {
            source: TypeId(n),
            target: TypeId(n),
            priority: InferencePriority(0),
            contravariant: false,
            bivariant: false,
        };
        let mut map = InferenceVisitedMap::default();
        for n in 1..=3 {
            map.insert(key(n), InferencePriority(1));
        }
        map.clear();
        map.generation = u32::MAX;
        map.insert(key(4), InferencePriority(2));
        map.clear();
        assert_eq!(map.generation, 1);
        for n in 1..=4 {
            assert_eq!(map.get(&key(n)), None, "{n}");
        }
        map.insert(key(5), InferencePriority(3));
        assert_eq!(map.len(), 1);
        for n in 1..=4 {
            assert_eq!(map.get(&key(n)), None, "{n}");
        }
        assert_eq!(map.get(&key(5)), Some(InferencePriority(3)));
    }

    #[test]
    fn recursion_key_round_trip() {
        let ids = [
            RecursionId::Node(Node(1)),
            RecursionId::Node(Node((7 << 32) | 3)),
            RecursionId::Node(Node((0xffff_fffe << 32) | 0xffff_ffff)),
            RecursionId::Symbol(SymbolId(1)),
            RecursionId::Symbol(SymbolId(0x7fff_ffff)),
            RecursionId::Type(TypeId(0)),
            RecursionId::Type(TypeId(1)),
            RecursionId::Type(TypeId(0x7fff_ffff)),
        ];
        for (i, &a) in ids.iter().enumerate() {
            let key = RecursionKey::new(Some(a));
            assert_ne!(key, RecursionKey::NONE);
            assert_eq!(Option::<RecursionId>::from(key), Some(a));
            for &b in &ids[i + 1..] {
                assert_ne!(key, RecursionKey::new(Some(b)));
            }
        }
        for id in [
            None,
            Some(RecursionId::Node(Node(5 << 32))),
            Some(RecursionId::Symbol(SymbolId(0))),
            Some(RecursionId::Symbol(SymbolId(0x8000_0000))),
            Some(RecursionId::Type(TypeId(0x8000_0000))),
        ] {
            assert_eq!(RecursionKey::new(id), RecursionKey::NONE);
        }
    }

    /// The Go scan of `isDeeplyNestedType` with the top entry as the probe,
    /// comparing stored ids.
    fn scan(stack: &InferenceStack, max_depth: i32) -> bool {
        if (stack.types.len() as i32) < max_depth {
            return false;
        }
        let probe = stack.entries.last().unwrap().id;
        let mut count = 0;
        let mut last = TypeId(0);
        for (&t, entry) in stack.types.iter().zip(&stack.entries) {
            if entry.id == probe {
                if t >= last {
                    count += 1;
                    if count >= max_depth {
                        return true;
                    }
                }
                last = t;
            }
        }
        false
    }

    #[test]
    fn stack_answer_matches_scan() {
        let keys = [
            RecursionKey::NONE,
            RecursionKey::new(Some(RecursionId::Node(Node((1 << 32) | 9)))),
            RecursionKey::new(Some(RecursionId::Symbol(SymbolId(9)))),
            RecursionKey::new(Some(RecursionId::Type(TypeId(9)))),
            RecursionKey::new(Some(RecursionId::Type(TypeId(10)))),
        ];
        let mut stack = InferenceStack::default();
        let mut rng: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut fast_answers = 0;
        for _ in 0..200_000 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let r = rng >> 16;
            match r % 100 {
                0 => stack.clear(),
                1..=54 if stack.types.len() < 30 => {
                    // NONE entries are rare, so most stacks have none.
                    let key = if r % 1000 < 20 {
                        keys[0]
                    } else {
                        keys[1 + (r / 100 % 4) as usize]
                    };
                    stack.push(TypeId((r / 1000 % 6) as u32 + 1), key);
                    let has_none = stack.entries.iter().any(|e| e.id == RecursionKey::NONE);
                    for max_depth in 1..=4 {
                        let fast = stack.top_deeply_nested(max_depth);
                        if has_none {
                            assert_eq!(fast, None);
                        } else {
                            assert_eq!(fast, Some(scan(&stack, max_depth)));
                            fast_answers += 1;
                        }
                    }
                }
                _ if !stack.types.is_empty() => stack.pop(),
                _ => {}
            }
        }
        assert!(fast_answers > 1000);
    }

    #[test]
    fn definitely_unrelated_cache_keeps_answers_of_one_generation() {
        let mut cache = DefinitelyUnrelatedCache::default();
        assert_eq!(cache.get(0, 0), Some(false));
        let pair = (5 << 32) | 7;
        assert_eq!(cache.get(pair, 3), None);
        cache.put(pair, 3, true);
        assert_eq!(cache.get(pair, 3), Some(true));
        assert_eq!(cache.get(pair, 4), None);
        assert_eq!(cache.get((7 << 32) | 5, 3), None);
        cache.put(pair, 4, false);
        assert_eq!(cache.get(pair, 4), Some(false));
        assert_eq!(cache.get(pair, 3), None);
    }

    #[test]
    fn stack_entries_with_several_or_unknown_ids() {
        let a = RecursionKey::new(Some(RecursionId::Symbol(SymbolId(1))));
        let b = RecursionKey::new(Some(RecursionId::Symbol(SymbolId(2))));
        let c = RecursionKey::new(Some(RecursionId::Type(TypeId(3))));
        let mut stack = InferenceStack::default();
        stack.push_ids(TypeId(1), StackIds::One(a), 0);
        stack.set_ids.extend([a, b]);
        stack.push_ids(TypeId(2), StackIds::Many, 0);
        // An unknown entry drops the ids that its walk pushed.
        stack.set_ids.push(c);
        stack.push_ids(TypeId(3), StackIds::Unknown, 2);
        assert_eq!(stack.set_ids, [a, b]);
        assert_eq!(stack.top_deeply_nested(1), None);
        assert_eq!(stack.entry_matches(0, a), Some(true));
        assert_eq!(stack.entry_matches(0, b), Some(false));
        assert_eq!(stack.entry_matches(1, b), Some(true));
        assert_eq!(stack.entry_matches(1, c), Some(false));
        assert_eq!(stack.entry_matches(1, RecursionKey::NONE), Some(false));
        assert_eq!(stack.entry_matches(2, a), None);
        stack.pop();
        stack.pop();
        assert!(stack.set_ids.is_empty());
        stack.push_ids(TypeId(4), StackIds::One(a), 0);
        assert_eq!(stack.top_deeply_nested(2), Some(true));
    }
}
