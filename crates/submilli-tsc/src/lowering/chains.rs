//! Optional chains (INT-062, D-403): `a?.b`, `a?.[k]`, `f?.()`,
//! `a?.m()`, a chain's later steps (`a?.b.c`, `a?.b!.c`) and `delete
//! a?.b`.
//!
//! A chain is its steps, the nodes TypeScript marks as one
//! (`isOptionalChain`) from its first `?.` to its end, and the value its
//! first `?.` reads. A `?.` whose value TypeScript types as one that may
//! be `null` or `undefined` tests it: the value is held in a temporary
//! (`#chain_<n>`), and a `Ternary` on whether it is nullish gives
//! `undefined` (for a `delete`, `true`) there and the rest of the chain
//! otherwise, on the temporary narrowed to what TypeScript reads it as
//! (`getOptionalExpressionType`: the value without `null` and
//! `undefined`), a `Narrowed` read of
//! the temporary, as `narrowing`'s `narrow_held` narrows a read it holds
//! (a `Cast` would have the back end test the value against the view's
//! type where its runtime-values pass widened it, D-405):
//!
//! ```text
//! Sequence { const #chain_n = a; #chain_n === undefined ? undefined : narrowed(#chain_n: A).b.c }
//! ```
//!
//! A step after it is lowered by the route the same access takes outside
//! a chain (a field, a getter, an element, a call of a function value or
//! of a method, `!`, a member the value decides), so it means what that
//! access means. A chain with several testing `?.`s is a held value per
//! `?.`, each the value the next one holds: where an earlier one found no
//! value, each later one finds `undefined` and gives it, and no step in
//! between runs, as JavaScript skips the rest of the chain. A `?.` whose
//! value TypeScript types as never nullish tests nothing (the chain's type
//! has no `undefined` of it): its step is the plain access, unless the
//! value is a read that may find no value (row `missing-value`, INT-140,
//! D-775). Such a `?.` tests it, held at its type with `undefined`, and
//! where the chain's type has no room for `undefined` its missing value
//! is a local that holds the read (`#missing_<n>`, read at the chain's
//! type), which `missing_reads` decides as it decides any read: `undefined`
//! at a check or a place whose type names it, `MissingValueError`
//! elsewhere. A `?.` whose value TypeScript types as one that may be `null`
//! and not `undefined` is tested as TypeScript has it, and a read there that
//! may find no value is held with `undefined` too (I-3569).
//!
//! A `?.` that tests a variable that is a constant reference, which the
//! checker did not narrow there, holds nothing: the test reads the
//! variable and the rest reads it again, narrowed as a held value is
//! ([`NamedValue`], I-715, D-816), so that the back end names the
//! receiver in the errors of the rest's reads, as it names a plain read's:
//!
//! ```text
//! maybe === undefined ? undefined : narrowed(maybe: number[])[4]
//! ```
//!
//! The contract's `OptionalChain` is not produced: its parts would repeat
//! the decisions of every route of a member, an element and a call, which
//! the held form takes as they are, and a part list cannot hold a member
//! the value decides (a `dispatch`) or a narrowed step (a `Narrowed`).
//! Its side tables `runtime_source_types` and `runtime_chain_types` are
//! the back end's own, which its runtime-values pass fills.
//!
//! While a chain is lowered, its steps and held values are read by their
//! routes as TypeScript reads them inside it ([`ChainState::step_type`],
//! through [`Lowerer::expression_facts`]): a step's recorded type holds
//! the chain's `undefined` (its optional type marker), which a step's own
//! read does not have, and a held value's holds the `null` and `undefined`
//! its test leaves out.

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::narrowing::{BindingId, ReferencePath, ScopeId};
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{BinOp, ExprId, Ident, Span, StmtId, Type};

use super::dispatch::Temporary;
use super::expressions::{global_read, local_read, skip_parentheses};
use super::script::{Binding, Lowerer, Step, Stop};
use crate::ast::{is_optional_chain, is_outermost_optional_chain};
use crate::prelude::{Node, SignatureId, SyntaxKind, TypeFacts, TypeFlags, TypeId};

/// The role of a chain's held value, whose temporaries are `#chain_<n>`
/// (the validator tells them by it).
pub(super) const CHAIN_TEMPORARY: &str = "chain";

/// The role of the value of a dispatched call a chain goes on after
/// (`#called_<n>`, [`Lowerer::continue_after_call`], I-394).
pub(super) const CALLED_TEMPORARY: &str = "called";

/// The role of the `undefined` an asserted chain's `!` finds where a `?.`
/// found no value (`#absent_<n>`, [`ChainEnd::Asserted`]).
pub(super) const ABSENT_TEMPORARY: &str = "absent";

/// The role of the missing value a chain gives where a `?.` that tests a
/// read that may find no value finds none and the chain's type has no
/// room for `undefined` (`#missing_<n>`, [`Lowerer::missing_absent`]).
pub(super) const MISSING_TEMPORARY: &str = "missing";

/// The levels a held form takes in the tree above the rest of its chain:
/// the `Sequence`, and the `Ternary` its value is (the held value's
/// `Const` and its value sit at the same two levels).
const SEGMENT_LEVELS: u32 = 2;

/// What a chain ends in, which gives its value where a `?.` finds none.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ChainEnd {
    /// The chain's value: `undefined` there.
    Value,
    /// A `delete` of the chain's last member (`delete a?.b`): `true`.
    Delete,
    /// The call of a member ending a chain of its own in parentheses
    /// under `!` (`(x?.h.at!)(0)`, `(x?.h.at!)?.(1)`, I-396), which
    /// continues that chain: where a `?.` found no value, the `!` finds
    /// `undefined` and throws JavaScript's `TypeError` (O-42), before the
    /// call evaluates its arguments.
    Asserted,
}

/// The state of the optional chains being lowered.
#[derive(Default)]
pub(super) struct ChainState {
    /// The steps of the chains being lowered, which their routes lower as
    /// the plain accesses they are (no chain of their own).
    routed: FxHashSet<Node>,
    /// The type each step and held value is read at
    /// ([`Self::step_type`]).
    types: FxHashMap<Node, TypeId>,
    /// The type the flow walk was asked with of each step whose read keeps
    /// the chain's `undefined` (`step_read_type`): with it too, so that
    /// the read is no narrowing of its own.
    declared: FxHashMap<Node, TypeId>,
    /// The held value of each testing `?.` whose rest is being lowered,
    /// innermost last.
    holes: Vec<Hole>,
    /// The calls of a chain being lowered whose `?.` the call's dispatch
    /// tests ([`Lowerer::is_optional_dispatched_call`], `own_calls`).
    dispatched: FxHashSet<Node>,
    /// Of each such call the chain goes on after (`h.at?.(1)?.length`,
    /// I-394), the rest of the chain, which the call's dispatch builds
    /// where it finds a function to call ([`Lowerer::continue_after_call`]).
    links: FxHashMap<Node, Link>,
    /// The dispatched calls that end their chain: each gives `undefined`
    /// where it finds no function to call ([`Self::with_absence`]).
    ended: FxHashSet<Node>,
    /// The values the `?.`s of a chain being lowered test inside a member's
    /// chain of its own in parentheses under `!` that a later step of the
    /// chain calls (`x` of `(x?.h.at!)?.(0)?.length`, I-438): where one is
    /// nullish, the `!` finds the inner chain's `undefined` and throws
    /// (O-42), the asserted end's value ([`ChainEnd::Asserted`]); the
    /// later `?.`s give the chain's own.
    asserted: FxHashSet<Node>,
    /// The values the `?.`s of a chain being lowered test that may find no
    /// value though TypeScript's type of them has no `undefined` (row
    /// `missing-value`, INT-140), each with the step whose `?.` tests it: the
    /// ones it types as never nullish ([`Lowerer::tests_missing_read`]), and
    /// the ones it types as maybe `null` (I-3569).
    missing: FxHashMap<Node, Node>,
    /// The values the `?.`s of a chain being lowered test that may be an
    /// element of an empty array, `null` or `undefined` where the array's
    /// holder says so and TypeScript does not (`held_elements`).
    held: FxHashMap<Node, Absent>,
}

/// The rest of a chain after a dispatched call (`ChainState::links`).
#[derive(Clone)]
pub(super) struct Link {
    top: Node,
    end: ChainEnd,
    /// What the chain gives where the call's dispatch finds no function:
    /// the asserted end's value inside an asserted member's chain
    /// (`ChainState::asserted`), else `end`'s.
    absent: ChainEnd,
    /// The values the rest's `?.`s test.
    tail: Vec<Tested>,
    /// The chain's type.
    ty: Type,
}

impl Link {
    /// What the chain gives where the call's dispatch finds no function
    /// (`Link::absent`).
    pub(super) fn absent(&self) -> ChainEnd {
        self.absent
    }
}

/// What a `?.` of a chain tests.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tested {
    /// The value it holds and tests for `null` and `undefined` (the step
    /// before it, read at its own type).
    Value(Node),
    /// A call whose dispatch tests the function its receiver's values hold
    /// (`dispatched`), which the chain goes on after: the rest of the chain
    /// is built in the dispatch's branch that calls it ([`Link`]).
    Dispatched(Node),
}

impl ChainState {
    /// The type a route reads the expression `node` at, where it is a step
    /// or a held value of a chain being lowered.
    pub(super) fn step_type(&self, node: Node) -> Option<TypeId> {
        self.types.get(&node).copied()
    }

    /// The type the flow walk was asked with that a route reads for the
    /// step `node` of a chain being lowered, where it is not the record's.
    pub(super) fn step_declared(&self, node: Node) -> Option<TypeId> {
        self.declared.get(&node).copied()
    }

    /// Whether the call `node` ends a chain being lowered and its `?.` is
    /// tested by the call's dispatch over the receiver's values (`h.at?.(1)`
    /// of an `h` that may be a string, whose `at` is a method, or an object
    /// that may hold no function there, I-349): the `?.` gives `undefined`
    /// where the value's group holds no function, before the arguments
    /// (`dispatch`'s `call_by_groups`).
    pub(super) fn is_dispatched(&self, node: Node) -> bool {
        self.dispatched.contains(&node)
    }

    /// The type of the chain whose rest the dispatched call `node` builds
    /// ([`Link`]): the dispatch's own type; `None` where the call ends its
    /// chain.
    pub(super) fn link_type(&self, node: Node) -> Option<Type> {
        self.links.get(&node).map(|link| link.ty.clone())
    }

    /// The type of the call `node` whose function gives `ty`: with
    /// `undefined` where it is a dispatched call that ends its chain, whose
    /// `?.` the dispatch tests (I-612).
    pub(super) fn with_absence(&self, node: Node, ty: &Type) -> Type {
        if self.ended.contains(&node) {
            Type::union(vec![ty.clone(), Type::Undefined])
        } else {
            ty.clone()
        }
    }

    /// Takes the rest of the chain the dispatched call `node` builds.
    pub(super) fn take_link(&mut self, node: Node) -> Option<Link> {
        self.links.remove(&node)
    }
}

/// The value a testing `?.` holds, which its rest reads.
struct Hole {
    /// The expression the `?.` tests (parentheses skipped).
    node: Node,
    held: Held,
    /// The scope the hole is read in, which a held temporary is declared
    /// in, and its narrowed read's path names.
    scope: ScopeId,
    /// The value's type without `null` and `undefined`, as the rest reads
    /// it.
    view: Type,
    /// How many times the rest read it: once.
    reads: u32,
    /// Of a call's `?.` of a member (`o.m?.()`), the held receiver the
    /// member was read off (`#object_n`), which the call passes as `this`
    /// ([`Lowerer::chain_hole_receiver`]).
    receiver: Option<Temporary>,
}

/// Where the rest of a chain reads a hole's value from.
#[derive(Clone)]
enum Held {
    /// A temporary that holds the value a `?.` tested (`#chain_n`), read
    /// narrowed to the hole's view.
    Viewed(Temporary),
    /// A temporary that holds a dispatched call's value, which no `?.`
    /// tested (`#called_n`, `continue_after_call`), read as it is.
    Plain(Temporary),
    /// The variable the `?.` tests, read again narrowed to the hole's view
    /// ([`NamedValue`]).
    Variable(NamedValue),
}

/// A variable a chain's `?.` tests that the rest of the chain reads again
/// where it reads the value, rather than a temporary that holds it (I-715,
/// D-816): a name of a local, a parameter or a top-level variable that is
/// a constant reference by TypeScript's criterion (`isConstantReference`:
/// a `const`, or a parameter or a function's `let` that nothing assigns
/// after its declaration), so each read of it is the value the `?.`
/// tested, whatever runs between them; and one the checker did not narrow
/// at the `?.`, so that its read there is the plain read at its declared
/// type, as a held value's is. The back end names such a receiver in the
/// errors of the reads of the rest (`index 4 is out of range for `maybe``),
/// which it cannot do for a temporary.
#[derive(Clone)]
struct NamedValue {
    /// The variable's plain read (a `LocalRef` or a `GlobalRef`).
    read: TypedExprKind,
    /// Its declared type in the tree, which the read has.
    ty: Type,
    /// The binding it names, which the narrowed read's path names.
    root: BindingId,
}

/// The value a chain's `?.` tests, as its held form takes it.
enum TestedValue {
    /// The value lowered, to be held (`#chain_n`), with the receiver held
    /// before it (`#object_n`) for a call's `?.` of a member.
    Lowered((ExprId, Type), Option<HeldReceiver>),
    /// A variable the test and the rest read for the value ([`NamedValue`]),
    /// not lowered yet.
    Named(NamedValue),
}

/// The receiver of a call's `?.` of a member, held before the member is
/// read (`Sequence { const #object_n = o; const #chain_n = #object_n.m;
/// … }`): its declaration and its temporary.
type HeldReceiver = (StmtId, Temporary);

impl Lowerer<'_, '_> {
    /// Whether `node` is a step of an optional chain that no chain being
    /// lowered routes: the end of a chain ([`Self::lower_optional_chain`]),
    /// or, met outside its chain's walk (a search under a placeholder), the
    /// end of the part of the chain it ends.
    pub(super) fn starts_optional_chain(&mut self, node: Node) -> bool {
        (is_optional_chain(self.ast, node) || self.calls_asserted_member_chain(node))
            && !self.chains.routed.contains(&node)
    }

    /// Whether `node` is a call with no `?.` of its own whose callee is a
    /// member ending a chain of its own in parentheses under `!`
    /// (`(x?.h.at!)(0)`, I-396): the call continues that chain
    /// ([`Self::parenthesized_member_chain`], [`ChainEnd::Asserted`]).
    fn calls_asserted_member_chain(&mut self, node: Node) -> bool {
        let ast = self.ast;
        node.kind(ast) == SyntaxKind::CallExpression
            && node.question_dot_token(ast).is_nil()
            && matches!(self.parenthesized_member_chain(node, true), Some((_, true)))
    }

    /// The optional chain that ends at `top` (`end` [`ChainEnd::Value`]),
    /// or whose last member `top` deletes ([`ChainEnd::Delete`]), at the
    /// level of `top`, which the caller has entered.
    pub(super) fn lower_optional_chain(
        &mut self,
        top: Node,
        end: ChainEnd,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let last = match end {
            ChainEnd::Value | ChainEnd::Asserted => top,
            ChainEnd::Delete => skip_parentheses(ast, top.expression(ast)),
        };
        // The steps, the first `?.`'s first. A chain nests as deep as the
        // parser allows: a loop. A call's `?.` of a member that ends a
        // chain of its own in parentheses (`(a?.b.m)?.()`) continues that
        // chain ([`Self::parenthesized_member_chain`]); a call of one under
        // `!` (`(a?.b.m!)(…)`, the chain's end) asserts the chain's value
        // ([`ChainEnd::Asserted`]).
        // A later call's `?.` of a member under `!` (`(x?.h.at!)?.(0)?.length`,
        // I-438) continues the inner chain the same way, whose steps are
        // asserted: where a `?.` of theirs finds no value the `!` throws
        // (`ChainState::asserted`), where a later one does the chain gives
        // its own value.
        let mut end = end;
        let mut steps = vec![last];
        let mut asserted_steps: FxHashSet<Node> = FxHashSet::default();
        let mut inside_asserted = false;
        let mut step = last;
        loop {
            let asserting = if step == top {
                end == ChainEnd::Value
            } else {
                step.kind(ast) == SyntaxKind::CallExpression
            };
            let link = self.parenthesized_member_chain(step, asserting);
            if let Some((_, true)) = link {
                if step == top {
                    end = ChainEnd::Asserted;
                } else {
                    inside_asserted = true;
                }
            }
            let next = link.map_or(step.expression(ast), |(member, _)| member);
            if !is_optional_chain(ast, next) {
                break;
            }
            step = next;
            steps.push(step);
            if inside_asserted {
                asserted_steps.insert(step);
            }
        }
        steps.reverse();
        // A defence: a chain begins at a `?.` (`isOptionalChainRoot`).
        if step.question_dot_token(ast).is_nil() {
            return Err(self.refuse_kind(top));
        }
        self.chains.routed.extend(steps.iter().copied());
        if end == ChainEnd::Delete {
            self.chains.routed.insert(top);
        }
        let lowered = self.chain_in(top, end, &steps, &asserted_steps);
        // (A chain's nodes are its own: no other chain routes them.)
        self.chains.routed.remove(&top);
        self.chains.dispatched.remove(&top);
        self.chains.ended.remove(&top);
        for step in &steps {
            self.chains.dispatched.remove(step);
            self.chains.links.remove(step);
            self.chains.routed.remove(step);
            self.chains.types.remove(step);
            self.chains.declared.remove(step);
        }
        lowered
    }

    /// [`Self::lower_optional_chain`] of the chain of `steps`, of which
    /// `asserted_steps` are inside an asserted member's chain
    /// (`ChainState::asserted`).
    fn chain_in(
        &mut self,
        top: Node,
        end: ChainEnd,
        steps: &[Node],
        asserted_steps: &FxHashSet<Node>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // Each step's own read, without the chain's `undefined`.
        for &step in steps {
            let read = self.step_read_type(step, top)?;
            self.chains.types.insert(step, read);
        }
        // The values the `?.`s test: of each `?.` whose value TypeScript
        // reads as one that may be nullish, by its own criterion (the
        // chain's type gains `undefined` where `getOptionalExpressionType`,
        // `getNonNullableType`, changes the value's: a `void`, a type
        // parameter of no bound too). The steps of one end where the next
        // holds them: its tested value is the step before it, read at the
        // step's own type (a `?.` after another tests nothing the chain's
        // `undefined` alone puts there: where the first found no value,
        // the rest of the chain never runs).
        let mut tested = Vec::new();
        // (The tested values and calls inside an asserted member's chain.)
        let mut marked = Vec::new();
        // (Whether the chain's `?.`s may test a read that may find no value,
        // asked once: `tests_missing_read`.)
        let mut takes_missing = None;
        // (Those values, each with the step whose `?.` tests it.)
        let mut missing = Vec::new();
        // (Those TypeScript types as ones that may be `null` and not
        // `undefined`, with the same: I-3569.)
        let mut missing_or_null = Vec::new();
        // (Those an element of an empty array may be, and how many of them
        // TypeScript types as never nullish.)
        let mut held = Vec::new();
        let mut held_alone = 0usize;
        for &step in steps {
            let asserted = asserted_steps.contains(&step);
            if step.question_dot_token(ast).is_nil() {
                continue;
            }
            let value = skip_parentheses(ast, step.expression(ast));
            // (A call's callee under an instantiation expression is its
            // expression, which JavaScript calls, with its receiver:
            // `(o.f<number>)?.(4)`, I-395. Down the source: bounded by its
            // size.)
            let value = if step.kind(ast) == SyntaxKind::CallExpression {
                skip_instantiations(ast, value)
            } else {
                value
            };
            // (A call's callee under a `satisfies` or a cast to its own type
            // around a step of this chain, `(x?.at satisfies unknown)?.(1)`,
            // is read at that step's own type, which TypeScript's record of
            // the wrapper widens by the chain's `undefined`, I-396: the
            // wrapper is no node of the tree.)
            let read_at = match step.kind(ast) {
                SyntaxKind::CallExpression => self.wrapped_step(value, steps),
                _ => value,
            };
            // A call of a member its receiver's values read as its
            // property's value (`own_calls`: a class's optional method, which
            // a write may replace by an own property, maybe `undefined`; a
            // member some classes have as a method and other values not;
            // I-375, I-387; through a cast whose call is the member's too):
            // the call's dispatch tests the function it holds, and builds the
            // rest of the chain where it calls one (I-394).
            if step.kind(ast) == SyntaxKind::CallExpression
                && let Some(member) = self.own_call_tested(step)?
            {
                let read = self.tested_type(member)?;
                if self.checker.get_non_nullable_type(read) == read {
                    continue;
                }
                self.chains.dispatched.insert(step);
                if step != top {
                    tested.push(Tested::Dispatched(step));
                    if asserted {
                        marked.push(step);
                    }
                }
                continue;
            }
            // A method of a class called (`c.m?.()` of an `m() { … }`) is on
            // the class's prototype, so the `?.` finds it: the plain call.
            if step.kind(ast) == SyntaxKind::CallExpression && self.is_class_method(value) {
                continue;
            }
            // So is a call through a cast of a member, which calls the member
            // (`casts`' view, I-340): of a class's method, or of a member
            // whose own read holds no `undefined` (a primitive's method
            // through a cast to `F | undefined`, I-395), the `?.` tests
            // nothing a value the member reads may be.
            // One whose own read may be `undefined` (an interface's optional
            // method, `(a.m as F | undefined)?.(3)`, I-415) is tested as the
            // member's `?.` is (`a.m?.(3)`): the member's value held, and
            // called through the cast's view (`lower_call`'s held callee).
            let mut value = value;
            let mut read_at = read_at;
            if step.kind(ast) == SyntaxKind::CallExpression
                && let Some(member) = self.viewed_cast_member(value)
            {
                let member = skip_parentheses(ast, member);
                if self.is_class_method(member) {
                    continue;
                }
                let own = self.tested_type(member)?;
                if self.checker.get_non_nullable_type(own) == own {
                    continue;
                }
                // (Under a `!` inside the cast, `(d.m! as F)?.()`, the `!`
                // asserts the member's value, which the `?.` then finds:
                // the cast's call tests nothing, read at the cast's type.)
                if !self.cast_asserts_member(value) {
                    value = member;
                    read_at = member;
                }
            }
            let read = self.tested_type(read_at)?;
            let may_be_nullish = self.checker.get_non_nullable_type(read) != read;
            if !may_be_nullish {
                // A value TypeScript types as never nullish that is a read
                // that may find no value (row `missing-value`): its `?.`
                // tests it (INT-140, D-775).
                if !self.tests_missing_read(top, end, value, &mut takes_missing)? {
                    let absent = self.absent_at_a_holder(value);
                    if absent.is_some() && !self.tests_only_nullish(value)? {
                        held.extend(absent.map(|absent| (value, absent)));
                        held_alone = held_alone.saturating_add(1);
                        tested.push(Tested::Value(value));
                        if asserted {
                            marked.push(value);
                        }
                    }
                    continue;
                }
                // (Of an element beside a class's method, the call's dispatch
                // does, below.)
                if step.kind(ast) != SyntaxKind::CallExpression
                    || !self.calls_class_method_by_index(value)
                {
                    missing.push((value, step));
                    tested.push(Tested::Value(value));
                    held.extend(self.absent_at_a_holder(value).map(|absent| (value, absent)));
                    if asserted {
                        marked.push(value);
                    }
                    continue;
                }
            }
            // A call of a member some values of the receiver have as a
            // method and others hold in a field that may hold no function
            // (`h.at?.(1)` of an `h: { at?: F }`, which a string is a value
            // of, D-234): no value holds the method as a function to test,
            // so the call's dispatch tests the field where its group reads it
            // (I-349), and builds the rest of the chain where it calls one
            // (I-394).
            let values: Vec<Node> = tested
                .iter()
                .filter_map(|tested| match tested {
                    Tested::Value(value) => Some(*value),
                    Tested::Dispatched(_) => None,
                })
                .collect();
            if step.kind(ast) == SyntaxKind::CallExpression
                && self.dispatches_optional_call(step, &values)?
            {
                self.chains.dispatched.insert(step);
                if step != top {
                    tested.push(Tested::Dispatched(step));
                    if asserted {
                        marked.push(step);
                    }
                }
                continue;
            }
            tested.push(Tested::Value(value));
            if asserted {
                marked.push(value);
            }
            held.extend(self.absent_at_a_holder(value).map(|absent| (value, absent)));
            if may_be_nullish && !self.may_hold_undefined(read) && self.tested_value_may_miss(value)
            {
                missing_or_null.push((value, step));
            }
        }
        // (Each value of `missing` and of `held_alone` is one of `tested`, and
        // TypeScript tests each of `missing_or_null`.)
        let typescript_tests = tested.len() > missing.len().saturating_add(held_alone);
        if !typescript_tests {
            // No `?.` tests a value TypeScript's type of it says may be
            // nullish, so TypeScript widens no step by the chain's
            // `undefined` (`propagateOptionalTypeMarker` of a `wasOptional`
            // that is false): the type the flow walk was asked with is a
            // step's own (I-320).
            for step in steps {
                self.chains.declared.remove(step);
            }
        }
        if end == ChainEnd::Value && self.chains.dispatched.contains(&top) {
            self.chains.ended.insert(top);
        }
        if tested.is_empty() {
            return self.lower_untested_chain(top, end);
        }
        self.chains.asserted.extend(marked.iter().copied());
        missing.append(&mut missing_or_null);
        self.chains.missing.extend(missing.iter().copied());
        self.chains.held.extend(held.iter().copied());
        let lowered = self.segments(top, end, &tested);
        for node in &marked {
            self.chains.asserted.remove(node);
        }
        for (value, _) in &missing {
            self.chains.missing.remove(value);
        }
        for (value, _) in &held {
            self.chains.held.remove(value);
        }
        lowered
    }

    /// The held forms of the testing `?.`s of `tested` (of the chain of
    /// `steps` ending at `top`), at the current level, the first's value
    /// below every form ([`Self::lower_optional_chain`]). Where a call's
    /// `?.` of a member after the first (`a?.b.m?.()`) is called with its
    /// receiver, read inside the rest of the `?.` before it, that rest is
    /// the chain from the call's `?.` on, held there with the receiver it
    /// passes ([`Self::call_receiver`]); one before it gives `undefined`
    /// for the whole chain, as JavaScript skips it. Each such call nests
    /// the rest two levels deeper, as every held form does: bounded by the
    /// tree's height.
    fn segments(
        &mut self,
        top: Node,
        end: ChainEnd,
        tested: &[Tested],
    ) -> Step<(TypedExprKind, Type)> {
        // A dispatched call the chain goes on after: its dispatch, which
        // builds the rest (I-394).
        if let Some((&Tested::Dispatched(call), tail)) = tested.split_first() {
            return self.dispatched_link(top, end, call, tail);
        }
        // (The first value's receiver is held with it, below; a dispatched
        // call is held inside the rest of the `?.` before it, as the chain
        // from a call's `?.` that passes a receiver is.)
        let split = tested
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, tested)| match tested {
                Tested::Value(value) => self.call_receiver(*value).is_some(),
                Tested::Dispatched(_) => true,
            })
            .map(|(at, _)| at);
        let (head, tail) = match split {
            Some(at) => (
                tested.get(..at).unwrap_or_default(),
                tested.get(at..).unwrap_or_default(),
            ),
            None => (tested, &[][..]),
        };
        let head: Vec<Node> = head
            .iter()
            .filter_map(|tested| match tested {
                Tested::Value(value) => Some(*value),
                Tested::Dispatched(_) => None,
            })
            .collect();
        // A defence: `tested` is not empty (`chain_in`), and a split is
        // after its first value, the dispatched calls taken above.
        let (Some(&first), Some(&last_tested)) = (head.first(), head.last()) else {
            return Err(self.refuse_kind(top));
        };
        // Each held form is two levels above the next one in.
        let levels = u32::try_from(head.len())
            .unwrap_or(u32::MAX)
            .saturating_mul(SEGMENT_LEVELS);
        // A call's `?.` of a member (`o.m?.()`) is called with the
        // member's receiver as `this`, as JavaScript calls it: the receiver
        // is held first, and the member read off the held value
        // ([`Self::call_receiver`]).
        let receiver_node = self.call_receiver(first);
        let head = head.as_slice();
        // A variable the rest of the chain reads again is lowered where the
        // test reads it ([`NamedValue`]). Any other value the first `?.`
        // tests sits below every held form (the receiver it reads off
        // beside it).
        let mut value = match self.named_value(first)? {
            Some(named) => TestedValue::Named(named),
            None => {
                let (value, receiver) = self.descend(top, levels.saturating_sub(1), |lowerer| {
                    lowerer.chain_value(first, receiver_node)
                })?;
                TestedValue::Lowered(value, receiver)
            }
        };
        let mut above = levels;
        // Each `?.` but the last, whose rest ends at the next one's value.
        for (&tested, &last) in head.iter().zip(head.iter().skip(1)) {
            above = above.saturating_sub(SEGMENT_LEVELS);
            // A value TypeScript types as only `null` or `undefined` (a
            // binding an assignment of `undefined` narrowed) never reaches
            // the rest of its chain, which TypeScript reads at `never`: the
            // chain is the value, then what it gives where a `?.` finds
            // none.
            if self.tests_only_nullish(tested)? {
                let absent = self.absent_end(tested, end);
                return self.only_nullish_chain(top, absent, tested, value);
            }
            let recorded = self.raw_type(last)?;
            let ty = self.lower_type_at(recorded, last)?;
            // Where a `?.` that tests a read that may find no value
            // (`ChainState::missing`) finds none, the rest up to the next
            // `?.` is `undefined`, which that `?.` then tests, though
            // TypeScript's type of it has none. (So where a `?.` finds an
            // element that is none to TypeScript.)
            let ty = if self.chains.missing.contains_key(&tested)
                || self.chains.held.contains_key(&tested)
            {
                with_undefined(ty)
            } else {
                ty
            };
            let absent = self.absent_end(tested, ChainEnd::Value);
            let (kind, ty) = self.descend(top, above, |lowerer| {
                lowerer.held_segment(top, absent, tested, value, ty, |lowerer| {
                    lowerer.lower_expression(last)
                })
            })?;
            let span = self.span(last)?;
            value = TestedValue::Lowered((self.push_expr(kind, span, ty.clone())?, ty), None);
        }
        // The last `?.`, whose rest ends the chain (or is the chain from a
        // call's `?.` that passes a receiver on), at the chain's level.
        if self.tests_only_nullish(last_tested)? {
            let absent = self.absent_end(last_tested, end);
            return self.only_nullish_chain(top, absent, last_tested, value);
        }
        let ty = match end {
            ChainEnd::Value | ChainEnd::Asserted => self.chain_type(top)?,
            ChainEnd::Delete => Type::Boolean,
        };
        let absent = self.absent_end(last_tested, end);
        self.held_segment(top, absent, last_tested, value, ty, |lowerer| {
            if tail.is_empty() {
                return lowerer.lower_chain_end_value(top, end);
            }
            // The `Ternary`'s branch, a level below the rest's own level,
            // as `lower_chain_end_value` enters it.
            lowerer.enter(top)?;
            let nested = lowerer.segments(top, end, tail);
            lowerer.leave();
            let (kind, ty) = nested?;
            let span = lowerer.span(top)?;
            Ok((lowerer.push_expr(kind, span, ty.clone())?, ty))
        })
    }

    /// The chain that ends at `top` whose `?.` tests `value`, of `tested`, which
    /// is only ever nullish: [`Self::absent_chain`], or, of a read that may
    /// find no value which TypeScript types `never`, [`Self::missing_chain`].
    fn only_nullish_chain(
        &mut self,
        top: Node,
        end: ChainEnd,
        tested: Node,
        value: TestedValue,
    ) -> Step<(TypedExprKind, Type)> {
        let value = self.only_nullish_value(top, tested, value)?;
        let recorded = self.tested_type(tested)?;
        let is_never = self.checker.ty(recorded).flags.intersects(TypeFlags::NEVER);
        match self.chains.missing.get(&tested).copied() {
            Some(step) if end == ChainEnd::Value && is_never => {
                self.missing_chain(top, (tested, step), value.0)
            }
            Some(_) => {
                self.missing_facts.taken.insert(value.0);
                self.absent_chain(top, end, value)
            }
            None => self.absent_chain(top, end, value),
        }
    }

    /// The chain that ends at `top` whose `?.`, of the step `step`, tests
    /// `value`, of `tested`: a read that may find no value, and which
    /// TypeScript types `never` past a check of it (`v?.[0]` of a `const v =
    /// xs[5]` where `v === undefined`, I-920). `Sequence { const #any_n =
    /// value; #any_n === undefined ? #missing_n : undefined! }`: the missing
    /// value there, which each use decides as the read's
    /// ([`Self::missing_value`]), and no element of a value found after
    /// all, of which TypeScript has no type.
    fn missing_chain(
        &mut self,
        top: Node,
        (tested, step): (Node, Node),
        value: ExprId,
    ) -> Step<(TypedExprKind, Type)> {
        self.missing_facts.taken.insert(value);
        let span = self.span(tested)?;
        let name = self.temporary(super::ruled_out::ANY_TEMPORARY, span);
        let held = Temporary {
            name: name.clone(),
            ty: Type::Never,
        };
        self.enter(top)?;
        let built = self
            .declare_held(
                span,
                &Temporary {
                    name,
                    ty: Type::Unknown,
                },
                value,
            )
            .and_then(|declared| Ok((declared, self.missing_or_unread(top, step, span, &held)?)));
        self.leave();
        let (declared, result) = built?;
        let stmts = vec![declared];
        Ok((TypedExprKind::Sequence { stmts, result }, Type::Never))
    }

    /// The `Ternary` of [`Self::missing_chain`] on its held value `held`, at the
    /// current level.
    fn missing_or_unread(
        &mut self,
        top: Node,
        step: Node,
        span: Span,
        held: &Temporary,
    ) -> Step<ExprId> {
        self.enter(top)?;
        let undefined = (TypedExprKind::Undefined, Type::Undefined);
        let parts = self
            .equals_absent(top, span, undefined, &mut |lowerer| {
                lowerer.read_temporary(span, held)
            })
            .and_then(|cond| {
                // (The tested value itself, which the back end follows from the
                // read that found none. Its declaration is a level of its own.)
                let name_span = self.span(step.question_dot_token(self.ast))?;
                self.enter(top)?;
                let then_ = self.missing_value(top, (span, name_span), &Type::Never, |lowerer| {
                    lowerer.read_temporary(span, held)
                });
                self.leave();
                let then_ = then_?;
                let (unread, ty) = self.unreached_read(top)?;
                let else_ = self.push_expr(unread, span, ty)?;
                Ok(TypedExprKind::Ternary { cond, then_, else_ })
            });
        self.leave();
        self.push_expr(parts?, span, Type::Never)
    }

    /// The value `value` of `tested`, which a `?.` of the chain ending at
    /// `top` tests and which is only ever nullish, lowered for
    /// [`Self::absent_chain`]: a variable read again ([`NamedValue`]) is
    /// lowered here, a level below `top`, where the `EffectThen` takes it.
    fn only_nullish_value(
        &mut self,
        top: Node,
        tested: Node,
        value: TestedValue,
    ) -> Step<(ExprId, Type)> {
        match value {
            TestedValue::Lowered(value, _) => Ok(value),
            TestedValue::Named(_) => {
                self.descend(top, 1, |lowerer| lowerer.lower_expression(tested))
            }
        }
    }

    /// The variable `tested` the first `?.` of a chain tests, where the
    /// rest of the chain reads it again for the value ([`NamedValue`]);
    /// `None` for any other value, which a temporary holds: a value that
    /// is no name, or a read that may find no value (`ChainState::missing`,
    /// whose missing value the held form names), a name of no variable of
    /// the script (one of the global scope, a variable a closure reads
    /// before its declaration), a guarded local's use (`guarded`), a read
    /// the checker narrowed, or a variable that is no constant reference.
    fn named_value(&mut self, tested: Node) -> Step<Option<NamedValue>> {
        if tested.kind(self.ast) != SyntaxKind::Identifier
            || self.chains.missing.contains_key(&tested)
            || self.chains.held.contains_key(&tested)
        {
            return Ok(None);
        }
        let Some(symbol) = self.expression_facts(tested).and_then(|facts| facts.symbol) else {
            return Ok(None);
        };
        let Some(binding) = self.binding(symbol).cloned() else {
            return Ok(None);
        };
        if self.use_guard(tested).is_some()
            || self.narrowed_to(tested)?.is_some()
            || !self.checker.is_constant_reference(tested)
        {
            return Ok(None);
        }
        let ident = self.ident(tested)?;
        let (read, ty, root) = match binding {
            Binding::Local(ty, scope) => local_read(ident, Type::clone(&ty), scope),
            Binding::Global(mangled, ty) => global_read(ident, mangled, ty),
            Binding::Function(_) => return Ok(None),
        };
        Ok(Some(NamedValue { read, ty, root }))
    }

    /// The type of the chain that ends at `top` in its value: TypeScript's.
    /// A chain that ends in a read at its access's constraint (`t?.[k]` of
    /// a `K extends "size"`, I-442) is of the constraint of its type.
    fn chain_type(&mut self, top: Node) -> Step<Type> {
        let recorded = self.raw_type(top)?;
        // A chain TypeScript narrowed to `never` by a check of the same
        // reference (`v?.x === undefined && (v?.x ?? 7)`), at a check of
        // its own: its value there is the missing one, `undefined`, which
        // the check takes (row `missing-value`, I-669).
        if self.checker.ty(recorded).flags.intersects(TypeFlags::NEVER) && self.is_at_check(top) {
            return Ok(Type::Undefined);
        }
        let recorded = if self.chain_end_read_at_constraint(top) {
            let bound = self.checker.get_base_constraint_of_type(recorded);
            if bound.is_nil() {
                return Err(self.refuse_kind(top));
            }
            bound
        } else {
            recorded
        };
        self.lower_type_at(recorded, top)
    }

    /// What the chain gives where the `?.` that tests `tested` (a value, or
    /// a dispatched call) finds no value: the asserted end's, inside an
    /// asserted member's chain (`ChainState::asserted`, I-438), else `end`.
    fn absent_end(&self, tested: Node, end: ChainEnd) -> ChainEnd {
        if self.chains.asserted.contains(&tested) {
            ChainEnd::Asserted
        } else {
            end
        }
    }

    /// The dispatched call `call` of a chain ending at `top` that the chain
    /// goes on after (I-394), at the current level: the call's dispatch,
    /// whose branch that calls a function holds the call's value and builds
    /// the rest of the chain, whose `?.`s test `tail`, on it
    /// ([`Self::continue_after_call`]); where no group holds a function the
    /// dispatch gives `undefined`, as JavaScript skips the rest of the
    /// chain. The dispatch is of the chain's type.
    fn dispatched_link(
        &mut self,
        top: Node,
        end: ChainEnd,
        call: Node,
        tail: &[Tested],
    ) -> Step<(TypedExprKind, Type)> {
        let ty = match end {
            ChainEnd::Value | ChainEnd::Asserted => {
                let recorded = self.raw_type(top)?;
                self.lower_type_at(recorded, top)?
            }
            ChainEnd::Delete => Type::Boolean,
        };
        let absent = self.absent_end(call, end);
        self.chains.links.insert(
            call,
            Link {
                top,
                end,
                absent,
                tail: tail.to_vec(),
                ty,
            },
        );
        let lowered = self.lower_chain_step(call);
        let left = self.chains.links.remove(&call);
        let lowered = lowered?;
        // A defence: a dispatched call's route is its dispatch, which takes
        // the rest.
        if left.is_some() {
            return Err(self.refuse_kind(call));
        }
        Ok(lowered)
    }

    /// The rest of the chain after the dispatched call `call` (`link`), in
    /// its dispatch's branch that calls a function, at the current level:
    /// the call's value `value` (of its type `call_ty`) held after `stmts`
    /// (`#called_n`), then the rest, which reads it as it is where its route
    /// reads `call` (a level below), as a chain's held value is read: the
    /// rest's value and type.
    pub(super) fn continue_after_call(
        &mut self,
        call: Node,
        (value, call_ty): (ExprId, &Type),
        stmts: &mut Vec<StmtId>,
        link: Link,
    ) -> Step<(ExprId, Type)> {
        let span = self.span(call)?;
        let name = self.temporary(CALLED_TEMPORARY, span);
        stmts.push(self.push_stmt(
            TypedStmtKind::Const {
                name: name.clone(),
                ty: call_ty.clone(),
                value,
                doc: None,
            },
            span,
        )?);
        let scope = self.current_scope();
        self.chains.holes.push(Hole {
            node: call,
            held: Held::Plain(Temporary {
                name,
                ty: call_ty.clone(),
            }),
            scope,
            view: call_ty.clone(),
            reads: 0,
            receiver: None,
        });
        let Link { top, end, tail, .. } = link;
        let built = if tail.is_empty() {
            self.lower_chain_end_value(top, end)
        } else {
            self.enter(top).and_then(|()| {
                let nested = self.segments(top, end, &tail);
                self.leave();
                let (kind, ty) = nested?;
                Ok((self.push_expr(kind, span, ty.clone())?, ty))
            })
        };
        let hole = self.chains.holes.pop();
        let rest = built?;
        // (Read once, as a held value is; one never read is a placeholder's,
        // an error inside the rest covering it: `with_hole`.)
        let reads = hole.map_or(0, |hole| hole.reads);
        if reads == 0 && self.covering().is_within(self.span(top)?) {
            return Err(Stop::Covered);
        }
        // A defence: no route reads it twice, nor never with no error.
        if reads != 1 {
            return Err(self.refuse_kind(call));
        }
        Ok(rest)
    }

    /// The value `first` a chain's first `?.` tests, at the current level:
    /// with `receiver`, the receiver of the member it reads (a call's `?.`,
    /// [`Self::call_receiver`]), held before it (`#object_n`, which the
    /// member's route reads, `member_writes`' held operands): the value,
    /// and the receiver's declaration and temporary.
    fn chain_value(
        &mut self,
        first: Node,
        receiver: Option<Node>,
    ) -> Step<((ExprId, Type), Option<HeldReceiver>)> {
        let Some(receiver) = receiver else {
            return Ok((self.lower_expression(first)?, None));
        };
        let mut stmts = Vec::with_capacity(1);
        let mark = self.held_operands.len();
        let held = self
            .hold_operand(receiver, super::member_writes::OBJECT_TEMPORARY, &mut stmts)
            .and_then(|()| self.lower_expression(first));
        let temporary = self.held_operands.get(mark).map(|(_, held)| held.clone());
        self.held_operands.truncate(mark);
        let value = held?;
        // A defence: the hold declares one temporary.
        let ([declared], Some(temporary)) = (stmts.as_slice(), temporary) else {
            return Err(self.refuse_kind(receiver));
        };
        // A receiver the checker typed through its error recovery (a
        // placeholder, INT-026): its error covers the chain.
        if temporary.ty == Type::Error {
            return Err(Stop::Covered);
        }
        Ok((value, Some((*declared, temporary))))
    }

    /// The receiver to hold of the call's `?.` whose value is `first`, a
    /// tested value of the chain (the call is its parent, out of
    /// parentheses), where that is a member
    /// read (`o.m?.()`, `o[k]?.()`; through a `satisfies` or a cast to its
    /// own type too): its receiver (parentheses skipped); `None` for any
    /// other; for a receiver that has no value to hold: a namespace's
    /// object (`kit.f?.()` of an `import * as kit`, a namespace of the
    /// global scope, by its symbol or its type, which the member's route
    /// names, so that holding it would read it as a value, CD-018), a class
    /// named for its static member (`C.sf?.()`) or a class's `this` in its
    /// static member (`names_class`, `this_of_class`; a static field's
    /// function reads no `this` a call could pass, as a static method that
    /// reads it is O-157's error read as a value); for `super` (a defence:
    /// its optional method the chain calls plainly, and its field is the
    /// pin's TS2855); and for a member that ends a chain of its own in
    /// parentheses (`(a?.b.m)?.()`, whose receiver is read inside that
    /// chain: I-346). A package's value (`kit.tool.maybe?.()`) is held and
    /// passed, as JavaScript passes it.
    fn call_receiver(&mut self, first: Node) -> Option<Node> {
        let ast = self.ast;
        let mut written = first;
        // Up the parentheses and instantiation expressions around it
        // (`(o.f<number>)?.(4)`, which JavaScript calls as `(o.f)?.(4)`),
        // and the casts of a member a call through them tests (`(a.m as F |
        // undefined)?.(3)`, I-415, `chain_in`): bounded by the source's size.
        loop {
            let parent = written.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression => written = parent,
                SyntaxKind::ExpressionWithTypeArguments
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
                    if parent.expression(ast) == written =>
                {
                    written = parent;
                }
                _ => break,
            }
        }
        // A tested value whose parent (out of parentheses) is a call is that
        // `?.` call's callee (`chain_in`); its other parents are a member's
        // `?.` (`o?.m`, `o?.[k]`).
        let call = written.parent(ast);
        if call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        // A member under a `satisfies` or a cast is the member, as for any
        // call (I-309, I-340): JavaScript erases them and passes its
        // receiver.
        let mut member = first;
        // Down the source: bounded by its size.
        while let Some(operand) = self.callee_wrapper_operand(member) {
            member = skip_parentheses(ast, operand);
        }
        if !matches!(
            member.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) || (is_optional_chain(ast, member) && !self.chains.routed.contains(&member))
        {
            return None;
        }
        let receiver = skip_parentheses(ast, member.expression(ast));
        if receiver.kind(ast) == SyntaxKind::SuperKeyword
            || self.is_namespace_receiver(receiver)
            || self.names_class(receiver)
            || (receiver.kind(ast) == SyntaxKind::ThisKeyword
                && matches!(self.this_of_class(receiver), Some(Err(_))))
        {
            return None;
        }
        Some(receiver)
    }

    /// Whether the call `call` that ends a chain is one whose `?.` its
    /// dispatch tests ([`Lowerer::is_optional_dispatched_call`]), its
    /// receiver read as the rest of the chain reads it: where an earlier
    /// `?.` of the chain tests the receiver (`h?.at?.(1)`, `x.h?.at?.(1)`;
    /// one of `tested`), without its `null` and `undefined`, as the hole
    /// that holds it reads it (`with_hole`).
    fn dispatches_optional_call(&mut self, call: Node, tested: &[Node]) -> Step<bool> {
        let ast = self.ast;
        let mut callee = skip_parentheses(ast, call.expression(ast));
        // (Under a `satisfies` or a cast to its own type, or a cast the
        // call steps through to its member, I-395. Down the source:
        // bounded by its size.)
        while let Some(operand) = self
            .transparent_operand(callee)
            .or_else(|| self.viewed_cast_member(callee))
        {
            callee = skip_parentheses(ast, operand);
        }
        let receiver = match callee.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                skip_parentheses(ast, callee.expression(ast))
            }
            _ => return Ok(false),
        };
        if !tested.contains(&receiver) {
            return Ok(self.is_optional_dispatched_call(call));
        }
        let read = self.tested_type(receiver)?;
        let view = self.checker.get_non_nullable_type(read);
        let before = self.chains.types.insert(receiver, view);
        let dispatched = self.is_optional_dispatched_call(call);
        match before {
            Some(before) => {
                self.chains.types.insert(receiver, before);
            }
            None => {
                self.chains.types.remove(&receiver);
            }
        }
        Ok(dispatched)
    }

    /// The member that ends a chain of its own in parentheses, called by
    /// the `?.` of `step` (`(a?.b.m)?.()`, I-346; under a `satisfies` or a
    /// cast, which the call's route steps through, too): JavaScript's
    /// parentheses keep the reference, so the call passes the member's
    /// receiver as `this`, and where the inner chain finds no value its
    /// `undefined` makes the call's `?.` give `undefined` too, as
    /// `a?.b.m?.()` does. The call's chain continues the inner one, whose
    /// steps and held values it routes, so that the call reads the
    /// receiver the chain holds for it ([`Self::call_receiver`]). Where
    /// `asserting` (the chain's end), the member under `!` too, whose
    /// call, `?.` or plain (`(a?.b.m!)(…)`), continues the chain the same
    /// way, its member read as the call's property read, and where the
    /// inner chain finds no value the `!` throws (O-42, I-396): the member
    /// and `true` then ([`ChainEnd::Asserted`]). A `satisfies` or a cast to
    /// its own type is no node of the tree: the call's `?.` tests the
    /// member's own read, at its step's type (`wrapped_step`), not
    /// TypeScript's record of the wrapper, which the inner chain's
    /// `undefined` widens. `None` for any other step.
    fn parenthesized_member_chain(&mut self, step: Node, asserting: bool) -> Option<(Node, bool)> {
        let ast = self.ast;
        if step.kind(ast) != SyntaxKind::CallExpression
            || (step.question_dot_token(ast).is_nil() && !asserting)
        {
            return None;
        }
        let callee = step.expression(ast);
        if callee.kind(ast) != SyntaxKind::ParenthesizedExpression {
            return None;
        }
        let mut member = skip_parentheses(ast, callee);
        let mut asserted = false;
        // Down the source: bounded by its size.
        loop {
            if let Some(operand) = self.callee_wrapper_operand(member) {
                member = skip_parentheses(ast, operand);
                continue;
            }
            if asserting
                && member.kind(ast) == SyntaxKind::NonNullExpression
                && !is_optional_chain(ast, member)
            {
                asserted = true;
                member = skip_parentheses(ast, member.expression(ast));
                continue;
            }
            break;
        }
        if !matches!(
            member.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) || !is_optional_chain(ast, member)
        {
            return None;
        }
        // A plain call of a chain of no `!`, `(a?.b.m)(…)`, is the pin's
        // TS2722 error where the chain may find no value: in a program
        // with that error (never run, INT-026), the call its fix writes,
        // `(a?.b.m!)(…)`, so that what is refused of it is what stays
        // refused once the error is fixed (I-436, I-455). Otherwise (no
        // `?.` that may find no value) no chain of its own.
        if step.question_dot_token(ast).is_nil() && !asserted {
            // (A span that does not fit its file is no error here: the
            // call's own route takes the same span and propagates its
            // failure.)
            let reported = self
                .span(callee)
                .is_ok_and(|span| self.covering().is_nullish_call_at(span));
            if !reported {
                return None;
            }
            asserted = true;
        }
        Some((member, asserted))
    }

    /// The operand of `node` where it wraps a call's callee as JavaScript
    /// erases it, keeping the member's receiver: a `satisfies`, a cast
    /// (to its own type, which is no node of the tree, or to another, I-340)
    /// and parentheses inside them; `None` for any other.
    fn callee_wrapper_operand(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::SatisfiesExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            // (An instantiation expression too, `(o?.g<string>)?.("s")`,
            // I-395.)
            | SyntaxKind::ExpressionWithTypeArguments => Some(node.expression(ast)),
            _ => None,
        }
    }

    /// Whether the receiver `receiver` is a namespace's object, by the
    /// symbol the checker resolved it to (`Math`, `JSON`, `kit`) or by its
    /// type's (`(g(), Math)`, `Temporal.Now`).
    fn is_namespace_receiver(&mut self, receiver: Node) -> bool {
        // (A defence: the checker records every receiver it checks, each
        // with a type.)
        let Some(facts) = self.expression_facts(receiver) else {
            return false;
        };
        let (symbol, ty) = (facts.symbol, facts.ty);
        if symbol.is_some_and(|symbol| self.is_namespace_object(symbol)) {
            return true;
        }
        if ty.is_nil() {
            return false;
        }
        let of_type = self.checker.ty(ty).symbol;
        !of_type.is_nil() && self.is_namespace_object(of_type)
    }

    /// The receiver held for the call `callee` of a chain's `?.`
    /// (`o.m?.()`), where `callee` is the value it tests
    /// ([`Self::call_receiver`]).
    pub(super) fn chain_hole_receiver(&self, callee: Node) -> Option<Temporary> {
        self.chains
            .holes
            .iter()
            .rev()
            .find(|hole| hole.node == callee)
            .and_then(|hole| hole.receiver.clone())
    }

    /// The held form of the testing `?.` of `tested`, whose held value is
    /// `value`, of the type `ty`, at the current level, the rest of the
    /// chain built by `rest` a level below it (where the `Ternary` takes
    /// it): `Sequence { const #chain_n = value; #chain_n === undefined ?
    /// undefined : rest }`. `node` is the node the levels are counted at.
    fn held_segment(
        &mut self,
        node: Node,
        end: ChainEnd,
        tested: Node,
        value: TestedValue,
        ty: Type,
        rest: impl FnOnce(&mut Self) -> Step<(ExprId, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let ((value, value_ty), receiver) = match value {
            TestedValue::Lowered(value, receiver) => (value, receiver),
            TestedValue::Named(named) => {
                return self.named_segment(node, end, tested, named, ty, rest);
            }
        };
        let HeldParts {
            span,
            read,
            view,
            absent,
            temporary,
        } = self.held_parts(tested, &value_ty)?;
        // The held value's declaration and the `Ternary` are a level
        // below the form; the test and the branches two.
        self.enter(node)?;
        let built = self
            .declare_held(span, &temporary, value)
            .and_then(|declared| {
                let test = self.chain_nullish_test(node, span, &temporary, absent)?;
                let absent = self.absent_value(node, span, &ty, end, tested)?;
                let held = receiver.as_ref().map(|(_, held)| held.clone());
                let present = self.with_hole(
                    node,
                    tested,
                    read,
                    (Held::Viewed(temporary), held),
                    view,
                    rest,
                )?;
                let otherwise = self.push_expr(
                    TypedExprKind::Ternary {
                        cond: test,
                        then_: absent,
                        else_: present,
                    },
                    span,
                    ty.clone(),
                )?;
                Ok((declared, otherwise))
            });
        self.leave();
        let (declared, result) = built?;
        // The receiver's declaration first: JavaScript evaluates it before
        // it reads the member.
        let stmts = match receiver {
            Some((held, _)) => vec![held, declared],
            None => vec![declared],
        };
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// [`Self::held_segment`] of a variable read again ([`NamedValue`]):
    /// `variable === undefined ? undefined : rest`, the test reading the
    /// variable, the rest reading it again narrowed to the value without
    /// `null` and `undefined`, as it reads a held value. Its parts are built
    /// at the levels of the held form's, whose `Sequence` this form has
    /// not: the measure counts one level more than the tree has.
    fn named_segment(
        &mut self,
        node: Node,
        end: ChainEnd,
        tested: Node,
        named: NamedValue,
        ty: Type,
        rest: impl FnOnce(&mut Self) -> Step<(ExprId, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(tested)?;
        let recorded = self.tested_type(tested)?;
        let read = self.checker.get_non_nullable_type(recorded);
        let view = self.lower_type_at(read, tested)?;
        let absent = self.absent_kinds(recorded, &named.ty);
        self.enter(node)?;
        let built = self
            .named_test(node, span, tested, &named, absent)
            .and_then(|test| {
                let absent = self.absent_value(node, span, &ty, end, tested)?;
                let present = self.with_hole(
                    node,
                    tested,
                    read,
                    (Held::Variable(named), None),
                    view,
                    rest,
                )?;
                Ok((test, absent, present))
            });
        self.leave();
        let (cond, then_, else_) = built?;
        Ok((TypedExprKind::Ternary { cond, then_, else_ }, ty))
    }

    /// The test of a variable read again ([`NamedValue`]), a level below
    /// the current one, as [`Self::chain_nullish_test`] tests a held value:
    /// the first read is the variable's own lowering, which notes what the
    /// tree cannot tell of it as a held value's lowering does; another is
    /// its plain read again.
    fn named_test(
        &mut self,
        node: Node,
        span: Span,
        tested: Node,
        named: &NamedValue,
        absent: Absent,
    ) -> Step<ExprId> {
        let mut first = Some(tested);
        let mut read = |lowerer: &mut Self| match first.take() {
            Some(tested) => lowerer.lower_expression(tested).map(|(read, _)| read),
            None => lowerer.push_expr(named.read.clone(), span, named.ty.clone()),
        };
        self.enter(node)?;
        let built = self.nullish_test_at(node, span, absent, &mut read);
        self.leave();
        built
    }

    /// The checker's type of a value of the type `ty` where it is present:
    /// less `null`, `undefined` and `void`, which the checker keeps past a
    /// test for `undefined` (row `void-member-narrowing`) and whose value the
    /// held form tests as `undefined`.
    pub(super) fn present_type(&mut self, ty: TypeId) -> TypeId {
        let present = self.checker.get_non_nullable_type(ty);
        let void = self.checker.void_type;
        self.checker.remove_type(present, void)
    }

    /// What a held form of the value of `tested` (lowered at the tree
    /// type `value_ty`) holds and tests: its span, the checker's type it
    /// is read at past the test (without `null` and `undefined`) and its
    /// tree type, the absent values it is tested for, and the temporary
    /// it is held in. A value the checker typed through its error recovery
    /// (a placeholder, INT-026) has nothing to test: its error covers the
    /// form.
    fn held_parts(&mut self, tested: Node, value_ty: &Type) -> Step<HeldParts> {
        if *value_ty == Type::Error {
            return Err(Stop::Covered);
        }
        let span = self.span(tested)?;
        let recorded = self.tested_type(tested)?;
        let read = self.present_type(recorded);
        let view = self.lower_type_at(read, tested)?;
        // A read that may find no value (`ChainState::missing`) is held
        // with room for the `undefined` it is where it finds none (row
        // `missing-value`), which takes it so.
        let held_ty = if self.chains.missing.contains_key(&tested) {
            with_undefined(value_ty.clone())
        } else {
            value_ty.clone()
        };
        let held_ty = match self.chains.held.get(&tested) {
            Some(absent) => absent.with_kinds(held_ty),
            None => held_ty,
        };
        let absent = self.absent_kinds(recorded, &held_ty);
        let name = self.temporary(CHAIN_TEMPORARY, span);
        Ok(HeldParts {
            span,
            read,
            view,
            absent,
            temporary: Temporary { name, ty: held_ty },
        })
    }

    /// The declaration of the held value `value` in `temporary`, at the
    /// current level.
    fn declare_held(&mut self, span: Span, temporary: &Temporary, value: ExprId) -> Step<StmtId> {
        self.push_stmt(
            TypedStmtKind::Const {
                name: temporary.name.clone(),
                ty: temporary.ty.clone(),
                value,
                doc: None,
            },
            span,
        )
    }

    /// The value of `tested`, of a type that may be `null` or `undefined`
    /// (or `void`), held as a chain's `?.` holds the value it tests
    /// ([`Self::held_segment`]), at the level of `node`: the held value
    /// itself where it is absent, each absent kind it may be tested in
    /// turn (`null` first, then `undefined`: JavaScript gives the value
    /// as it is), and otherwise `present`, built of the held read
    /// ([`Self::chain_hole_read`] of `tested`); of the type `ty` (an
    /// instantiation expression of a generic function value that may be
    /// absent, `generic_values`, I-395, I-414). `tested` is lowered two
    /// levels below `node`, as a held form's value is; the levels of the
    /// rest are [`Self::held_segment`]'s, each later test's `Ternary` a
    /// level below the one before it.
    pub(super) fn lower_held_present(
        &mut self,
        node: Node,
        tested: Node,
        ty: Type,
        present: impl FnOnce(&mut Self) -> Step<(ExprId, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let (value, value_ty) = self.descend(node, SEGMENT_LEVELS, |lowerer| {
            lowerer.lower_expression(tested)
        })?;
        let parts = self.held_parts(tested, &value_ty)?;
        let kinds: Vec<(TypedExprKind, Type)> = [
            parts
                .absent
                .null
                .then_some((TypedExprKind::Null, Type::Null)),
            parts
                .absent
                .undefined
                .then_some((TypedExprKind::Undefined, Type::Undefined)),
        ]
        .into_iter()
        .flatten()
        .collect();
        // A defence: the value's type holds `null` or `undefined`, which
        // `getNonNullableType` removed.
        if kinds.is_empty() {
            return Err(self.refuse_kind(tested));
        }
        let span = parts.span;
        self.enter(node)?;
        let built = self
            .declare_held(span, &parts.temporary, value)
            .and_then(|declared| {
                let result = self.kept_branches(node, tested, parts, &kinds, &ty, present)?;
                Ok((declared, result))
            });
        self.leave();
        let (declared, result) = built?;
        Ok((
            TypedExprKind::Sequence {
                stmts: vec![declared],
                result,
            },
            ty,
        ))
    }

    /// The branches of [`Self::lower_held_present`] at the current level:
    /// `Ternary { #chain_n === <absent>, <absent>, <the rest> }` for the
    /// first of `kinds` (its test and its absent value a level below), the
    /// rest the same of the others a level below, and the last rest
    /// `present` at the current level, with the held value as the hole it
    /// reads, as [`Self::held_segment`] builds its rest.
    fn kept_branches(
        &mut self,
        node: Node,
        tested: Node,
        parts: HeldParts,
        kinds: &[(TypedExprKind, Type)],
        ty: &Type,
        present: impl FnOnce(&mut Self) -> Step<(ExprId, Type)>,
    ) -> Step<ExprId> {
        let Some(((kind, kind_ty), others)) = kinds.split_first() else {
            return self.with_hole(
                node,
                tested,
                parts.read,
                (Held::Viewed(parts.temporary), None),
                parts.view,
                present,
            );
        };
        let span = parts.span;
        let held = parts.temporary.clone();
        let test = self.enter(node).and_then(|()| {
            let test = self.equals_absent(
                node,
                span,
                (kind.clone(), kind_ty.clone()),
                &mut |lowerer: &mut Self| lowerer.read_temporary(span, &held),
            );
            self.leave();
            test
        })?;
        let absent = self.enter(node).and_then(|()| {
            let absent = self.push_expr(kind.clone(), span, kind_ty.clone());
            self.leave();
            absent
        })?;
        let rest = if others.is_empty() {
            self.kept_branches(node, tested, parts, others, ty, present)?
        } else {
            self.enter(node)?;
            let rest = self.kept_branches(node, tested, parts, others, ty, present);
            self.leave();
            rest?
        };
        self.push_expr(
            TypedExprKind::Ternary {
                cond: test,
                then_: absent,
                else_: rest,
            },
            span,
            ty.clone(),
        )
    }

    /// `rest`, at the current level, with `tested`'s value held
    /// in `temporary` and read through `view` ([`Self::chain_hole_read`]),
    /// and read by its routes at `read`, the checker's type of it without
    /// `null` and `undefined`.
    fn with_hole(
        &mut self,
        node: Node,
        tested: Node,
        read: TypeId,
        (held, receiver): (Held, Option<Temporary>),
        view: Type,
        rest: impl FnOnce(&mut Self) -> Step<(ExprId, Type)>,
    ) -> Step<ExprId> {
        let before = self.chains.types.insert(tested, read);
        let scope = self.current_scope();
        self.chains.holes.push(Hole {
            node: tested,
            held,
            scope,
            view,
            reads: 0,
            receiver,
        });
        let built = rest(self);
        let hole = self.chains.holes.pop();
        match before {
            Some(before) => {
                self.chains.types.insert(tested, before);
            }
            None => {
                self.chains.types.remove(&tested);
            }
        }
        let (present, _) = built?;
        // The rest reads the held value once, where its route reads the
        // value the `?.` tests (every route lowers its receiver). One that
        // read it never is a placeholder's: an error inside the chain
        // replaced the step that reads it (`o?.m("s").toFixed()`, TS2345 at
        // the argument), which covers the chain (INT-026).
        let reads = hole.map_or(0, |hole| hole.reads);
        if reads == 0 && self.covering().is_within(self.span(node)?) {
            return Err(Stop::Covered);
        }
        // A defence: no route reads it twice, nor never with no error.
        if reads != 1 {
            return Err(self.refuse_kind(tested));
        }
        Ok(present)
    }

    /// Whether `node` is the value a testing `?.` of a chain being lowered
    /// holds.
    pub(super) fn is_chain_hole(&self, node: Node) -> bool {
        self.chains.holes.iter().any(|hole| hole.node == node)
    }

    /// The read of the held value of the chain `node` is the tested value
    /// of, where its rest reads it: the temporary viewed as the value
    /// without `null` and `undefined`, at the current level (the read a
    /// level below the view); `None` where `node` is no such value.
    pub(super) fn chain_hole_read(&mut self, node: Node) -> Option<Step<(ExprId, Type)>> {
        let hole = self
            .chains
            .holes
            .iter_mut()
            .rev()
            .find(|hole| hole.node == node)?;
        hole.reads = hole.reads.saturating_add(1);
        let (held, view, scope) = (hole.held.clone(), hole.view.clone(), hole.scope);
        Some(self.read_hole(node, held, view, scope))
    }

    /// The read of the hole of `node`, held as `held`, in the scope
    /// `scope`, at the current level: a dispatched call's temporary as it
    /// is; else the temporary, or the variable read again, viewed as
    /// `view` (the read a level below the view).
    fn read_hole(
        &mut self,
        node: Node,
        held: Held,
        view: Type,
        scope: ScopeId,
    ) -> Step<(ExprId, Type)> {
        let span = self.span(node)?;
        let (read, read_ty, root) = match held {
            Held::Plain(temporary) => {
                self.enter(node)?;
                let read = self.read_temporary(span, &temporary);
                self.leave();
                return Ok((read?, temporary.ty));
            }
            Held::Viewed(temporary) => (
                TypedExprKind::LocalRef {
                    ident: Ident {
                        name: temporary.name.name.clone(),
                        span,
                    },
                    boxed: false,
                },
                temporary.ty,
                BindingId::Local {
                    name: temporary.name.name,
                    decl_scope: scope,
                },
            ),
            Held::Variable(named) => (named.read, named.ty, named.root),
        };
        self.enter(node)?;
        let narrowed = self.enter(node).and_then(|()| {
            let narrowed = self.wrap_narrowed(node, read, read_ty, view, ReferencePath::root(root));
            self.leave();
            narrowed
        });
        self.leave();
        let (kind, ty) = narrowed?;
        let id = self.push_expr(kind, span, ty.clone())?;
        Ok((id, ty))
    }

    /// The type of the step `step`'s own read, which TypeScript's record of
    /// the step widens by the chain's `undefined`
    /// (`propagateOptionalTypeMarker`): inside the chain, by its optional
    /// type marker (`removeOptionalTypeMarker` takes it out); at the end of
    /// a chain (`isOutermostOptionalChain`), by `undefined` itself
    /// (`getOptionalType`), which is the read's own where the read's type
    /// before narrowing holds it, and is taken out otherwise (narrowing
    /// adds no `undefined` to a type). An element's read and a read
    /// through an index signature keep it: the back end decides such a read
    /// of a missing key by the type it is read at (row `missing-value`),
    /// and the chain's `undefined` is TypeScript's type at that use, which
    /// gives `undefined` there, as JavaScript does. So does a step the next
    /// `?.` of the chain that ends at `top` tests, of a type parameter whose
    /// constraint holds `undefined` (I-1615).
    fn step_read_type(&mut self, step: Node, top: Node) -> Step<TypeId> {
        let recorded = self.raw_type(step)?;
        if !is_outermost_optional_chain(self.ast, step) {
            return Ok(self.checker.remove_optional_type_marker(recorded));
        }
        if self.may_miss(step) {
            if let Some(declared) = self
                .checker
                .typed_facts()
                .expression(step)
                .and_then(|facts| facts.declared)
            {
                let widened = self.checker.get_optional_type(declared, false);
                self.chains.declared.insert(step, widened);
            }
            return Ok(recorded);
        }
        let holds_undefined = match self.unnarrowed_step_type(step)? {
            Some(unnarrowed) => {
                self.checker
                    .maybe_type_of_kind(unnarrowed, TypeFlags::UNDEFINED)
                    || step != top
                        && self
                            .checker
                            .has_type_facts(unnarrowed, TypeFacts::EQ_UNDEFINED)
            }
            // A defence: a step of no type before narrowing is read as
            // recorded, which is the wider.
            None => true,
        };
        if holds_undefined {
            return Ok(recorded);
        }
        let undefined = self.checker.undefined_type;
        Ok(self.checker.remove_type(recorded, undefined))
    }

    /// Whether the step `step` reads a value the back end finds missing
    /// where its key names none (row `missing-value`): an element, and a
    /// property no member declares (an index signature's, read by name).
    /// An element access whose key names a member every value declares
    /// (`t?.["length"]`, `t?.[k]` of a `k: "length"`, I-470) is that
    /// member's read, as its property access is; a union's member that
    /// some of its values read through an index signature (TypeScript's
    /// `WritePartial`, `createUnionOrIntersectionProperty`) may miss, by
    /// either access (`t?.x` of a `{ x: number } | Record<string,
    /// number>`, INT-077's review, round 2).
    fn may_miss(&self, step: Node) -> bool {
        match step.kind(self.ast) {
            SyntaxKind::ElementAccessExpression => self
                .checker
                .typed_facts()
                .expression(step)
                .and_then(|facts| facts.symbol)
                .is_none_or(|member| {
                    self.checker
                        .sym(member)
                        .check_flags
                        .intersects(crate::prelude::CheckFlags::WRITE_PARTIAL)
                }),
            SyntaxKind::PropertyAccessExpression => self
                .checker
                .typed_facts()
                .expression(step)
                .is_some_and(|facts| {
                    facts.symbol.is_none_or(|member| {
                        self.checker
                            .sym(member)
                            .check_flags
                            .intersects(crate::prelude::CheckFlags::WRITE_PARTIAL)
                    })
                }),
            _ => false,
        }
    }

    /// The type of the step `step`'s own read before narrowing, by the
    /// checker: a property's (the type the flow walk was asked with, or
    /// its member's: an element's and a read through an index signature
    /// keep the chain's `undefined`, `may_miss`, and come to no question
    /// here), a call's (its signature's return type before the chain's
    /// widening), `!`'s (none holds `undefined`: `never`).
    fn unnarrowed_step_type(&mut self, step: Node) -> Step<Option<TypeId>> {
        let ast = self.ast;
        let Some(facts) = self.checker.typed_facts().expression(step).copied() else {
            return Err(self.refuse_kind(step));
        };
        if let Some(declared) = facts.declared {
            return Ok(Some(declared));
        }
        Ok(match step.kind(ast) {
            SyntaxKind::PropertyAccessExpression => facts
                .symbol
                .map(|symbol| self.checker.get_type_of_symbol(symbol)),
            SyntaxKind::CallExpression => match facts.signature {
                Some(signature) => self.return_before_chain(signature),
                None => None,
            },
            SyntaxKind::NonNullExpression => Some(self.checker.never_type),
            _ => None,
        })
    }

    /// The return type of the call signature `signature` before the chain
    /// widened it: a call in an optional chain resolves to a copy of the
    /// signature flagged as one (`getOptionalCallSignature`), whose return
    /// type `getReturnTypeOfSignature` widens by the chain's `undefined`
    /// (`getOptionalType`) after computing it as the signature's own: the
    /// instance of its target's, or its declaration's annotation. `None`
    /// where it is neither (a composite signature, a return type inferred
    /// from a body), which the caller reads as holding `undefined`.
    fn return_before_chain(&mut self, signature: SignatureId) -> Option<TypeId> {
        let (target, mapper, declaration) = {
            let signature = self.checker.sig(signature);
            (signature.target, signature.mapper, signature.declaration)
        };
        if target.is_some() {
            let returned = self.checker.get_return_type_of_signature(target);
            if mapper.is_nil() {
                return Some(returned);
            }
            self.checker.begin_query();
            return Some(self.checker.instantiate_type(returned, mapper));
        }
        if declaration.is_some() {
            let returned = self.checker.get_return_type_from_annotation(declaration);
            return (!returned.is_nil()).then_some(returned);
        }
        None
    }

    /// Whether the value `tested` of a testing `?.` is only ever `null` or
    /// `undefined`, by the checker's type of it: its type without them is
    /// `never`.
    fn tests_only_nullish(&mut self, tested: Node) -> Step<bool> {
        let recorded = self.tested_type(tested)?;
        let read = self.checker.get_non_nullable_type(recorded);
        Ok(self.checker.ty(read).flags.intersects(TypeFlags::NEVER))
    }

    /// The chain that ends at `top` whose `?.` tests `value`, which is
    /// only ever nullish: `value`, then the chain's value where a `?.`
    /// finds none (`EffectThen`), at the current level.
    fn absent_chain(
        &mut self,
        top: Node,
        end: ChainEnd,
        value: (ExprId, Type),
    ) -> Step<(TypedExprKind, Type)> {
        let (value, _) = value;
        let span = self.span(top)?;
        let (absent, ty) = match end {
            ChainEnd::Value => (TypedExprKind::Undefined, Type::Undefined),
            ChainEnd::Delete => (TypedExprKind::Boolean(true), Type::Boolean),
            // The `!` of the chain's `undefined`, which throws (O-42), of
            // the call's type. (Reached only in a program with the pin's
            // error: the `!` of a value only ever nullish is `never`, whose
            // call is the pin's TS2349, of the type `any`, which row
            // `any-ban` refuses, PRF-015.)
            ChainEnd::Asserted => {
                let recorded = self.raw_type(top)?;
                let ty = self.lower_type_at(recorded, top)?;
                let result =
                    self.below(top, 1, |lowerer| lowerer.asserted_absent(top, span, &ty))?;
                return Ok((
                    TypedExprKind::EffectThen {
                        effect: value,
                        result,
                    },
                    ty,
                ));
            }
        };
        // A defence: TypeScript types such a chain as that value alone, or an
        // element of a `never` as one (`v?.[0]` past a check of `v`, I-920).
        if end == ChainEnd::Value {
            let recorded = self.raw_type(top)?;
            let recorded = self.lower_type_at(recorded, top)?;
            if recorded != ty && !matches!(recorded.peel(), Type::Never) {
                return Err(self.refuse_kind(top));
            }
        }
        self.enter(top)?;
        let result = self.push_expr(absent, span, ty.clone());
        self.leave();
        Ok((
            TypedExprKind::EffectThen {
                effect: value,
                result: result?,
            },
            ty,
        ))
    }

    /// The type a testing `?.` reads its value `tested` at: a step of the
    /// chain at the step's own type, any other value at its record.
    fn tested_type(&mut self, tested: Node) -> Step<TypeId> {
        match self.chains.step_type(tested) {
            Some(read) => Ok(read),
            None => self.raw_type(tested),
        }
    }

    /// What a held value of the checker's type `recorded`, held at the tree
    /// type `held`, is tested to be: `undefined` where the tree type holds
    /// it or `void` (whose value is `undefined`), `null` where it holds
    /// `null`, and each that the checker's facts of the type say the value
    /// may be equal to (`TypeFacts::EQ_UNDEFINED`, `EQ_NULL`): a value of
    /// a type parameter, of `T[K]`, of a conditional type, of `unknown`,
    /// whose tree type names neither.
    fn absent_kinds(&mut self, recorded: TypeId, held: &Type) -> Absent {
        let members: &[Type] = match held.peel() {
            Type::Union(members) => members,
            other => std::slice::from_ref(other),
        };
        let undefined = members
            .iter()
            .any(|member| matches!(member.peel(), Type::Undefined | Type::Void))
            || self
                .checker
                .has_type_facts(recorded, TypeFacts::EQ_UNDEFINED);
        let null = members
            .iter()
            .any(|member| matches!(member.peel(), Type::Null))
            || self.checker.has_type_facts(recorded, TypeFacts::EQ_NULL);
        Absent { undefined, null }
    }

    /// The test of a held value, a level below the current one: whether it
    /// is `undefined` (`#chain_n === undefined`), or `null`, or either, as
    /// `absent` says.
    fn chain_nullish_test(
        &mut self,
        node: Node,
        span: Span,
        held: &Temporary,
        absent: Absent,
    ) -> Step<ExprId> {
        self.enter(node)?;
        let built = self.nullish_test_at(node, span, absent, &mut |lowerer: &mut Self| {
            lowerer.read_temporary(span, held)
        });
        self.leave();
        built
    }

    /// Whether the held value `held` is `null` or `undefined`, at the
    /// current level (its operands below it), by what its type holds, and
    /// `null` too where `may_be_null` says so (the checker's facts): the
    /// test of a field's function that a call's dispatch holds where the
    /// call's `?.` is the dispatch's (`dispatch`'s `absence_test`, I-349).
    pub(super) fn held_nullish_test(
        &mut self,
        node: Node,
        held: &Temporary,
        may_be_null: bool,
    ) -> Step<ExprId> {
        let members: &[Type] = match held.ty.peel() {
            Type::Union(members) => members,
            other => std::slice::from_ref(other),
        };
        let absent = Absent {
            undefined: members
                .iter()
                .any(|member| matches!(member.peel(), Type::Undefined | Type::Void)),
            null: may_be_null
                || members
                    .iter()
                    .any(|member| matches!(member.peel(), Type::Null)),
        };
        let span = self.span(node)?;
        self.nullish_test_at(node, span, absent, &mut |lowerer: &mut Self| {
            lowerer.read_temporary(span, held)
        })
    }

    /// [`Self::chain_nullish_test`] at the current level, of the value
    /// `read` reads (each time it is called, a read of its own).
    fn nullish_test_at(
        &mut self,
        node: Node,
        span: Span,
        absent: Absent,
        read: &mut impl FnMut(&mut Self) -> Step<ExprId>,
    ) -> Step<ExprId> {
        match (absent.undefined, absent.null) {
            (true, true) => self.enter(node).and_then(|()| {
                let built = self
                    .equals_absent(
                        node,
                        span,
                        (TypedExprKind::Undefined, Type::Undefined),
                        read,
                    )
                    .and_then(|undefined| {
                        let null = self.equals_absent(
                            node,
                            span,
                            (TypedExprKind::Null, Type::Null),
                            read,
                        )?;
                        Ok((undefined, null))
                    });
                self.leave();
                let (lhs, rhs) = built?;
                self.push_expr(
                    TypedExprKind::Binary {
                        op: BinOp::Or,
                        lhs,
                        rhs,
                    },
                    span,
                    Type::Boolean,
                )
            }),
            (true, false) => self.equals_absent(
                node,
                span,
                (TypedExprKind::Undefined, Type::Undefined),
                read,
            ),
            (false, true) => {
                self.equals_absent(node, span, (TypedExprKind::Null, Type::Null), read)
            }
            // A defence: a testing `?.` holds a value `getNonNullableType`
            // changed, which the checker's facts say may be nullish; a
            // dispatch's held callee holds `undefined`.
            (false, false) => Err(self.refuse_kind(node)),
        }
    }

    /// `#chain_n === <absent>` at the current level (the value `read`
    /// reads, compared with `absent` of its type), its operands a level
    /// below it.
    pub(super) fn equals_absent(
        &mut self,
        node: Node,
        span: Span,
        (absent, absent_ty): (TypedExprKind, Type),
        read: &mut impl FnMut(&mut Self) -> Step<ExprId>,
    ) -> Step<ExprId> {
        self.enter(node)?;
        let operands = read(self).and_then(|lhs| {
            let rhs = self.push_expr(absent, span, absent_ty)?;
            Ok((lhs, rhs))
        });
        self.leave();
        let (lhs, rhs) = operands?;
        self.push_expr(
            TypedExprKind::Binary {
                op: BinOp::Eq,
                lhs,
                rhs,
            },
            span,
            Type::Boolean,
        )
    }

    /// The value of the chain of type `ty` that ends in `end` where a
    /// dispatched call's `?.` finds no function, at the current level
    /// (`dispatch`'s `optional_call`, a chain's [`Link`]): `undefined`,
    /// `true` for a `delete`, the `!` of `undefined` for an asserted chain.
    pub(super) fn chain_absent(
        &mut self,
        node: Node,
        span: Span,
        ty: &Type,
        end: ChainEnd,
    ) -> Step<ExprId> {
        match end {
            ChainEnd::Value => self.push_expr(TypedExprKind::Undefined, span, Type::Undefined),
            ChainEnd::Delete => self.push_expr(TypedExprKind::Boolean(true), span, Type::Boolean),
            ChainEnd::Asserted => self.asserted_absent(node, span, ty),
        }
    }

    /// The value of the chain of type `ty` where the `?.` that tests
    /// `tested` found no value, a level below the current one: `undefined`,
    /// or `true` for a `delete` (`end`'s; an inner held form of a
    /// `delete`'s chain is a value); where the `?.` tests an element of an
    /// empty array, `undefined` as a value of any type; where it tests a read
    /// that may find no value and `ty` has no room for `undefined`, the missing
    /// value held for the row's decision ([`Self::missing_absent`]).
    fn absent_value(
        &mut self,
        node: Node,
        span: Span,
        ty: &Type,
        end: ChainEnd,
        tested: Node,
    ) -> Step<ExprId> {
        self.enter(node)?;
        let value = match end {
            ChainEnd::Delete if *ty == Type::Boolean => {
                self.push_expr(TypedExprKind::Boolean(true), span, Type::Boolean)
            }
            ChainEnd::Asserted => self.asserted_absent(node, span, ty),
            _ if holds_undefined(ty) => {
                self.push_expr(TypedExprKind::Undefined, span, Type::Undefined)
            }
            // (An `undefined` that TypeScript's type of the chain rules out, and
            // that the checker asked of each place of the chain's value.)
            _ if self.chains.held.contains_key(&tested) => self
                .below(node, 2, |lowerer| {
                    lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)
                })
                .and_then(|undefined| self.value_of_any_type(node, undefined)),
            _ if let Some(step) = self.chains.missing.get(&tested).copied() => {
                // (`void` and `unknown` hold the value `undefined`.)
                if ty.holds_undefined() {
                    self.push_expr(TypedExprKind::Undefined, span, Type::Undefined)
                } else {
                    self.missing_absent(node, span, ty, step)
                }
            }
            // A defence: a chain whose `?.` tests a value has the type
            // `undefined` in its own (TypeScript's `getOptionalType`).
            _ => Err(self.refuse_kind(node)),
        };
        self.leave();
        value
    }

    /// The chain's end `top` as the plain access (or `delete`) it is, at
    /// the current level.
    fn lower_chain_end(&mut self, top: Node, end: ChainEnd) -> Step<(TypedExprKind, Type)> {
        match end {
            ChainEnd::Value | ChainEnd::Asserted => self.lower_chain_step(top),
            ChainEnd::Delete => self.lower_delete(top),
        }
    }

    /// The end `end` at `top` of a chain whose `?.`s all find a value, at the
    /// current level: the plain accesses. Where TypeScript widened the chain by
    /// the `undefined` of a `?.` all the same (an optional method of a base
    /// called through `super`, `super.m?.()` of an `m?() { … }`, which the
    /// base's prototype has; I-612), their value viewed as the chain's type.
    fn lower_untested_chain(&mut self, top: Node, end: ChainEnd) -> Step<(TypedExprKind, Type)> {
        let recorded = self.raw_type(top)?;
        let own = self
            .chains
            .step_type(top)
            .filter(|own| *own != recorded && end == ChainEnd::Value);
        let (Some(own), false) = (own, self.chains.dispatched.contains(&top)) else {
            return self.lower_chain_end(top, end);
        };
        let ty = self.chain_type(top)?;
        if self.lower_type_at(own, top)? == ty {
            return self.lower_chain_end(top, end);
        }
        let (value, _) = self.lower_chain_end_value(top, end)?;
        self.externals.widened_chains.insert(value);
        Ok((
            TypedExprKind::Cast {
                value,
                target_ty: ty.clone(),
                check: None,
            },
            ty,
        ))
    }

    /// What an asserted chain gives where a `?.` found no value
    /// ([`ChainEnd::Asserted`]), at the current level, of the call's type
    /// `ty`: the `!` of the chain's `undefined`, which throws JavaScript's
    /// `TypeError` (O-42), `undefined` held at `ty` or `undefined` so that
    /// the assertion is of a value of the call's type: `NonNullAssert {
    /// Sequence { const #absent_n: T | undefined = undefined } #absent_n }`,
    /// the sequence a level below, its declaration's value and read two.
    fn asserted_absent(&mut self, node: Node, span: Span, ty: &Type) -> Step<ExprId> {
        let held_ty = Type::union(vec![ty.clone(), Type::Undefined]);
        self.enter(node)?;
        let held = self.enter(node).and_then(|()| {
            let built = self
                .push_expr(TypedExprKind::Undefined, span, Type::Undefined)
                .and_then(|undefined| {
                    let name = self.temporary(ABSENT_TEMPORARY, span);
                    let stmt = self.push_stmt(
                        TypedStmtKind::Const {
                            name: name.clone(),
                            ty: held_ty.clone(),
                            value: undefined,
                            doc: None,
                        },
                        span,
                    )?;
                    let read = self.read_temporary(
                        span,
                        &Temporary {
                            name,
                            ty: held_ty.clone(),
                        },
                    )?;
                    Ok((stmt, read))
                });
            self.leave();
            let (stmt, read) = built?;
            self.push_expr(
                TypedExprKind::Sequence {
                    stmts: vec![stmt],
                    result: read,
                },
                span,
                held_ty.clone(),
            )
        });
        self.leave();
        self.push_expr(
            TypedExprKind::NonNullAssert { value: held? },
            span,
            ty.clone(),
        )
    }

    /// What the chain of type `ty` gives where the `?.` of `step`, which
    /// tests a read that may find no value spanned at `span`, finds none,
    /// at the current level: the chain is itself such a read (row
    /// `missing-value`, as upstream's front end takes it), the missing
    /// value held at `ty` with room for `undefined` and read at `ty`:
    /// `Sequence { const #missing_n: T | undefined = undefined } #missing_n`,
    /// its declaration's value and read a level below, the declaration
    /// spanned by the tested value, as its `#chain_n` is. The missing-reads
    /// pass holds it as a local holding the read that value may be missing
    /// by, so the row decides it where the
    /// chain's value goes: `undefined` at a check, into a place whose type
    /// names `undefined` and in a local that holds it, `MissingValueError`
    /// elsewhere. Its name is spanned by the `?.`, which no other
    /// temporary is: the back end knows a held local by its span. The pass
    /// lists its `undefined` as a read that found no value
    /// (`widened_missing_reads`, CD-047), which tells it from a present
    /// `undefined` of a type parameter's type (INT-143).
    fn missing_absent(&mut self, node: Node, span: Span, ty: &Type, step: Node) -> Step<ExprId> {
        let name_span = self.span(step.question_dot_token(self.ast))?;
        self.missing_value(node, (span, name_span), ty, |lowerer| {
            lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)
        })
    }

    /// [`Self::missing_absent`]'s missing value, of what `value` builds, which
    /// may be it: its declaration spanned by `span`, its name by `name_span`.
    pub(super) fn missing_value(
        &mut self,
        node: Node,
        (span, name_span): (Span, Span),
        ty: &Type,
        value: impl FnOnce(&mut Self) -> Step<ExprId>,
    ) -> Step<ExprId> {
        let held_ty = Type::union(vec![ty.clone(), Type::Undefined]);
        let name = self.temporary(MISSING_TEMPORARY, name_span);
        self.enter(node)?;
        let built = value(self).and_then(|value| {
            let stmt = self.push_stmt(
                TypedStmtKind::Const {
                    name: name.clone(),
                    ty: held_ty,
                    value,
                    doc: None,
                },
                span,
            )?;
            let read = self.read_temporary(
                span,
                &Temporary {
                    name,
                    ty: ty.clone(),
                },
            )?;
            Ok((stmt, read))
        });
        self.leave();
        let (stmt, read) = built?;
        self.push_expr(
            TypedExprKind::Sequence {
                stmts: vec![stmt],
                result: read,
            },
            span,
            ty.clone(),
        )
    }

    /// Whether the `?.` of the chain that ends at `top` in `end` tests its
    /// value `value`, which TypeScript types as never nullish: where the
    /// value is a read that may find no value, or a value that may be one
    /// (`may_hold_missing_read`: an element or a key read through an index
    /// signature, a local holding one, a chain that tests one, through
    /// conditionals, casts and commas; a step of the chain by its own read),
    /// and the chain can give what it is where it finds none
    /// (`takes`, asked once per chain): `true` for a `delete`, the `!`'s
    /// `TypeError` for an asserted chain, and for a value the chain's
    /// `undefined` or its held missing value ([`Self::missing_absent`]),
    /// which an error type has no value of, nor a `never` of a value that is
    /// none.
    fn tests_missing_read(
        &mut self,
        top: Node,
        end: ChainEnd,
        value: Node,
        takes: &mut Option<bool>,
    ) -> Step<bool> {
        if !self.tested_value_may_miss(value) {
            return Ok(false);
        }
        if let Some(takes) = *takes {
            return Ok(takes);
        }
        let answer = match end {
            ChainEnd::Delete | ChainEnd::Asserted => true,
            ChainEnd::Value => {
                let is_unread = self.tests_only_nullish(value)?;
                match self.chain_type(top)?.peel() {
                    Type::Error => false,
                    Type::Never => is_unread,
                    _ => true,
                }
            }
        };
        *takes = Some(answer);
        Ok(answer)
    }

    /// Whether the value `value` a `?.` of the chain being lowered tests may
    /// be a read that may find no value. A step of the chain (the value of a
    /// `?.` after its first) is asked of its own read alone: a `?.` before it
    /// that tests a read gives `undefined` to the rest, which this one need not
    /// test, and asking the step as a chain would walk the chain again at each.
    fn tested_value_may_miss(&mut self, value: Node) -> bool {
        if self.chains.routed.contains(&value) {
            self.read_may_miss(value)
        } else {
            self.may_hold_missing_read(value)
        }
    }

    /// The step of `steps` the call's callee `value` wraps in `satisfies`
    /// and casts to its own type (and parentheses), which name what their
    /// operand names; `value` itself where it wraps none. Down the source:
    /// bounded by its size.
    fn wrapped_step(&mut self, value: Node, steps: &[Node]) -> Node {
        let ast = self.ast;
        let mut inner = value;
        while let Some(operand) = self.transparent_operand(inner) {
            inner = skip_parentheses(ast, operand);
        }
        if inner != value && steps.contains(&inner) {
            inner
        } else {
            value
        }
    }

    /// [`Self::lower_chain_end`], pushed a level below the current one,
    /// where the held form's `Ternary` takes it.
    fn lower_chain_end_value(&mut self, top: Node, end: ChainEnd) -> Step<(ExprId, Type)> {
        let span = self.span(top)?;
        self.enter(top)?;
        let lowered = self.lower_chain_end(top, end);
        self.leave();
        let (kind, ty) = lowered?;
        let id = self.push_expr(kind, span, ty.clone())?;
        self.note_element_of_generic_type(top, id)?;
        Ok((id, ty))
    }

    /// `step` run `levels` levels below the current one.
    fn descend<T>(
        &mut self,
        node: Node,
        levels: u32,
        step: impl FnOnce(&mut Self) -> Step<T>,
    ) -> Step<T> {
        let mut entered = 0u32;
        let mut reached = Ok(());
        while entered < levels {
            if let Err(stop) = self.enter(node) {
                reached = Err(stop);
                break;
            }
            entered = entered.saturating_add(1);
        }
        let result = reached.and_then(|()| step(self));
        for _ in 0..entered {
            self.leave();
        }
        result
    }

    /// The type the check recorded for `node`, with no chain's reading of
    /// it.
    fn raw_type(&mut self, node: Node) -> Step<TypeId> {
        match self.checker.typed_facts().expression(node) {
            Some(facts) => Ok(facts.ty),
            None => Err(self.refuse_kind(node)),
        }
    }
}

/// What a held value is tested to be.
#[derive(Clone, Copy)]
pub(super) struct Absent {
    pub(super) undefined: bool,
    pub(super) null: bool,
}

impl Absent {
    /// The type `ty` with room for these.
    fn with_kinds(self, ty: Type) -> Type {
        let mut members = vec![ty];
        members.extend(self.undefined.then_some(Type::Undefined));
        members.extend(self.null.then_some(Type::Null));
        Type::union(members)
    }
}

/// What a held form holds and tests ([`Lowerer::held_parts`]).
struct HeldParts {
    span: Span,
    read: TypeId,
    view: Type,
    absent: Absent,
    temporary: Temporary,
}

/// Whether `ty` holds the value `undefined`: `undefined` itself, a union
/// of it, or `unknown`.
fn holds_undefined(ty: &Type) -> bool {
    match ty.peel() {
        Type::Undefined | Type::Unknown => true,
        Type::Union(members) => members
            .iter()
            .any(|member| matches!(member, Type::Undefined)),
        _ => false,
    }
}

/// `ty` with room for `undefined`: itself where it has some (`void` and
/// `unknown` too, and an alias of such a type kept as written), else with
/// `undefined` added.
fn with_undefined(ty: Type) -> Type {
    if ty.holds_undefined() {
        ty
    } else {
        Type::union(vec![ty, Type::Undefined])
    }
}

/// `node` out of the parentheses and the instantiation expressions around
/// its expression (`(o.f<number>)` is `o.f`), which JavaScript erases. Down
/// the source: bounded by its size.
pub(super) fn skip_instantiations(ast: &crate::prelude::Ast, node: Node) -> Node {
    let mut node = skip_parentheses(ast, node);
    while node.kind(ast) == SyntaxKind::ExpressionWithTypeArguments {
        node = skip_parentheses(ast, node.expression(ast));
    }
    node
}
