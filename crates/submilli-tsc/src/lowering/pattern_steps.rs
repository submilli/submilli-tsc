//! An array pattern's iteration, a step at a time (INT-061, D-377, D-387).
//!
//! JavaScript takes an array pattern of an iterable apart by its iterator
//! (ECMA-262 §8.6.2 IteratorBindingInitialization, §13.15.5.5
//! IteratorDestructuringAssignmentEvaluation): each element takes one
//! step (a hole too), and what the element then runs (its default, its
//! nested pattern, its write) runs before the next step; an assignment's
//! property or element target has its receiver and key evaluated before
//! its own step; a rest takes the steps left. Where nothing of the pattern
//! runs between two steps, the value is collected into an array first and
//! its elements read by their index (`patterns`' `indexed_value`), which
//! no program of a host's iterator tells apart. Where something does, or
//! where the iterator may be the script's own (a value of an interface,
//! the prelude's `Iterable` that a script's class implements, whose
//! `next()` a program observes and may never end: PRF-012, D-798), the
//! iteration is made step by step, of a value of an interface of the
//! global scope whose `iterator()` the contract declares (a `Set`, a
//! `Map`, a read-only view of one, an `Iterable`; upstream's `for…of` gets
//! its iterator the same way, the receiver's own interface):
//!
//! - the value's iterator is held (`#pattern_<n> = v.iterator()`, the
//!   contract's name of `[Symbol.iterator]`), and an array that holds the
//!   values its steps took (`#pattern_<m> = []`);
//! - each element's step is `{ const #r = #it.next(); if (#r.done) {}
//!   else { #steps.push(#r.value) } }`, the result read as the yielded
//!   result where it is not done (a `Narrowed`, as upstream's `for…of`
//!   reads it), a statement of the pattern's own level, after the
//!   element's target's receiver and key and before its read;
//! - the element then reads its value of that array by its index, as an
//!   array pattern of a collected value does (`index < length ? read :
//!   undefined` with a default, the iterator having ended there; without
//!   one, row `missing-value`'s read past the end, as INT-057's);
//! - a rest takes every step left, `while (true) { … if (#r.done) { break
//!   } … }`, and is the array's elements from its position (`slice`).
//!
//! A step taken past the iterator's end is no step JavaScript takes (it
//! stops at the first `done`), but the contract's iterators keep
//! answering `done` once they are (`Iterator#next`'s declaration), so it
//! reads nothing more. JavaScript closes an iterator the pattern leaves
//! unfinished (IteratorClose calls its `return`): the iterators of the
//! global scope's iterables have none, and the named protocol of a
//! script's iterator (row `named-iterator-protocol`, O-95: `next()` and
//! the host's `close`, no `return`) closes nothing either, as upstream's
//! `for…of` closes nothing (`Iterator#close` is the contract's hook of
//! host-backed iterators), so there is nothing to call.

use submilli_front_end::typed_ast::{GlobalKind, TypedArrayElement, TypedExprKind, TypedStmtKind};
use submilli_front_end::{MemberKey, StmtId, Type, TypeKind};

use super::calls::Method;
use super::patterns::{Declared, Held, Read};
use super::script::{Lowerer, Step};
use crate::prelude::{IterationUse, Node, SignatureKind, TypeFlags, TypeId};

/// An array pattern's value iterated a step at a time: its iterator, the
/// array of the values its steps took (which the elements read by their
/// index), and the checker's types of a step's result.
pub(super) struct Stepped {
    iterator: Held,
    pub(super) steps: Held,
    /// The iterated type, the steps' elements'.
    element_ty: Type,
    /// `IteratorResult<T>`, what `next()` gives.
    result: TypeId,
    /// `IteratorYieldResult<T>`, a result that is not done.
    yielded: TypeId,
}

impl<'l> Lowerer<'l, '_> {
    /// The value `held` of the array pattern `pattern` iterated a step at
    /// a time (see the module documentation): its iterator and the array
    /// of its steps held in `into`. `None` where the value is no instance
    /// of one interface of the global scope whose `iterator()` gives its
    /// iterator (a union, a type parameter's value), which the caller
    /// refuses.
    pub(super) fn stepped_value(
        &mut self,
        pattern: Node,
        held: &Held,
        into: &mut Declared<'_>,
    ) -> Step<Option<Stepped>> {
        // A type parameter's value is viewed through its bound (a `Cast`
        // of no check), whose interface gives its iterator, as a member of
        // it is read (`calls::refined_by_bound`).
        let parameter = self
            .checker
            .ty(held.checked)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER);
        let view = if parameter {
            Some(self.refined_by_bound(pattern, held.checked, held.ty.clone())?)
        } else {
            None
        };
        // The receiver's own interface, or else the prelude's `Iterable`,
        // as upstream's `for…of` picks it (`desugar`'s `iterator`: a union,
        // an intersection the lowering writes as an object type; the back
        // end dispatches it since `465e9495`, SUB-2456, I-279).
        // (A bound read by index, an array's or a tuple's, iterates by its
        // `values()`, the array's `[Symbol.iterator]`, as a `for…of` over
        // it reads it by index.)
        let viewed = view.as_ref().unwrap_or(&held.ty);
        let (owner, method_name) = match viewed.peel() {
            Type::InterfaceRef { mangled, .. } | Type::ClassRef { mangled, .. } => (
                self.library
                    .type_by_mangled(mangled)
                    .map(|(owner, _)| owner),
                "iterator",
            ),
            _ if super::patterns::is_read_by_element(viewed) => {
                (self.library.prelude_type("Array"), "values")
            }
            _ => (self.library.prelude_type("Iterable"), "iterator"),
        };
        let Some(owner) = owner else {
            return Ok(None);
        };
        let Some(methods) = super::declared::instance_methods(&owner.kind) else {
            return Ok(None);
        };
        let Some(sig) = methods
            .get(method_name)
            .filter(|sig| sig.params.is_empty() && sig.generics.is_empty())
        else {
            return Ok(None);
        };
        self.checker.begin_query();
        let undefined = self.checker.undefined_type;
        let iterated = self.checker.get_iterated_type_or_element_type(
            IterationUse::DESTRUCTURING,
            held.checked,
            undefined,
            Node::NIL,
            false,
        );
        // A defence: TypeScript iterates what an array pattern takes apart
        // (TS2488 otherwise).
        if iterated.is_nil() {
            return Err(self.refuse_kind(pattern));
        }
        let Some((iterator, result, yielded)) = self.iteration_types(iterated) else {
            return Err(self.refuse_kind(pattern));
        };
        let iterator_ty = self.lower_type_at(iterator, pattern)?;
        let element_ty = self.lower_type_at(iterated, pattern)?;
        let span = self.span(pattern)?;
        // `#it = value.iterator()`: the receiver's own interface's, as
        // upstream's `for…of` calls it.
        let receiver = self.below(pattern, 2, |lowerer| match &view {
            None => lowerer.read_pattern_value(pattern, held),
            Some(view) => {
                let value = lowerer.below(pattern, 1, |lowerer| {
                    lowerer.read_pattern_value(pattern, held)
                })?;
                lowerer.push_expr(
                    TypedExprKind::Cast {
                        value,
                        target_ty: view.clone(),
                        check: None,
                    },
                    span,
                    view.clone(),
                )
            }
        })?;
        let facts = self.parameter_facts(&sig.params);
        let method = Method {
            owner,
            key: MemberKey::Named(method_name),
            sig,
            overload: None,
            at: pattern,
        };
        let call = self.method_call(
            pattern,
            &method,
            None,
            receiver,
            Vec::new(),
            &facts,
            (Vec::new(), iterator_ty.clone()),
        )?;
        let call = self.below(pattern, 1, |lowerer| {
            lowerer.push_expr(call, span, iterator_ty.clone())
        })?;
        let iterator_held = self.hold(pattern, call, iterator_ty, iterator, into)?;
        // `#steps = []`, of the iterated type's elements.
        let steps_ty = Type::Array(Box::new(element_ty.clone()));
        let empty = self.below(pattern, 1, |lowerer| {
            lowerer.push_expr(
                TypedExprKind::ArrayLiteral {
                    elements: Vec::new(),
                    element_ty: element_ty.clone(),
                },
                span,
                steps_ty.clone(),
            )
        })?;
        let steps_checked = self.checker.create_array_type(iterated);
        let steps = self.hold(pattern, empty, steps_ty, steps_checked, into)?;
        Ok(Some(Stepped {
            iterator: iterator_held,
            steps,
            element_ty,
            result,
            yielded,
        }))
    }

    /// The checker's `Iterator<T>` of the iterated type `iterated`, the
    /// result its `next()` gives (`IteratorResult<T>`) and the member of
    /// that union which is no end (`IteratorYieldResult<T>`, whose `done`
    /// is not `true`). `None` where the global scope declares no such
    /// `Iterator`.
    fn iteration_types(&mut self, iterated: TypeId) -> Option<(TypeId, TypeId, TypeId)> {
        let global = self.checker.get_global_type("Iterator", 1, false);
        let iterator = self
            .checker
            .create_type_from_generic_global_type(global, &[iterated]);
        let next = self.checker.get_property_of_type_exported(iterator, "next");
        if next.is_nil() {
            return None;
        }
        let next_type = self.checker.get_type_of_symbol(next);
        let signatures = self
            .checker
            .get_signatures_of_type(next_type, SignatureKind::CALL);
        let [signature] = &signatures[..] else {
            return None;
        };
        let result = self.checker.get_return_type_of_signature(*signature);
        let true_type = self.checker.regular_true_type;
        let yielded = self.checker.filter_type(result, &mut |checker, member| {
            let done = checker.get_property_of_type_exported(member, "done");
            done.is_nil() || checker.get_type_of_symbol(done) != true_type
        });
        (yielded != result).then_some((iterator, result, yielded))
    }

    /// Takes the next step of `stepped` for the array pattern's element
    /// at `at` (a hole too), or, for its rest (`rest`), every step left, a
    /// statement in `into` (see the module documentation).
    pub(super) fn take_step(
        &mut self,
        at: Node,
        stepped: &Stepped,
        rest: bool,
        into: &mut Declared<'_>,
    ) -> Step<()> {
        let span = self.span(at)?;
        let statement = if rest {
            let condition = self.below(at, 1, |lowerer| {
                lowerer.push_expr(TypedExprKind::Boolean(true), span, Type::Boolean)
            })?;
            let body = self.below(at, 1, |lowerer| {
                let statements =
                    lowerer.below(at, 1, |lowerer| lowerer.step_statements(at, stepped, true))?;
                lowerer.push_stmt(TypedStmtKind::Block(statements), span)
            })?;
            TypedStmtKind::While { condition, body }
        } else {
            TypedStmtKind::Block(
                self.below(at, 1, |lowerer| lowerer.step_statements(at, stepped, false))?,
            )
        };
        let statement = self.push_stmt(statement, span)?;
        into.push_statement(statement);
        Ok(())
    }

    /// `const #r = #it.next(); if (#r.done) { [break] } else {
    /// #steps.push(#r.value) }`, at the current level, in a scope of its
    /// own: `stop` breaks the rest's loop at the end.
    fn step_statements(&mut self, at: Node, stepped: &Stepped, stop: bool) -> Step<Vec<StmtId>> {
        self.enter_scope();
        let built = self.step_statements_in_scope(at, stepped, stop);
        self.leave_scope();
        built
    }

    fn step_statements_in_scope(
        &mut self,
        at: Node,
        stepped: &Stepped,
        stop: bool,
    ) -> Step<Vec<StmtId>> {
        let span = self.span(at)?;
        let mut statements = Vec::with_capacity(2);
        let mut local = Declared::Locals {
            kind: GlobalKind::Const,
            statements: &mut statements,
        };
        let result_ty = self.lower_type_at(stepped.result, at)?;
        let next = self.prelude_method(at, "Iterator", "next", "an array pattern's step")?;
        let receiver = self.below(at, 2, |lowerer| {
            lowerer.read_pattern_value(at, &stepped.iterator)
        })?;
        let facts = self.parameter_facts(&next.sig.params);
        let call = self.method_call(
            at,
            &next,
            None,
            receiver,
            Vec::new(),
            &facts,
            (Vec::new(), result_ty.clone()),
        )?;
        let call = self.below(at, 1, |lowerer| {
            lowerer.push_expr(call, span, result_ty.clone())
        })?;
        let result = self.hold(at, call, result_ty, stepped.result, &mut local)?;
        // `#r.done`, the step's test.
        let Read { kind, ty, .. } = self.property_read(at, &result, "done", false)?;
        let condition = self.below(at, 1, |lowerer| lowerer.push_expr(kind, span, ty))?;
        let then_block = self.below(at, 1, |lowerer| {
            let statements = if stop {
                vec![lowerer.below(at, 1, |lowerer| {
                    lowerer.push_stmt(TypedStmtKind::Break, span)
                })?]
            } else {
                Vec::new()
            };
            lowerer.push_stmt(TypedStmtKind::Block(statements), span)
        })?;
        let else_block = self.below(at, 1, |lowerer| {
            let push = lowerer.below(at, 1, |lowerer| lowerer.push_step(at, stepped, &result))?;
            lowerer.push_stmt(TypedStmtKind::Block(vec![push]), span)
        })?;
        statements.push(self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: Some(else_block),
            },
            span,
        )?);
        Ok(statements)
    }

    /// `#steps.push(#r.value)` of the step's result `result`, a statement
    /// at the current level: the result read as the yielded result
    /// (`IteratorYieldResult<T>`, a view of it), whose value is of the
    /// iterated type.
    fn push_step(&mut self, at: Node, stepped: &Stepped, result: &Held) -> Step<StmtId> {
        let span = push_span(self.span(at)?);
        let element_ty = stepped.element_ty.clone();
        let yielded = Held {
            ty: self.lower_type_at(stepped.yielded, at)?,
            checked: stepped.yielded,
            ..result.clone()
        };
        let push = self.prelude_method(at, "Array", "push", "an array pattern's step")?;
        // The call a level below the statement, its receiver and its packed
        // rest argument a level below the call, the value a level below that.
        let (receiver, value, packed) = self.below(at, 2, |lowerer| {
            let receiver = lowerer.read_pattern_value(at, &stepped.steps)?;
            let value = lowerer.below(at, 1, |lowerer| {
                let Read { kind, ty, .. } = lowerer.property_read(at, &yielded, "value", false)?;
                lowerer.push_expr(kind, span, ty)
            })?;
            let packed = lowerer.push_expr(
                TypedExprKind::ArrayLiteral {
                    elements: vec![TypedArrayElement::Value(value)],
                    element_ty: element_ty.clone(),
                },
                span,
                stepped.steps.slot.clone(),
            )?;
            Ok((receiver, value, packed))
        })?;
        // (The packed argument is the lowering's: the call's author wrote
        // the value alone, which the tree keeps by the call's span.)
        self.keep_authored_arguments(span, vec![TypedArrayElement::Value(value)]);
        let facts = self.parameter_facts(&push.sig.params);
        let call = self.method_call(
            at,
            &push,
            None,
            receiver,
            vec![packed],
            &facts,
            (Vec::new(), Type::Number),
        )?;
        let call = self.below(at, 1, |lowerer| lowerer.push_expr(call, span, Type::Number))?;
        self.push_stmt(TypedStmtKind::Expr(call), span)
    }

    /// The method `name` of the prelude's interface `interface`, at `at`,
    /// for the lowering's `construct`: a defence, refused where the
    /// prelude declares none (its absence is the global scope's).
    pub(super) fn prelude_method(
        &mut self,
        at: Node,
        interface: &str,
        name: &'static str,
        construct: &str,
    ) -> Step<Method<'l>> {
        let found = self.library.prelude_type(interface).and_then(|owner| {
            super::declared::instance_methods(&owner.kind)?
                .get(name)
                .map(|sig| (owner, sig))
        });
        let Some((owner, sig)) = found else {
            return Err(self.refuse_syntax(
                at,
                &format!("{construct} with no `{interface}#{name}` in the global scope"),
            ));
        };
        Ok(Method {
            owner,
            key: MemberKey::Named(name),
            sig,
            overload: None,
            at,
        })
    }
}

/// The span of a step's `push` at the element of the span `at`: the tree
/// keeps a call's written arguments by its span, which no other call of
/// the pattern may share. An element's (and its `next()`'s) span is its
/// own; its `push`'s the empty span at its end. A hole's is empty (at the
/// comma or the bracket after it), so its `push`'s is that character's.
fn push_span(at: submilli_front_end::Span) -> submilli_front_end::Span {
    if at.start == at.end {
        submilli_front_end::Span {
            end: at.end.saturating_add(1),
            ..at
        }
    } else {
        submilli_front_end::Span {
            start: at.end,
            ..at
        }
    }
}
