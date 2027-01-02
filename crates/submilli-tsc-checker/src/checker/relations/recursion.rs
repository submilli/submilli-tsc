//! Deeply nested types and recursion identities, which end recursive relations.

use crate::checker::work::MEMBER_STEPS;
use crate::prelude::*;
use smallvec::SmallVec;

/// The types that [`Checker::get_recursion_identity_target`] goes through before
/// it looks for a kept answer: nearly every walk is shorter.
const NEAR_TARGET: usize = 8;

/// The identities of an intersection that are gone through again each time.
const FEW_IDENTITIES: usize = 16;

impl<'a> Checker<'a> {
    // Go: checker/relater.go:766 isDeeplyNestedType
    // Return true if the given type is deeply nested. We consider this to be the case when the given stack contains
    // maxDepth or more occurrences of types with the same recursion identity as the given type. The recursion identity
    // provides a shared identity for type instantiations that repeat in some (possibly infinite) pattern. For example,
    // in `type Deep<T> = { next: Deep<Deep<T>> }`, repeatedly referencing the `next` property leads to an infinite
    // sequence of ever deeper instantiations with the same recursion identity (in this case the symbol associated with
    // the object type literal).
    // A homomorphic mapped type is considered deeply nested if its target type is deeply nested, and an intersection is
    // considered deeply nested if any constituent of the intersection is deeply nested.
    // It is possible, though highly unlikely, for the deeply nested check to be true in a situation where a chain of
    // instantiations is not infinitely expanding. Effectively, we will generate a false positive when two types are
    // structurally equal to at least maxDepth levels, but unequal at some level beyond that.
    pub fn is_deeply_nested_type(&mut self, t: TypeId, stack: &[TypeId], max_depth: i32) -> bool {
        stack.len() as i32 >= max_depth
            && self.some_recursion_identity(t, &mut |checker, identity| {
                let mut count: i32 = 0;
                let mut last_type_id = TypeId(0);
                for &t in stack {
                    if checker.has_matching_recursion_identity(t, identity) {
                        // We only count occurrences with a higher type id than the previous occurrence, since higher
                        // type ids are an indicator of newer instantiations caused by recursion.
                        let id = t;
                        if id >= last_type_id {
                            count += 1;
                            if count >= max_depth {
                                return true;
                            }
                        }
                        last_type_id = id;
                    }
                }
                false
            })
    }

    // PORT: perf. The recursion id kept for each entry of the relater stacks
    // (`is_deeply_nested_relater_type`; the inference stacks keep
    // `inference_stack_ids`), as one word. `RecursionKey::NONE` marks an
    // entry that still needs `has_matching_recursion_identity`: an
    // instantiated mapped type (its mapped target can make types), an indexed
    // access (its object type can be a mapped type) or an intersection (its
    // parts can be mapped types). Any other type is its own
    // `get_recursion_identity_target`, so that function is
    // `get_recursion_identity_from_target(t) == identity`, which reads only
    // type data that is fixed at type creation. An id that has no key
    // (`RecursionKey::new`) also gives `NONE`, and its entry runs the Go call.
    #[inline]
    pub fn stack_recursion_key(&self, t: TypeId) -> RecursionKey {
        let ty = self.ty(t);
        if ty.object_flags.contains(ObjectFlags::INSTANTIATED_MAPPED)
            || ty
                .flags
                .intersects(TypeFlags::INTERSECTION | TypeFlags::INDEXED_ACCESS)
        {
            return RecursionKey::NONE;
        }
        RecursionKey::new(Some(self.get_recursion_identity_from_target(t)))
    }

    // PORT: perf. `is_deeply_nested_type` for the relater stacks, which keep
    // recursion keys (`is_deeply_nested_relater_type`). `ids[i]` is
    // `stack_recursion_key(stack[i])`. An entry with a key is compared
    // directly: keys are equal only when their ids are equal. `probe_key` is
    // `stack_recursion_key(t)` when the caller has it, else
    // `RecursionKey::NONE`. A probe with a key is its own recursion identity
    // target and not an intersection, so the Go code would only compute the
    // id that the key holds. The other probes and the `NONE` entries run the
    // Go code, so `get_recursion_identity_target` runs for the same types in
    // Go order.
    // Go: checker/relater.go:766 isDeeplyNestedType
    pub fn is_deeply_nested_type_with_ids(
        &mut self,
        t: TypeId,
        probe_key: RecursionKey,
        stack: &[TypeId],
        ids: &[RecursionKey],
        max_depth: i32,
    ) -> bool {
        debug_assert_eq!(stack.len(), ids.len());
        debug_assert!(probe_key == RecursionKey::NONE || probe_key == self.stack_recursion_key(t));
        if (stack.len() as i32) < max_depth {
            return false;
        }
        if probe_key != RecursionKey::NONE {
            let identity: Option<RecursionId> = probe_key.into();
            let identity = identity.unwrap_or_default();
            return self.is_nested_by_ids((identity, probe_key), stack, ids, max_depth);
        }
        self.some_recursion_identity(t, &mut |checker, identity| {
            // `NONE` when the identity has no key. Then no entry key
            // matches it, and only the `NONE` entries can.
            let key = RecursionKey::new(Some(identity));
            checker.is_nested_by_ids((identity, key), stack, ids, max_depth)
        })
    }

    /// `is_deeply_nested_type_with_ids` of one identity and its key.
    fn is_nested_by_ids(
        &mut self,
        (identity, key): (RecursionId, RecursionKey),
        stack: &[TypeId],
        ids: &[RecursionKey],
        max_depth: i32,
    ) -> bool {
        let mut count: i32 = 0;
        let mut last_type_id = TypeId(0);
        for (&t, &entry_key) in stack.iter().zip(ids) {
            let matching = if entry_key != RecursionKey::NONE {
                entry_key == key
            } else {
                self.has_matching_recursion_identity(t, identity)
            };
            if matching {
                // We only count occurrences with a higher type id than the previous occurrence, since higher
                // type ids are an indicator of newer instantiations caused by recursion.
                let id = t;
                if id >= last_type_id {
                    count += 1;
                    if count >= max_depth {
                        return true;
                    }
                }
                last_type_id = id;
            }
        }
        false
    }

    // PORT: perf. `is_deeply_nested_type` for the relater stacks. `ids`
    // holds `stack_recursion_key` for a prefix of `stack`. It is filled up to
    // the full stack only when the check reaches the scan, and the caller
    // truncates it when the stack pops. The keys read only type data fixed
    // at type creation, so a late fill gives the same keys. The length test
    // is inline at the call sites (`structured.rs`), where it ends most calls;
    // the fill and the scan are out of line
    // (`is_deeply_nested_relater_scan`).
    // Go: checker/relater.go:766 isDeeplyNestedType
    #[inline(always)]
    pub fn is_deeply_nested_relater_type(
        &mut self,
        t: TypeId,
        stack: &[TypeId],
        ids: &mut Vec<RecursionKey>,
        max_depth: i32,
    ) -> bool {
        (stack.len() as i32) >= max_depth
            && self.is_deeply_nested_relater_scan(t, stack, ids, max_depth)
    }

    // PORT: perf. The part of `is_deeply_nested_relater_type` after the
    // length test: fill `ids` to the full stack, then scan.
    #[inline(never)]
    fn is_deeply_nested_relater_scan(
        &mut self,
        t: TypeId,
        stack: &[TypeId],
        ids: &mut Vec<RecursionKey>,
        max_depth: i32,
    ) -> bool {
        debug_assert!(ids.len() <= stack.len());
        for &s in &stack[ids.len()..] {
            ids.push(self.stack_recursion_key(s));
        }
        // The probe is usually the entry just pushed, whose key is known.
        let probe_key = match (stack.last(), ids.last()) {
            (Some(&top), Some(&key)) if top == t => key,
            _ => self.stack_recursion_key(t),
        };
        self.is_deeply_nested_type_with_ids(t, probe_key, stack, ids, max_depth)
    }

    /// The members of `t` where it is an intersection: the list as it is, which
    /// reads the type once for them all.
    #[inline]
    fn parts_of_intersection(&self, t: TypeId) -> Option<SharedList<TypeId>> {
        let ty = self.ty(t);
        ty.flags
            .intersects(TypeFlags::INTERSECTION)
            .then(|| ty.types_list())
    }

    // Go: checker/relater.go:797 hasMatchingRecursionIdentity
    // PORT: Go package functions `hasMatchingRecursionIdentity`,
    // `getRecursionIdentity` and `getRecursionIdentityTarget` reach the
    // checker through `t.checker`, so they are Checker methods here.
    // PORT: the identities of an intersection that held none of those asked
    // about are kept, as each is asked about for every type of a stack (D-2113).
    pub fn has_matching_recursion_identity(&mut self, t: TypeId, identity: RecursionId) -> bool {
        if let Some(known) = self.recursion_identities.get(&t) {
            return known.contains(&identity);
        }
        let mut met: SmallVec<[RecursionId; FEW_IDENTITIES]> = SmallVec::new();
        let is_found = self.some_recursion_identity(t, &mut |_, found| {
            met.push(found);
            found == identity
        });
        if !is_found && met.len() > FEW_IDENTITIES && !self.out_of_work() {
            let all: FxHashSet<RecursionId> = met.into_iter().collect();
            self.spend_memory(all.len().saturating_mul(size_of::<RecursionId>()));
            self.recursion_identities.insert(t, all);
        }
        is_found
    }

    /// Whether `test` holds of a recursion identity of `t`: its own, or of an
    /// intersection those of its members, in order.
    // PORT: Go recurses on each member. Members that are intersections of the
    // same ones, as mapped types over each other have them, are gone through
    // once: `test` gave false of theirs (D-2113).
    fn some_recursion_identity(
        &mut self,
        t: TypeId,
        test: &mut dyn FnMut(&mut Self, RecursionId) -> bool,
    ) -> bool {
        let root = self.get_recursion_identity_target(t);
        let Some(parts) = self.parts_of_intersection(root) else {
            let identity = self.get_recursion_identity_from_target(root);
            return test(self, identity);
        };
        let mut pending: SmallVec<[TypeId; 8]> = parts.iter().rev().copied().collect();
        let mut walked: FxHashSet<TypeId> = FxHashSet::default();
        while let Some(part) = pending.pop() {
            // PORT: the program is out of work (`checker::work`, D-2112).
            if self.out_of_work() {
                return false;
            }
            let target = self.get_recursion_identity_target(part);
            if let Some(parts) = self.parts_of_intersection(target) {
                if target != root && walked.insert(target) {
                    pending.extend(parts.iter().rev().copied());
                }
            } else {
                let identity = self.get_recursion_identity_from_target(target);
                if test(self, identity) {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/relater.go:810 getRecursionIdentity
    pub fn get_recursion_identity(&mut self, t: TypeId) -> RecursionId {
        let target = self.get_recursion_identity_target(t);
        self.get_recursion_identity_from_target(target)
    }

    // Go: checker/relater.go:820 getRecursionIdentityTarget
    // Get the recursion identity target type from a type. Recursively (a) obtain the target object type of an
    // indexed access (i.e. the T in T[K]), and (b) unwrap nested homomorphic mapped types and return the deepest
    // target type that has a symbol. The unwrapping better preserves unique type identities for mapped types applied
    // to explicitly written object literals. For example in `Mapped<{ x: Mapped<{ x: Mapped<{ x: string }>}>}>`,
    // each of the mapped type applications will have a unique recursion identity (that of their target object type
    // literal) and thus avoid appearing deeply nested.
    // PORT: Go recurses on the object type or the modifiers type, each of which
    // never changes once it is known: here the walk is a loop, and a long one
    // keeps where it ends (D-2113).
    pub fn get_recursion_identity_target(&mut self, t: TypeId) -> TypeId {
        let mut at = t;
        for _ in 0..NEAR_TARGET {
            match self.next_recursion_identity_target(at) {
                Some(next) => at = next,
                None => return at,
            }
        }
        let far = at;
        if let Some(&target) = self.recursion_identity_targets.get(&far) {
            return target;
        }
        // (A mapped type over its own keys leads back to itself: the program's
        // work ends the walk, `checker::work`, D-2112.)
        while !self.out_of_work() {
            match self.next_recursion_identity_target(at) {
                Some(next) => at = next,
                None => {
                    self.recursion_identity_targets.insert(far, at);
                    break;
                }
            }
        }
        at
    }

    /// The type that the recursion identity of `t` is that of, where it is not
    /// `t`'s own.
    fn next_recursion_identity_target(&mut self, t: TypeId) -> Option<TypeId> {
        // PORT: each of a long chain stands apart (`checker::work`, D-2112).
        self.spend(MEMBER_STEPS);
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::INDEXED_ACCESS) {
            return Some(ty.as_indexed_access_type().object_type);
        }
        if !ty.object_flags.contains(ObjectFlags::INSTANTIATED_MAPPED) {
            return None;
        }
        let known = ty.as_mapped_type().modifiers_type;
        let target = if known.is_some() {
            known
        } else {
            self.get_modifiers_type_from_mapped_type(t)
        };
        (target.is_some()
            && (self.ty(target).symbol.is_some()
                || self
                    .parts_of_intersection(target)
                    .is_some_and(|parts| parts.iter().any(|&t| self.ty(t).symbol.is_some()))))
        .then_some(target)
    }

    // Go: checker/relater.go:840 getRecursionIdentityFromTarget
    // The recursion identity of a type is an object identity that is shared among multiple instantiations of the type.
    // We track recursion identities in order to identify deeply nested and possibly infinite type instantiations with
    // the same origin. For example, when type parameters are in scope in an object type such as { x: T }, all
    // instantiations of that type have the same recursion identity. The default recursion identity is the object
    // identity of the type, meaning that every type is unique. Generally, types with constituents that could circularly
    // reference the type have a recursion identity that differs from the object identity.
    pub fn get_recursion_identity_from_target(&self, t: TypeId) -> RecursionId {
        let ty = self.ty(t);
        let (flags, object_flags, symbol) = (ty.flags, ty.object_flags, ty.symbol);
        // Object and array literals are known not to contain recursive references and don't need a recursion identity.
        if flags.intersects(TypeFlags::OBJECT)
            && !object_flags.intersects(ObjectFlags::OBJECT_LITERAL | ObjectFlags::ARRAY_LITERAL)
        {
            if object_flags.intersects(ObjectFlags::REFERENCE)
                && self.ty(t).as_type_reference().node.is_some()
            {
                // Deferred type references are tracked through their associated AST node. This gives us finer
                // granularity than using their associated target because each manifest type reference has a
                // unique AST node.
                return as_recursion_id(self.ty(t).as_type_reference().node);
            }
            if symbol.is_some()
                && !(object_flags.intersects(ObjectFlags::ANONYMOUS)
                    && self.sym(symbol).flags.intersects(SymbolFlags::CLASS))
                && !object_flags.intersects(ObjectFlags::FROM_TYPE_NODE)
            {
                // We track object types that have a symbol by that symbol (representing the origin of the type), but
                // exclude the static sides of classes (since they share their symbols with the instance sides) and type
                // references that originate in resolution of AST type nodes (since such type nodes cannot be the source
                // of generative recursion without first being instantiated).
                return as_recursion_id(symbol);
            }
            if self.is_tuple_type(t) && !object_flags.intersects(ObjectFlags::FROM_TYPE_NODE) {
                return as_recursion_id(self.ty(t).target());
            }
        }
        if flags.intersects(TypeFlags::TYPE_PARAMETER) && symbol.is_some() {
            // We use the symbol of the type parameter such that all "fresh" instantiations of that type parameter
            // have the same recursion identity.
            return as_recursion_id(symbol);
        }
        if flags.intersects(TypeFlags::CONDITIONAL) {
            // The root object represents the origin of the conditional type
            let node = self.ty(t).as_conditional_type().root.borrow().node;
            return as_recursion_id(node);
        }
        as_recursion_id(t)
    }
}
