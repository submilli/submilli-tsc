//! `Relater`, the state of one relation check, and `is_related_to`.

use crate::diagnostics::Message;
use crate::prelude::*;

// Go: checker/relater.go:2560 visibilityToString
pub fn visibility_to_string(flags: ModifierFlags) -> String {
    if flags == ModifierFlags::PRIVATE {
        return "private".to_string();
    }
    if flags == ModifierFlags::PROTECTED {
        return "protected".to_string();
    }
    "public".to_string()
}

// Go: checker/relater.go:2570 errorState
#[derive(Clone, Debug, Default)]
pub struct ErrorState {
    pub error_chain: Option<Rc<ErrorChain>>,
    pub related_info: RelatedInfo,
}

/// Go `[]*ast.Diagnostic` of `errorState.relatedInfo` and
/// `Relater.relatedInfo`.
///
/// PERF: shared, so a saved error state (`get_error_state`) and each copy of
/// it copy a pointer, as Go copies a slice header. A push copies the list
/// when a saved state holds it, so a saved state keeps the list it saw, as
/// the port's `Vec` copies did. Empty is `None`, with no allocation.
#[derive(Clone, Debug, Default)]
pub struct RelatedInfo(Option<Rc<Vec<Diagnostic>>>);

impl RelatedInfo {
    /// Go `append(relatedInfo, d)`.
    pub fn push(&mut self, d: Diagnostic) {
        Rc::make_mut(self.0.get_or_insert_with(Default::default)).push(d);
    }

    pub fn as_slice(&self) -> &[Diagnostic] {
        self.0.as_deref().map_or(&[], Vec::as_slice)
    }

    pub fn clear(&mut self) {
        self.0 = None;
    }
}

// Go: checker/relater.go:2575 ErrorChain
// PORT: Go `*ErrorChain` nodes are immutable once built and compared by
// pointer, so they are `Rc<ErrorChain>` (nil is `None`; compare with
// `Rc::ptr_eq`). Go `args []any` are diagnostic args, so `Vec<String>`.
#[derive(Debug)]
pub struct ErrorChain {
    pub next: Option<Rc<ErrorChain>>,
    pub message: &'static Message,
    pub args: Vec<String>,
}

// Go: checker/relater.go:2581 Relater
// PORT: The Go `c *Checker` field is not stored. Every `(r *Relater)` method
// is an `impl Checker` method that takes the handle `r: &Rc<RefCell<Relater>>`
// right after `self` (same convention as `structured.rs` and `members.rs`). Borrows of `r` are
// kept short and never held across a checker call. Go `relation` is `kind`
// (see `RelationKind`); a pooled relater keeps the last kind in place of Go
// nil. `next` links the free list in `Checker::free_relater`.
#[derive(Default)]
pub struct Relater {
    pub kind: RelationKind,
    pub error_node: Node,
    pub error_chain: Option<Rc<ErrorChain>>,
    pub related_info: RelatedInfo,
    pub maybe_keys: Vec<RelationKey>,
    // PORT: perf. Go keeps the set in sync with `maybeKeys` at all times.
    // Here it is empty while `maybe_keys.len() <= MAYBE_KEYS_SCAN_LIMIT` and
    // holds exactly the stack keys above that. Use `maybe_keys_contain`,
    // `push_maybe_key` and `truncate_maybe_keys`, not the fields directly.
    pub maybe_keys_set: RelationKeySet,
    pub source_stack: Vec<TypeId>,
    pub target_stack: Vec<TypeId>,
    // PORT: Not in Go. The pairs whose union's or intersection's members are
    // being related (`union_or_intersection_related_to`), each with its
    // state and the length of `maybe_keys` there: the comparisons of
    // structure around it.
    pub union_stack: Vec<(TypeId, TypeId, IntersectionState, usize)>,
    // PORT: perf. Not in Go. `stack_recursion_key` of a prefix of
    // `source_stack` and `target_stack`, one word per entry.
    // `is_deeply_nested_relater_type` fills them to the full stack when it
    // reaches its scan; a pop truncates them to the stack length.
    pub source_ids: Vec<RecursionKey>,
    pub target_ids: Vec<RecursionKey>,
    pub maybe_count: i32,
    pub source_depth: i32,
    pub target_depth: i32,
    pub expanding_flags: ExpandingFlags,
    pub overflow: bool,
    pub relation_count: i32,
    pub next: Option<Rc<RefCell<Relater>>>,
    /// SUBMILLI INTERVENTION (D-906): new, whether the relater runs the
    /// pin's relation or the strict check's, whose hooks may turn a
    /// relation false (`profile::relations`); Go: checker/relater.go:Relater.
    pub strictness: crate::checker::profile::Strictness,
}

// PORT: perf. Up to this many maybe keys, membership is a linear scan of
// `maybe_keys` and `maybe_keys_set` stays empty. The stack is almost always
// this small, and the scan is cheaper than the hash probe and the set writes.
const MAYBE_KEYS_SCAN_LIMIT: usize = 16;

// PORT: perf. A set that grew past this capacity is dropped when the stack
// becomes small again, because hashbrown never shrinks and `clear` costs time
// in its capacity.
const MAYBE_KEYS_SET_KEEP_CAPACITY: usize = 256;

// Empties the maybe keys set. Drops a large allocation instead of keeping it,
// so an empty set never holds more than the keep capacity.
fn clear_maybe_keys_set(set: &mut RelationKeySet) {
    // Clearing an empty set still costs time in its capacity.
    if set.is_empty() {
        return;
    }
    if set.capacity() > MAYBE_KEYS_SET_KEEP_CAPACITY {
        *set = RelationKeySet::default();
    } else {
        set.clear();
    }
}

impl Relater {
    // PORT: perf. Replaces Go `r.maybeKeysSet.Has(key)` (relater.go:3121,
    // 3129) with the same result: the stack keys are unique (a key is pushed
    // only when absent), and the set mirrors them above the scan limit.
    #[inline]
    pub fn maybe_keys_contain(&self, key: &RelationKey) -> bool {
        if self.maybe_keys.len() <= MAYBE_KEYS_SCAN_LIMIT {
            self.maybe_keys.contains(key)
        } else {
            self.maybe_keys_set.contains(key)
        }
    }

    // PORT: perf. Replaces the Go `maybeKeys` append and `maybeKeysSet.Add`
    // (relater.go:3140-3141). The set is written only above the scan limit. The
    // push that crosses the limit fills it with every stack key.
    #[inline]
    pub fn push_maybe_key(&mut self, key: RelationKey) {
        self.maybe_keys.push(key);
        let len = self.maybe_keys.len();
        if len == MAYBE_KEYS_SCAN_LIMIT + 1 {
            self.maybe_keys_set.extend(self.maybe_keys.iter().copied());
        } else if len > MAYBE_KEYS_SCAN_LIMIT {
            self.maybe_keys_set.insert(key);
        }
        self.debug_check_maybe_keys();
    }

    // PORT: perf. Replaces the `maybeKeysSet.Delete` calls and the
    // `maybeKeys[:maybeStart]` cut of Go resetMaybeStack (relater.go:3201).
    // A cut to the scan limit or less clears the set in one step.
    pub fn truncate_maybe_keys(&mut self, maybe_start: usize) {
        if maybe_start <= MAYBE_KEYS_SCAN_LIMIT {
            clear_maybe_keys_set(&mut self.maybe_keys_set);
        } else {
            for key in &self.maybe_keys[maybe_start..] {
                self.maybe_keys_set.remove(key);
            }
        }
        self.maybe_keys.truncate(maybe_start);
        self.debug_check_maybe_keys();
    }

    fn debug_check_maybe_keys(&self) {
        if cfg!(debug_assertions) {
            if self.maybe_keys.len() <= MAYBE_KEYS_SCAN_LIMIT {
                debug_assert!(self.maybe_keys_set.is_empty());
            } else {
                debug_assert_eq!(self.maybe_keys_set.len(), self.maybe_keys.len());
                debug_assert!(
                    self.maybe_keys
                        .iter()
                        .all(|key| self.maybe_keys_set.contains(key))
                );
            }
        }
    }
}

impl<'a> Checker<'a> {
    // Go: checker/relater.go:2600 getRelater
    // PORT: perf. The pool head and `next` are moved out, not cloned. Go
    // leaves `r.next` set while `r` is in use; nothing reads it then, and
    // `putRelater` sets it again.
    pub fn get_relater(&mut self) -> Rc<RefCell<Relater>> {
        let r = match self.free_relater.take() {
            Some(r) => r,
            None => Rc::new(RefCell::new(Relater::default())),
        };
        self.free_relater = r.borrow_mut().next.take();
        r
    }

    // Go: checker/relater.go:2609 putRelater
    // PORT: the caller must drop any borrow of `r` before calling.
    pub fn put_relater(&mut self, r: Rc<RefCell<Relater>>) {
        {
            let mut rb = r.borrow_mut();
            // PORT: perf. Go rebuilds the struct (`*r = Relater{...}`). This
            // resets each field in place, because `..Relater::default()`
            // allocates and drops a default `Rc<RefCell<Relation>>` on every
            // put. The destructure names every field, so a new field does not
            // compile until it is reset here.
            let Relater {
                // PORT: Go sets `relation` to nil. The pooled relater keeps
                // the last kind. The next `getRelater` user always sets it
                // first.
                kind: _,
                error_node,
                error_chain,
                related_info,
                maybe_keys,
                maybe_keys_set,
                source_stack,
                target_stack,
                union_stack,
                source_ids,
                target_ids,
                maybe_count,
                source_depth,
                target_depth,
                expanding_flags,
                overflow,
                relation_count,
                next,
                strictness,
            } = &mut *rb;
            *error_node = Node::NIL;
            *error_chain = None;
            related_info.clear();
            maybe_keys.clear();
            // PORT: resetMaybeStack usually removed every key already.
            clear_maybe_keys_set(maybe_keys_set);
            source_stack.clear();
            target_stack.clear();
            union_stack.clear();
            source_ids.clear();
            target_ids.clear();
            *maybe_count = 0;
            *source_depth = 0;
            *target_depth = 0;
            *expanding_flags = ExpandingFlags::NONE;
            *overflow = false;
            *relation_count = 0;
            *next = self.free_relater.take();
            // SUBMILLI INTERVENTION (D-906): back to the pin's; Go: checker/relater.go:putRelater.
            *strictness = crate::checker::profile::Strictness::Pin;
        }
        self.free_relater = Some(r);
    }
    // Go: checker/relater.go:2622 isRelatedToSimple
    pub fn is_related_to_simple(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> Ternary {
        self.is_related_to_ex(
            r,
            source,
            target,
            RecursionFlags::BOTH,
            false, /*reportErrors*/
            None,  /*headMessage*/
            IntersectionState::NONE,
        )
    }

    // Go: checker/relater.go:2626 isRelatedToWorker
    pub fn is_related_to_worker(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> Ternary {
        self.is_related_to_ex(
            r,
            source,
            target,
            RecursionFlags::BOTH,
            report_errors,
            None,
            IntersectionState::NONE,
        )
    }

    // Go: checker/relater.go:2630 isRelatedTo
    pub fn is_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        recursion_flags: RecursionFlags,
        report_errors: bool,
    ) -> Ternary {
        self.is_related_to_ex(
            r,
            source,
            target,
            recursion_flags,
            report_errors,
            None,
            IntersectionState::NONE,
        )
    }

    // SUBMILLI INTERVENTION (D-907): in a strict run, the hook that fires
    // in a relation that holds (an alternative another satisfies) is no
    // cause of the run's failure; Go: checker/relater.go:isRelatedToEx.
    #[allow(clippy::too_many_arguments)]
    pub fn is_related_to_ex(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        original_source: TypeId,
        original_target: TypeId,
        recursion_flags: RecursionFlags,
        report_errors: bool,
        head_message: Option<&'static Message>,
        intersection_state: IntersectionState,
    ) -> Ternary {
        // SUBMILLI INTERVENTION (O-130): the pair is charged within a
        // charged loop analysis (`charge_relation_step`, row
        // `loop-incomplete-narrowing`); Go: checker/relater.go:isRelatedToEx
        self.charge_relation_step();
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return Ternary::TRUE;
        }
        let scope = self.enter_fired_scope();
        // SUBMILLI INTERVENTION (I-809): in a strict run whose value has an
        // assignment's value below a literal, an object literal written
        // there as an assignment's value is held by the assignment's target
        // and by its slot: at one type where they are one, else related at
        // the target's type too (`enter_assigned_hold`,
        // `profile::member_variance`); Go: checker/relater.go:isRelatedToEx.
        let held = self.enter_assigned_hold(r, original_source, original_target);
        let result = self.is_related_to_ex_unscoped(
            r,
            original_source,
            original_target,
            recursion_flags,
            report_errors,
            head_message,
            intersection_state,
        );
        let result = self.leave_assigned_hold(
            r,
            held,
            original_source,
            result,
            (report_errors, intersection_state),
        );
        self.leave_fired_scope(scope, result != Ternary::FALSE);
        result
    }

    // Go: checker/relater.go:2634 isRelatedToEx
    #[allow(clippy::too_many_arguments)]
    fn is_related_to_ex_unscoped(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        original_source: TypeId,
        original_target: TypeId,
        recursion_flags: RecursionFlags,
        report_errors: bool,
        head_message: Option<&'static Message>,
        intersection_state: IntersectionState,
    ) -> Ternary {
        if original_source == original_target {
            return Ternary::TRUE;
        }
        // SUBMILLI INTERVENTION (D-906): the relater's strictness is read
        // with its kind, for the simple relation's hooks below; Go:
        // checker/relater.go:isRelatedToEx.
        let (kind, strictness) = {
            let rb = r.borrow();
            (rb.kind, rb.strictness)
        };
        // SUBMILLI INTERVENTION (D-907): after a hook was undecided, a
        // strict relation fails at once, undecided, relating nothing
        // (`fail_if_abandoned`); Go: checker/relater.go:isRelatedToEx.
        if self.fail_if_abandoned(strictness) {
            return Ternary::FALSE;
        }
        // SUBMILLI INTERVENTION (I-788): a relation the strict check
        // relates back (`relate_back`, D-933) resolves no base types the
        // pin's relation has not, outside a deferred site's check: its run
        // is undecided (`hook_unresolved_bases`); Go:
        // checker/relater.go:isRelatedToEx.
        if self.hook_unresolved_bases(strictness, original_source, original_target) {
            return Ternary::FALSE;
        }
        let is_comparable = kind == RelationKind::Comparable;
        // Before normalization: if `source` is type an object type, and `target` is primitive,
        // skip all the checks we don't need and just return `isSimpleTypeRelatedTo` result
        if self.ty(original_source).flags.intersects(TypeFlags::OBJECT)
            && self
                .ty(original_target)
                .flags
                .intersects(TypeFlags::PRIMITIVE)
        {
            if is_comparable
                && !self.ty(original_target).flags.intersects(TypeFlags::NEVER)
                && self.is_simple_type_related_to_kind(original_target, original_source, kind, None)
                || if report_errors {
                    self.is_simple_type_related_to_kind(
                        original_source,
                        original_target,
                        kind,
                        Some(&mut |c: &mut Checker,
                                   message: &'static Message,
                                   args: Vec<String>| {
                            c.report_error(r, message, args)
                        }),
                    )
                } else {
                    self.is_simple_type_related_to_kind(
                        original_source,
                        original_target,
                        kind,
                        None,
                    )
                }
            {
                return Ternary::TRUE;
            }
            if report_errors {
                self.report_error_results(
                    r,
                    original_source,
                    original_target,
                    original_source,
                    original_target,
                    head_message,
                );
            }
            return Ternary::FALSE;
        }
        // Normalize the source and target types: Turn fresh literal types into regular literal types,
        // turn deferred type references into regular type references, simplify indexed access and
        // conditional types, and resolve substitution types to either the substitution (on the source
        // side) or the type variable (on the target side).
        let source = self.get_normalized_type(original_source, false /*writing*/);
        let target = self.get_normalized_type(original_target, true /*writing*/);
        // SUBMILLI INTERVENTION (O-30): a strict check's assignability
        // keeps the class it relates to, and the class of the source,
        // where the normalization took a class that adds no member for its
        // base class (`getSingleBaseForNonAugmentingSubtype`): a class's
        // instance type relates only from an instance of the class or a
        // subclass (row `nominal-classes`, `profile::relations`, D-924);
        // Go: checker/relater.go:isRelatedToEx.
        let (source, mut target) = self.hook_normalized_classes(
            strictness,
            kind,
            (original_source, source),
            (original_target, target),
        );
        if source == target {
            return Ternary::TRUE;
        }
        if kind == RelationKind::Identity {
            if self.ty(source).flags != self.ty(target).flags {
                return Ternary::FALSE;
            }
            if self.ty(source).flags.intersects(TypeFlags::SINGLETON) {
                return Ternary::TRUE;
            }
            return self.recursive_type_related_to(
                r,
                source,
                target,
                false, /*reportErrors*/
                IntersectionState::NONE,
                recursion_flags,
            );
        }
        // We fastpath comparing a type parameter to exactly its constraint, as this is _super_ common,
        // and otherwise, for type parameters in large unions, causes us to need to compare the union to itself,
        // as we break down the _target_ union first, _then_ get the source constraint - so for every
        // member of the target, we attempt to find a match in the source. This avoids that in cases where
        // the target is exactly the constraint.
        if self.ty(source).flags.intersects(TypeFlags::TYPE_PARAMETER)
            && self.get_constraint_of_type(source) == target
        {
            return Ternary::TRUE;
        }
        // See if we're relating a definitely non-nullable type to a union that includes null and/or undefined
        // plus a single non-nullable type. If so, remove null and/or undefined from the target type.
        if self
            .ty(source)
            .flags
            .intersects(TypeFlags::DEFINITELY_NON_NULLABLE)
            && self.ty(target).flags.intersects(TypeFlags::UNION)
        {
            let types = self.ty(target).types_list();
            let mut candidate = TypeId::NIL;
            if types.len() == 2 && self.ty(types[0]).flags.intersects(TypeFlags::NULLABLE) {
                candidate = types[1];
            } else if types.len() == 3
                && self.ty(types[0]).flags.intersects(TypeFlags::NULLABLE)
                && self.ty(types[1]).flags.intersects(TypeFlags::NULLABLE)
            {
                candidate = types[2];
            }
            if candidate.is_some() && !self.ty(candidate).flags.intersects(TypeFlags::NULLABLE) {
                target = self.get_normalized_type(candidate, true /*writing*/);
                // SUBMILLI INTERVENTION (O-30): so is the target's member
                // that remains, as above (`C | undefined` holds no instance
                // of `C`'s base, D-924); Go: checker/relater.go:isRelatedToEx.
                (_, target) = self.hook_normalized_classes(
                    strictness,
                    kind,
                    (source, source),
                    (candidate, target),
                );
                if source == target {
                    return Ternary::TRUE;
                }
            }
        }
        if is_comparable
            && !self.ty(target).flags.intersects(TypeFlags::NEVER)
            && self.is_simple_type_related_to_kind(target, source, kind, None)
            || if report_errors {
                self.is_simple_type_related_to_kind(
                    source,
                    target,
                    kind,
                    Some(
                        &mut |c: &mut Checker, message: &'static Message, args: Vec<String>| {
                            c.report_error(r, message, args)
                        },
                    ),
                )
            } else {
                self.is_simple_type_related_to_kind(source, target, kind, None)
            }
        {
            // SUBMILLI INTERVENTION (O-31): a strict check's assignability
            // of a number of no enum to a numeric enum is false (row
            // `nominal-enums`), and the relation goes on as where the
            // simple relation fails; `hook_simple_relation` decides it and
            // the next row's (`profile::relations`); Go:
            // checker/relater.go:isRelatedToEx.
            // SUBMILLI INTERVENTION (O-26): so is one of an empty object
            // type to `object` (row `empty-object-type`), by the same call;
            // Go: checker/relater.go:isRelatedToEx.
            if !self.hook_simple_relation(strictness, kind, source, target, report_errors) {
                return Ternary::TRUE;
            }
        }
        if self
            .ty(source)
            .flags
            .intersects(TypeFlags::STRUCTURED_OR_INSTANTIABLE)
            || self
                .ty(target)
                .flags
                .intersects(TypeFlags::STRUCTURED_OR_INSTANTIABLE)
        {
            let is_performing_excess_property_checks = !intersection_state
                .intersects(IntersectionState::TARGET)
                && self.is_object_literal_type(source)
                && self
                    .ty(source)
                    .object_flags
                    .intersects(ObjectFlags::FRESH_LITERAL);
            if is_performing_excess_property_checks
                && self.has_excess_properties(r, source, target, report_errors)
            {
                if report_errors {
                    let error_target = if self.ty(original_target).alias.is_some() {
                        original_target
                    } else {
                        target
                    };
                    self.report_relation_error(r, head_message, source, error_target);
                }
                return Ternary::FALSE;
            }
            let is_performing_common_property_checks =
                (!is_comparable || self.is_unit_type(source))
                    && !intersection_state.intersects(IntersectionState::TARGET)
                    && self.ty(source).flags.intersects(
                        TypeFlags::PRIMITIVE | TypeFlags::OBJECT | TypeFlags::INTERSECTION,
                    )
                    && source != self.global_object_type
                    && self
                        .ty(target)
                        .flags
                        .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                    && self.is_weak_type(target)
                    && (self.get_properties_of_type_count(source) != 0
                        || self.type_has_call_or_construct_signatures(source));
            if is_performing_common_property_checks && !self.has_common_properties(source, target) {
                if report_errors {
                    let source_string =
                        self.type_to_string_exported(if self.ty(original_source).alias.is_some() {
                            original_source
                        } else {
                            source
                        });
                    let target_string =
                        self.type_to_string_exported(if self.ty(original_target).alias.is_some() {
                            original_target
                        } else {
                            target
                        });
                    let calls = self.get_signatures_of_type(source, SignatureKind::CALL);
                    let constructs = self.get_signatures_of_type(source, SignatureKind::CONSTRUCT);
                    if !calls.is_empty() && {
                        let return_type = self.get_return_type_of_signature(calls[0]);
                        self.is_related_to(
                            r,
                            return_type,
                            target,
                            RecursionFlags::SOURCE,
                            false, /*reportErrors*/
                        ) != Ternary::FALSE
                    } || !constructs.is_empty() && {
                        let return_type = self.get_return_type_of_signature(constructs[0]);
                        self.is_related_to(
                            r,
                            return_type,
                            target,
                            RecursionFlags::SOURCE,
                            false, /*reportErrors*/
                        ) != Ternary::FALSE
                    } {
                        self.report_error(
                            r,
                            diag::Value_of_type_0_has_no_properties_in_common_with_type_1_Did_you_mean_to_call_it,
                            args![source_string, target_string],
                        );
                    } else {
                        self.report_error(
                            r,
                            diag::Type_0_has_no_properties_in_common_with_type_1,
                            args![source_string, target_string],
                        );
                    }
                }
                return Ternary::FALSE;
            }
            // SUBMILLI INTERVENTION (O-29): a strict comparability that is
            // no cast's of a primitive to a weak object type is false (row
            // `primitive-weak-comparability`, `hook_primitive_weak_comparability`,
            // D-935): no value is both; Go: checker/relater.go:isRelatedToEx.
            if self.hook_primitive_weak_comparability(
                (strictness, kind),
                source,
                target,
                intersection_state,
                report_errors,
            ) {
                if report_errors {
                    self.report_error_results(
                        r,
                        original_source,
                        original_target,
                        source,
                        target,
                        head_message,
                    );
                }
                return Ternary::FALSE;
            }
            let skip_caching = self.ty(source).flags.intersects(TypeFlags::UNION)
                && self.ty(source).types().len() < 4
                && !self.ty(target).flags.intersects(TypeFlags::UNION)
                || self.ty(target).flags.intersects(TypeFlags::UNION)
                    && self.ty(target).types().len() < 4
                    && !self
                        .ty(source)
                        .flags
                        .intersects(TypeFlags::STRUCTURED_OR_INSTANTIABLE);
            let result = if skip_caching {
                self.union_or_intersection_related_to(
                    r,
                    source,
                    target,
                    report_errors,
                    intersection_state,
                )
            } else {
                self.recursive_type_related_to(
                    r,
                    source,
                    target,
                    report_errors,
                    intersection_state,
                    recursion_flags,
                )
            };
            if result != Ternary::FALSE {
                return result;
            }
        }
        if report_errors {
            self.report_error_results(
                r,
                original_source,
                original_target,
                source,
                target,
                head_message,
            );
        }
        Ternary::FALSE
    }

    // Go: checker/relater.go:2748 hasExcessProperties
    pub fn has_excess_properties(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> bool {
        if !self.is_excess_property_check_target(target) {
            return false;
        }
        let kind = r.borrow().kind;
        if (kind == RelationKind::Assignable || kind == RelationKind::Comparable)
            && (self.is_type_subset_of(self.global_object_type, target)
                || self.is_empty_object_type(target))
        {
            return false;
        }
        let mut reduced_target = target;
        // PORT: Go `checkTypes` is nil unless the target is a union; `None` stands for nil.
        let mut check_types: Option<SharedList<TypeId>> = None;
        if self.ty(target).flags.intersects(TypeFlags::UNION) {
            reduced_target = self.find_matching_discriminant_type(
                source,
                target,
                &mut |c: &mut Checker, s: TypeId, t: TypeId| c.is_related_to_simple(r, s, t),
            );
            if reduced_target.is_nil() {
                reduced_target = self.filter_primitives_if_contains_non_primitive(target);
            }
            check_types = Some(self.ty(reduced_target).distributed());
        }
        let source_symbol = self.ty(source).symbol;
        for prop in self.get_properties_of_type(source) {
            if self.should_check_as_excess_property(prop, source_symbol) {
                let prop_symbol_name = self.sym(prop).name.clone();
                if !self.is_known_property(reduced_target, &prop_symbol_name) {
                    if report_errors {
                        // Report error in terms of object types in the target as those are the only ones
                        // we check in isKnownProperty.
                        let error_target = self
                            .filter_type(reduced_target, &mut |c: &mut Checker, t: TypeId| {
                                c.is_excess_property_check_target(t)
                            });
                        // We know *exactly* where things went wrong when comparing the types.
                        // Use this property as the error node as this will be more helpful in
                        // reasoning about what went wrong.
                        let error_node = r.borrow().error_node;
                        if error_node.is_nil() {
                            panic!("No errorNode in hasExcessProperties");
                        }
                        // use the property's value declaration if the property is assigned inside the literal itself
                        let mut object_literal_declaration = Node::NIL;
                        if source_symbol.is_some() {
                            object_literal_declaration = self
                                .sym(source_symbol)
                                .declarations
                                .first()
                                .copied()
                                .unwrap_or(Node::NIL);
                        }
                        let mut suggestion = String::new();
                        let value_declaration = self.sym(prop).value_declaration;
                        if value_declaration.is_some()
                            && is_object_literal_element(self.ast, value_declaration)
                            && find_ancestor(self.ast, value_declaration, |d: Node| {
                                d == object_literal_declaration
                            })
                            .is_some()
                            && get_source_file_of_node(self.ast, object_literal_declaration)
                                == get_source_file_of_node(self.ast, error_node)
                        {
                            let name = value_declaration.name(self.ast);
                            r.borrow_mut().error_node = name;
                            if is_identifier(self.ast, name) {
                                suggestion = self.get_suggestion_for_nonexistent_property(
                                    name.text(self.ast),
                                    error_target,
                                );
                            }
                        }
                        let prop_string = self.symbol_to_string(prop);
                        let target_string = self.type_to_string_exported(error_target);
                        if !suggestion.is_empty() {
                            self.report_error(
                                    r,
                                    diag::Object_literal_may_only_specify_known_properties_but_0_does_not_exist_in_type_1_Did_you_mean_to_write_2,
                                    args![prop_string, target_string, suggestion],
                                );
                        } else {
                            self.report_error(
                                    r,
                                    diag::Object_literal_may_only_specify_known_properties_and_0_does_not_exist_in_type_1,
                                    args![prop_string, target_string],
                                );
                        }
                    }
                    return true;
                }
                if let Some(check_types) = &check_types {
                    let prop_type = self.get_type_of_symbol(prop);
                    let target_prop_type =
                        self.get_type_of_property_in_types(check_types, &prop_symbol_name);
                    if self.is_related_to(
                        r,
                        prop_type,
                        target_prop_type,
                        RecursionFlags::BOTH,
                        report_errors,
                    ) == Ternary::FALSE
                    {
                        if report_errors {
                            let prop_string = self.symbol_to_string(prop);
                            self.report_error(
                                r,
                                diag::Types_of_property_0_are_incompatible,
                                args![prop_string],
                            );
                        }
                        return true;
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod related_info_tests {
    use super::*;

    /// A saved `RelatedInfo` (an error state) keeps the list it saw when the
    /// relater pushes after the save, and after a restore and a new push, as
    /// Go's `errorState` keeps its slice header (relater.go:3212, :3219).
    #[test]
    fn a_saved_state_keeps_its_related_info() {
        let message = diag::X_0_is_declared_here;
        let d = |name: &str| {
            new_diagnostic(
                Node::NIL,
                TextRange::new(0, 0),
                message,
                vec![name.to_string()],
            )
        };
        let names = |info: &RelatedInfo| -> Vec<String> {
            info.as_slice()
                .iter()
                .map(|d| d.message_args[0].clone())
                .collect()
        };
        let mut info = RelatedInfo::default();
        let empty = info.clone();
        info.push(d("a"));
        let saved = info.clone();
        info.push(d("b"));
        assert_eq!(
            (names(&empty), names(&saved), names(&info)),
            (vec![], vec!["a".to_string()], vec!["a".into(), "b".into()])
        );
        // Restore, then push again: the saved state and the dropped list do
        // not change.
        let dropped = info;
        info = saved.clone();
        info.push(d("c"));
        assert_eq!(
            (names(&saved), names(&dropped), names(&info)),
            (
                vec!["a".to_string()],
                vec!["a".into(), "b".into()],
                vec!["a".into(), "c".into()]
            )
        );
        info.clear();
        assert!(info.as_slice().is_empty());
    }
}
