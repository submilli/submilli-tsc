//! Casts and assertions (INT-023, D-399): `x as T` and `<T>x`, `x as
//! const`, and `x satisfies T`.
//!
//! A cast is the contract's `Cast { value, target_ty, check }` of the
//! checker's type of the cast. TypeScript gives a cast no run-time
//! meaning; the operator's O-40 (row `checked-as`) makes one that the
//! types do not prove a run-time test: where TypeScript's assignability
//! proves the cast (`isTypeAssignableTo` of the operand's type to the
//! target's, the checker's own relation, asked here once per cast),
//! `check` is `None`, upstream's proven upcast; otherwise `check` is the
//! target itself, which the back end tests the value against (its
//! structural test, an interface's by its `runtime_type_tests` entry with
//! the carriers it names, a type parameter's by the caller's descriptor),
//! throwing a catchable `TypeError` where the value is not one. A cast to
//! the operand's own type is the operand. A cast of a generic function
//! value is its conversion (`generic_values`, INT-048).
//!
//! A checked cast to a target the back end cannot test is refused with
//! its row's help ([`Lowerer::untested_part`]), until PRF-006 builds the
//! rows' errors: a utility's application, a string mapping, `keyof T`,
//! `T[K]`, a mapped or a conditional type, which the back end's test
//! passes whatever the value (row `cast-erased`); a function type, a
//! method or a signature of an interface of an object's shape, which it
//! tests by arity or name only, and a class (row `cast-targets`); and an
//! interface's instance at type parameters that a primitive, a collection
//! or a host value may satisfy, whose test is one for every instantiation
//! (I-116).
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
//! I-195); a cast as one is refused ([`Lowerer::refuse_cast_target`]).

use std::collections::BTreeSet;

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{Dispatch, ExprId, MangledName, Type, TypeKind};

use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, SyntaxKind};

impl Lowerer<'_, '_> {
    /// The cast `node` (`x as T`, `<T>x`), at the current level, its
    /// operand a level below it.
    pub(super) fn lower_cast(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let written = node.expression(self.ast);
        if self.is_generic_value(written) {
            return self.lower_generic_value_cast(node);
        }
        let (value, value_ty) = self.lower_expression(written)?;
        self.cast_value(node, written, value, value_ty)
    }

    /// The cast `node` of `value`, of `value_ty`, the lowered read of its
    /// operand `operand`: the operand itself where the cast is to its own
    /// type, else the `Cast` of the checker's type of the cast, with no
    /// check where TypeScript's assignability proves it.
    fn cast_value(
        &mut self,
        node: Node,
        operand: Node,
        value: ExprId,
        value_ty: Type,
    ) -> Step<(ExprId, Type)> {
        let facts = self.checker.typed_facts();
        let source = facts
            .expression(skip_parentheses(self.ast, operand))
            .map(|facts| facts.ty);
        let target = facts.expression(node).map(|facts| facts.ty);
        let (Some(source), Some(target)) = (source, target) else {
            return Err(self.refuse_kind(node));
        };
        let target_ty = self.lower_type_at(target, node)?;
        if target_ty == value_ty {
            return Ok((value, value_ty));
        }
        // (A question after the check, with its own instantiation count.)
        self.checker.begin_query();
        let check = (!self.checker.is_type_assignable_to(source, target))
            .then(|| Box::new(target_ty.clone()));
        // A proven cast tests nothing, so any target lowers (upstream's
        // rule too); a checked one only to a target the back end tests.
        if check.is_some()
            && let Some(untested) = self.untested_part(&target_ty)
        {
            return Err(self.refuse_untested_cast(node, target, untested));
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
        Ok((id, target_ty))
    }

    /// The part of the lowered target `ty` whose run-time test the back end
    /// cannot make, if any, the first kind that [`Untested`] lists found
    /// anywhere in it: in its members, fields, elements, an alias's or a
    /// refinement's type, an interface's type arguments (a class is
    /// refused whole), and, of an interface dispatched through a vtable (an object of its
    /// shape), its declaration's members and bases. The walk is a work
    /// list, each interface's declaration read once in each of its forms,
    /// so it is linear in the types it reaches; its answer is kept by the
    /// target, so a target cast again asks nothing.
    fn untested_part(&mut self, ty: &Type) -> Option<Untested> {
        if let Some(known) = self.untested_parts.get(ty) {
            return known.clone();
        }
        let found = self.walk_untested_part(ty);
        self.untested_parts.insert(ty.clone(), found.clone());
        found
    }

    /// [`Self::untested_part`] of `ty`, walked.
    fn walk_untested_part(&mut self, ty: &Type) -> Option<Untested> {
        let mut erased = None;
        let mut callable = None;
        let mut instance = None;
        // The declarations walked, each once in each of its two forms.
        let mut expanded: BTreeSet<(MangledName, bool)> = BTreeSet::new();
        // (Each type with whether it is of a declaration whose reference
        // is concrete, where a type parameter of the declaration stands
        // for a known argument: an erased form or an instance there is the
        // argument's, walked as one. A reference that names a type
        // parameter is tested by its declaration's generic form, whose
        // members are walked as the target's own.)
        let mut pending: Vec<(&Type, bool)> = vec![(ty, false)];
        while let Some((next, declared)) = pending.pop() {
            match next {
                Type::KeyOf(_)
                | Type::IndexedAccess { .. }
                | Type::Mapped { .. }
                | Type::Conditional { .. }
                    if !declared =>
                {
                    erased.get_or_insert_with(|| next.clone());
                }
                // (The back end's test of any utility's application passes,
                // its arguments known or not: a string mapping's too.)
                Type::AliasRef { .. } if next.is_utility_application() => {
                    if !declared {
                        erased.get_or_insert_with(|| next.clone());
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
                        erased.get_or_insert_with(|| next.clone());
                    }
                }
                // The back end tests a function by its arity and its
                // calling convention only (`emit_function_structural_test`),
                // and a class not at all from a cast (row `cast-targets`).
                Type::Function { .. } | Type::ClassRef { .. } => {
                    callable.get_or_insert_with(|| next.clone());
                }
                Type::InterfaceRef { mangled, args, .. } => {
                    if !declared && instance.is_none() && self.is_carried_by_instantiation(next) {
                        instance = Some(next.clone());
                    }
                    // An interface the host represents whose values the
                    // back end tests as any object (`TextEncoder`).
                    if self.is_tested_as_any_object(mangled) {
                        callable.get_or_insert_with(|| next.clone());
                    }
                    pending.extend(args.iter().map(|arg| (arg, declared)));
                    let concrete = declared || !super::interfaces::names_type_parameter(next);
                    if expanded.insert((mangled.clone(), concrete))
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
                            callable.get_or_insert_with(|| next.clone());
                        }
                        pending.extend(properties.values().map(|field| (&field.ty, concrete)));
                        pending.extend(
                            submilli_front_end::stored_index_signatures(index, more_indexes)
                                .map(|signature| (signature.value.as_ref(), concrete)),
                        );
                        pending.extend(extends.iter().map(|base| (base, concrete)));
                    }
                }
                Type::AliasRef { args, .. } => {
                    pending.extend(args.iter().map(|arg| (arg, declared)));
                }
                Type::Union(members) | Type::Intersection(members) => {
                    pending.extend(members.iter().map(|member| (member, declared)));
                }
                Type::Array(element) | Type::Readonly(element) => pending.push((element, declared)),
                Type::Tuple(tuple) => {
                    pending.extend(tuple.elements.iter().map(|element| (element, declared)));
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
                Type::Alias { ty, .. } | Type::Refined { ty, .. } => pending.push((ty, declared)),
                _ => {}
            }
        }
        erased
            .map(Untested::Erased)
            .or_else(|| callable.map(Untested::Callable))
            .or_else(|| instance.map(Untested::Instance))
    }

    /// The STC0025 error of the checked cast `node` to `target`, whose
    /// part `untested` the back end cannot test (O-40): with the help of
    /// its row and a note of the repairs.
    fn refuse_untested_cast(
        &mut self,
        node: Node,
        target: crate::prelude::TypeId,
        untested: Untested,
    ) -> Stop {
        let construct = format!("a cast to `{}`", self.type_text(target));
        let note_at = match self.span(node) {
            Ok(span) => span,
            Err(stop) => return stop,
        };
        let (help, note) = match untested {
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
            Untested::Callable(part) => (
                "Submilli tests a cast at run time (the operator's O-40), and the run time \
                 tests a function only by how many arguments it takes, a method only by \
                 its name, a class not at all (row `cast-targets`)"
                    .to_string(),
                format!(
                    "`{part}` is tested only in part: cast to a type of data (an object of \
                     fields, an array, a primitive), and keep functions in values whose type \
                     the program gives them where it makes them"
                ),
            ),
            Untested::Instance(reference) => (
                "Submilli tests a cast at run time (the operator's O-40), and the run-time \
                 test of an interface's instance at type parameters is one for every \
                 instantiation (I-116)"
                    .to_string(),
                format!(
                    "the test of `{reference}` admits no primitive, collection or host value \
                     that satisfies an instance: cast to the instance the call passes (with \
                     the type arguments written), or test the value with `typeof` or a type \
                     guard"
                ),
            ),
        };
        self.refuse_rejected(node, &construct, help, (note_at, note))
    }

    /// The STC0025 error of a write whose target is the cast `cast`
    /// (`(a as number) = 4`, I-195), a planned refusal
    /// of row `cast-write-target` (`Proposed`): TypeScript's flow walk does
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
    /// is a reference through a `satisfies`, a planned refusal of row
    /// `cast-write-target` (`Proposed`): TypeScript neither checks the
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
    /// context, `x as typeof x`, a generic function to its own type).
    pub(super) fn transparent_operand(&self, node: Node) -> Option<Node> {
        match node.kind(self.ast) {
            SyntaxKind::SatisfiesExpression => Some(node.expression(self.ast)),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if self.is_identity_cast(node) =>
            {
                Some(node.expression(self.ast))
            }
            _ => None,
        }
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

    /// Whether the cast `node` is to its operand's own type, by the
    /// checker's records of the two.
    pub(super) fn is_identity_cast(&self, node: Node) -> bool {
        crate::call_like::is_identity_cast(self.checker, self.ast, node)
    }
}

/// What of a checked cast's target the back end cannot test, by the row
/// that refuses it.
#[derive(Clone)]
pub(super) enum Untested {
    /// A type computed from type parameters, a utility's application or a
    /// string mapping (row `cast-erased`): that part.
    Erased(Type),
    /// A function type, an interface of an object's shape with a method or
    /// a signature, an interface the run time tests as any object, a class
    /// (row `cast-targets`): that part.
    Callable(Type),
    /// An interface's instance at type parameters that a primitive, a
    /// collection or a host value may satisfy (I-116).
    Instance(Type),
}
