//! What an operator, a call and a loop do with an element of an empty array, where TypeScript
//! inferred the type of the value without it (PRF-426, I-3777; D-2084): `const c = (o = []);
//! const h = w ? c[0]! : "none"; for (const x of h) …; h + 1;` of an `o: (string | number)[]`.
//!
//! TypeScript types each of these by its operands. It is asked again, by the checker's own
//! functions, with the type that an operand has with what the holder of the array gives the
//! element beside the value's own: what it reports of that, and not of its own types, is the
//! error of the program ([`Checker::strict_check_operation`]). Where it takes them, and gives
//! another type for the result (`c[0]! + 1` of a `string[]`), that is what the result holds
//! ([`Checker::empties_of_an_operation`]).
//!
//! What it does not own: an access of a member ([`super::empty_uses`]), and the operators that
//! give an operand as it is (`??`, `&&`, a comma), which are followed
//! ([`super::held_empties`]). An equality takes any two types that one of them may be of the
//! other, so that a wider one adds no error.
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

use super::held_empties::{DEPTH, HeldPart, Holder, STEPS};
use super::member_variance::ARRAY_INVARIANCE;
use super::met_values::{Read, function_around};
use super::written_types::makes_a_number;
use super::written_values::{object_ways, past_non_null, past_transparent};
use crate::prelude::*;

/// Most values that one operand is followed to, for what no operator made.
const WAYS: usize = 256;

/// What TypeScript types by the types of its operands.
#[derive(Clone, Copy, Debug)]
enum Operation {
    /// A binary operator of two values, or the assignment of one (`+=`).
    Binary { left: Node, right: Node },
    /// A prefix or a postfix operator.
    Unary { operand: Node },
    /// A call, or a `new`, of a value.
    Call { callee: Node },
    /// The access of an element by a value.
    Index { object: Node, index: Node },
    /// A loop, a spread, a `yield*` or an array's pattern over a value.
    Iteration { over: Node, of: IterationUse },
}

/// The types of the operands of an operation: of a binary one, two.
type Operands = (TypeId, TypeId);

/// What an operator gives.
#[derive(Clone)]
pub(super) struct Made {
    /// TypeScript's type of it.
    own: TypeId,
    /// What the holders of the empty arrays make of it.
    held: Rc<[HeldPart]>,
}

impl Operation {
    /// The operation that `node` is; none of any other node, and of an operator that gives an
    /// operand as it is, or takes any.
    fn of(ast: &Ast, node: Node) -> Option<Self> {
        match node.kind(ast) {
            SyntaxKind::BinaryExpression => {
                let (left, right) = (node.left(ast), node.right(ast));
                if is_array_pattern(ast, node) {
                    return Some(Operation::Iteration {
                        over: right,
                        of: IterationUse::DESTRUCTURING,
                    });
                }
                is_typed_by_both(node.operator_token(ast).kind(ast))
                    .then_some(Operation::Binary { left, right })
            }
            SyntaxKind::PrefixUnaryExpression => {
                (node.operator(ast) != SyntaxKind::ExclamationToken).then(|| Operation::Unary {
                    operand: node.operand(ast),
                })
            }
            SyntaxKind::PostfixUnaryExpression => Some(Operation::Unary {
                operand: node.operand(ast),
            }),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                let callee = node.expression(ast);
                (!matches!(
                    callee.kind(ast),
                    SyntaxKind::SuperKeyword | SyntaxKind::ImportKeyword
                ))
                .then_some(Operation::Call { callee })
            }
            SyntaxKind::TaggedTemplateExpression => Some(Operation::Call {
                callee: node.tag(ast),
            }),
            SyntaxKind::ElementAccessExpression => Some(Operation::Index {
                object: node.expression(ast),
                index: node.argument_expression(ast),
            }),
            SyntaxKind::ForOfStatement => {
                let of = if node.await_modifier(ast).is_some() {
                    IterationUse::FOR_AWAIT_OF
                } else {
                    IterationUse::FOR_OF
                };
                Some(Operation::Iteration {
                    over: node.expression(ast),
                    of,
                })
            }
            SyntaxKind::SpreadElement => {
                (!is_assignment_target(ast, node)).then(|| Operation::Iteration {
                    over: node.expression(ast),
                    of: IterationUse::SPREAD,
                })
            }
            SyntaxKind::VariableDeclaration => {
                let value = node.initializer(ast);
                (value.is_some() && node.name(ast).kind(ast) == SyntaxKind::ArrayBindingPattern)
                    .then_some(Operation::Iteration {
                        over: value,
                        of: IterationUse::DESTRUCTURING,
                    })
            }
            SyntaxKind::YieldExpression => {
                let around = function_around(ast, node);
                let is_async = around.is_some() && is_async_function(ast, around);
                let of = if is_async {
                    IterationUse::ASYNC_YIELD_STAR
                } else {
                    IterationUse::YIELD_STAR
                };
                node.asterisk_token(ast)
                    .is_some()
                    .then(|| Operation::Iteration {
                        over: node.expression(ast),
                        of,
                    })
            }
            _ => None,
        }
    }

    /// Its operands whose elements are asked for: the second is none, but of a binary one.
    fn operands(self) -> [Option<Node>; 2] {
        match self {
            Operation::Binary { left, right } => [Some(left), Some(right)],
            Operation::Unary { operand } => [Some(operand), None],
            Operation::Call { callee } => [Some(callee), None],
            Operation::Index { index, .. } => [Some(index), None],
            Operation::Iteration { over, .. } => [Some(over), None],
        }
    }
}

impl Checker<'_> {
    /// The check that the operation that `node` is, if it is one, takes what the holder of an
    /// empty array gives an element that an operand may be.
    pub(super) fn strict_check_operation(&mut self, node: Node) {
        let Some(operation) = Operation::of(self.ast, node) else {
            return;
        };
        let [first, second] = operation.operands().map(|operand| {
            operand.filter(|&operand| {
                self.may_hold_an_empty_array(operand) && !self.is_told_where_given(operand)
            })
        });
        if first.or(second).is_none() {
            return;
        }
        let held = self.operands_held(
            operation,
            |c, operand| c.known_of_an_operation(operand).map(|made| made.own),
            |c, operand| {
                if Some(operand) == first || Some(operand) == second {
                    c.empties_at(operand)
                } else {
                    Vec::new()
                }
            },
        );
        let Some((own, held)) = held.filter(|(own, held)| own != held) else {
            return;
        };
        let (_, reported) = self.operated((node, operation), held);
        let Some(error) = reported.into_iter().next() else {
            return;
        };
        // (TypeScript relates what `h.v += x` makes to the type that it gave `h.v`, which an
        // operator may have told.)
        if let Operation::Binary { left, .. } = operation
            && u32::try_from(error.code()) == Ok(diag::Type_0_is_not_assignable_to_type_1.code())
            && self.made_by_the_assignment(left) == Some(node)
            && self.is_typed_by_what_was_made(left)
        {
            return;
        }
        // (TypeScript has the error of its own types, but of a spread of a `never` in an array,
        // which it takes for one.)
        let is_taken = matches!(operation, Operation::Iteration { of, .. }
            if of == IterationUse::SPREAD)
            && self.is_never(own.0);
        let (_, of_its_own) = self.operated((node, operation), own);
        if is_taken || of_its_own.is_empty() {
            self.report_of_an_empty_array(vec![error], Some(ARRAY_INVARIANCE), None);
        }
    }

    /// Adds to `found` what the operation `node` gives, where TypeScript gives it another type for
    /// what the holders of its operands' empty arrays give these; nothing where that is an error.
    /// A sum of many is followed from its first operand on, each once.
    pub(super) fn empties_of_an_operation(
        &mut self,
        node: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let mut sums = vec![node];
        let mut at = node;
        while let Some(&first) = operands_of(self.ast, at).first() {
            at = past_transparent(self.ast, first);
            if operands_of(self.ast, at).is_empty() || self.known_of_an_operation(at).is_some() {
                break;
            }
            sums.push(at);
        }
        let mut before = None;
        for sum in sums.into_iter().rev() {
            let given = match self.known_of_an_operation(sum) {
                Some(known) => known,
                // (Each has a budget of its own, as what is found is kept.)
                None if self.is_following() => {
                    self.found_of_an_operation((sum, before), (&mut *steps, depth))
                }
                None => {
                    let given = self.found_of_an_operation((sum, before), (&mut { STEPS }, DEPTH));
                    if !self.is_following() && self.strict_check.deciding {
                        let known = &mut self.strict_check.held_empties.operations;
                        known.insert(sum, given.clone());
                    }
                    given
                }
            };
            before = Some((sum, given));
        }
        if let Some((_, given)) = before {
            found.extend(given.held.iter().cloned());
        }
    }

    fn known_of_an_operation(&self, node: Node) -> Option<Made> {
        let known = &self.strict_check.held_empties.operations;
        known.get(&past_transparent(self.ast, node)).cloned()
    }

    /// See [`Checker::empties_of_an_operation`], of `node`, by what was found of the operand
    /// `before`, where that is one.
    fn found_of_an_operation(
        &mut self,
        (node, before): (Node, Option<(Node, Made)>),
        (steps, depth): (&mut usize, usize),
    ) -> Made {
        let mut made = Made {
            own: TypeId::NIL,
            held: Rc::from([]),
        };
        let Some(operation) = Operation::of(self.ast, node) else {
            return made;
        };
        let (mut is_unsure, mut is_made) = (false, false);
        let of_before = |c: &Self, operand: Node| match &before {
            Some((known, given)) if *known == past_transparent(c.ast, operand) => Some(given),
            _ => None,
        };
        let held = self.operands_held(
            operation,
            |c, operand| of_before(c, operand).map(|given| given.own),
            |c, operand| {
                let mut inner = Vec::new();
                match of_before(c, operand) {
                    Some(given) => inner.extend(given.held.iter().cloned()),
                    None => c.empties_of(operand, (&mut *steps, depth), &mut inner),
                }
                is_unsure |= inner.iter().any(|held| held.is_unsure);
                is_made |= inner.iter().any(|held| held.is_made);
                c.strict_check.held_empties.is_any_made_of_readers |= inner
                    .iter()
                    .any(|held| matches!(held.holder, Holder::Readers(_)));
                inner
            },
        );
        let Some((own, held)) = held else {
            return made;
        };
        (made.own, _) = self.operated((node, operation), own);
        if held == own || made.own.is_nil() {
            return made;
        }
        let (result, reported) = self.operated((node, operation), held);
        let is_more = reported.is_empty()
            && result.is_some()
            && !self.is_type_assignable_to(result, made.own);
        if is_more {
            let never = self.never_type;
            made.held = Rc::from([HeldPart {
                is_given: true,
                is_unsure,
                is_made: is_made || self.is_never(own.0) || self.is_never(own.1),
                ..HeldPart::of_a_place(Vec::new(), result, never)
            }]);
        }
        made
    }

    /// The assignment to `target` whose operator makes the value that it gives (`r += x`), and not
    /// its right operand alone.
    pub(super) fn made_by_the_assignment(&self, target: Node) -> Option<Node> {
        let ast = self.ast;
        let assignment = target.parent(ast);
        (assignment.is_some()
            && assignment.kind(ast) == SyntaxKind::BinaryExpression
            && assignment.left(ast) == target
            && is_assignment_operator(assignment.operator_token(ast).kind(ast))
            && !self.is_aliasing_assignment(assignment))
        .then_some(assignment)
    }

    /// The types of the operands of `operation`, which `known` may tell, and the same with what
    /// the holders of the empty arrays that `ask` finds of each give their elements; none where
    /// TypeScript's are not told.
    fn operands_held(
        &mut self,
        operation: Operation,
        known: impl Fn(&Self, Node) -> Option<TypeId>,
        mut ask: impl FnMut(&mut Self, Node) -> Vec<HeldPart>,
    ) -> Option<(Operands, Operands)> {
        let mut both = |c: &mut Self, operand: Option<Node>| {
            let Some(operand) = operand else {
                return (TypeId::NIL, TypeId::NIL);
            };
            // (A check of a sum asks each of its operands again.)
            let own = match known(c, operand) {
                Some(own) if own.is_some() => own,
                _ => c.type_of_value(operand),
            };
            if own.is_nil() {
                return (own, own);
            }
            let held = ask(c, operand);
            // (TypeScript asks the operator its own type of what another one made by itself.)
            let beside = if held
                .iter()
                .any(|held| held.is_made && c.is_an_element(held))
            {
                c.type_beside_what_was_made(operand, own)
            } else {
                own
            };
            let wider = c.type_with_its_elements(beside, &held);
            (own, wider.unwrap_or(own))
        };
        let [first, second] = operation.operands();
        let (first, second) = (both(self, first), both(self, second));
        let is_known = |operands: Operands, operation: Operation| {
            operands.0.is_some()
                && (operands.1.is_some() || !matches!(operation, Operation::Binary { .. }))
        };
        let (own, held) = ((first.0, second.0), (first.1, second.1));
        is_known(own, operation).then_some((own, held))
    }

    /// TypeScript's type of those values that `operand`, of its type `own`, may be which no
    /// operator made of an element of an empty array (`w ? c[0]! + 1 : 5`, D-2108): of a `never`
    /// where that is not told of each.
    fn type_beside_what_was_made(&mut self, operand: Node, own: TypeId) -> TypeId {
        let never = self.never_type;
        // (What is asked within is one of the values itself.)
        if self.is_never(own) || self.strict_check.held_empties.is_asking_beside {
            return never;
        }
        self.strict_check.held_empties.is_asking_beside = true;
        let mut left = WAYS;
        let types = self.types_beside_what_was_made(operand, &mut left);
        self.strict_check.held_empties.is_asking_beside = false;
        // (What a test of the operand leaves.)
        let given = types.map_or(never, |types| self.get_union_type(&types));
        let mut of_own = self.union_members(given);
        of_own.retain(|&member| self.is_type_assignable_to(member, own));
        self.get_union_type(&of_own)
    }

    /// See [`Checker::type_beside_what_was_made`]: the type of each of these values, in `left`
    /// steps.
    fn types_beside_what_was_made(
        &mut self,
        operand: Node,
        left: &mut usize,
    ) -> Option<Vec<TypeId>> {
        let mut types = Vec::new();
        for value in self.values_it_may_be(operand, left)? {
            if !self.is_made_of_none(value, left)? {
                let ty = self.type_of_value(value);
                types.push(self.get_base_type_of_literal_type(ty));
            }
        }
        (!types.contains(&TypeId::NIL)).then_some(types)
    }

    /// Whether `value` is what an operator made of a value that TypeScript types `never`, of one
    /// that another made so, or has one of these.
    fn is_made_of_none(&mut self, value: Node, left: &mut usize) -> Option<bool> {
        let ast = self.ast;
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![value];
        while let Some(value) = pending.pop() {
            if !met.insert(value) {
                continue;
            }
            let operands = operands_of(ast, value);
            if operands.is_empty() {
                let found = self.empties_at(value);
                if (found.iter()).any(|held| held.is_made && held.way.is_empty()) {
                    return Some(true);
                }
            }
            for operand in operands {
                let ty = self.type_of_value(operand);
                if ty.is_some() && self.is_never(ty) {
                    return Some(true);
                }
                pending.extend(self.values_it_may_be(operand, left)?);
            }
        }
        Some(false)
    }

    /// The values that `value` may be, past the ways out of it and the names of variables that the
    /// flow leads them to; none where that is not told of each, or takes more than `left` steps.
    fn values_it_may_be(&mut self, value: Node, left: &mut usize) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut found = Vec::new();
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![value];
        while let Some(value) = pending.pop() {
            *left = left.checked_sub(1)?;
            let value = past_non_null(ast, value);
            if value.is_nil() {
                return None;
            }
            if !met.insert(value) || object_ways(ast, value, &mut pending) {
                continue;
            }
            if value.kind(ast) == SyntaxKind::Identifier {
                pending.extend(self.values_that_a_name_meets(value)?);
            } else {
                found.push(value);
            }
        }
        Some(found)
    }

    /// The values that the flow leads to `name`, of a variable; none where one of them is no value
    /// that is written there.
    fn values_that_a_name_meets(&mut self, name: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let declaration = self.variable_named(name)?;
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration {
            return None;
        }
        let given = self.places_given(declaration)?;
        let met = self.places_met(name, Read::Variable(declaration), &given);
        met.iter()
            .map(|&place| {
                if place.kind(ast) == SyntaxKind::VariableDeclaration {
                    return Some(place.initializer(ast)).filter(|value| value.is_some());
                }
                let target = self.hook_marked_target(place);
                let assignment = target.parent(ast);
                let is_given_alone = assignment.kind(ast) == SyntaxKind::BinaryExpression
                    && assignment.left(ast) == target;
                is_given_alone.then(|| {
                    if self.is_aliasing_assignment(assignment) {
                        assignment.right(ast)
                    } else {
                        assignment
                    }
                })
            })
            .collect()
    }

    /// The type of a value with what the holders of `found` give it, of an element of an empty
    /// array that it may be, beside `own`, TypeScript's; none where that is no more.
    pub(super) fn type_with_its_elements(
        &mut self,
        own: TypeId,
        found: &[HeldPart],
    ) -> Option<TypeId> {
        if self.ty(own).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
            return None;
        }
        let mut types = vec![own];
        for held in found {
            if self.is_an_element(held) {
                types.extend(self.types_of_an_element(held, own));
            }
        }
        let with_its_elements = self.get_union_type(&types);
        (with_its_elements != own).then_some(with_its_elements)
    }

    /// The type that TypeScript gives the operation `node` of operands of the types `operands`
    /// (nil: none), and the errors that it has of them.
    fn operated(
        &mut self,
        (node, operation): (Node, Operation),
        operands: Operands,
    ) -> (TypeId, Vec<Diagnostic>) {
        self.asked_apart(|c| match operation {
            Operation::Binary { left, right } => c.check_binary_like_expression_worker(
                left,
                node.operator_token(c.ast),
                right,
                operands.0,
                operands.1,
                CheckMode::NORMAL,
                node,
            ),
            Operation::Unary { operand } => c.type_of_a_unary(node, operand, operands.0),
            Operation::Call { callee } => c.type_of_a_call((node, callee), operands.0),
            Operation::Index { object, .. } => c.type_of_an_access((node, object), operands.0),
            Operation::Iteration { over, of } => {
                let over_some = c.check_non_null_type(operands.0, over);
                let sent = c.undefined_type;
                c.check_iterated_type_or_element_type(of, over_some, sent, over)
            }
        })
    }

    /// The type of the unary operator `node` of an `operand` of the type `ty`, and its errors: as
    /// [`Checker::check_prefix_unary_expression`] has them.
    fn type_of_a_unary(&mut self, node: Node, operand: Node, ty: TypeId) -> TypeId {
        let operator = node.operator(self.ast);
        let some = self.check_non_null_type(ty, operand);
        if matches!(
            operator,
            SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
        ) {
            self.check_arithmetic_operand_type(
                operand,
                some,
                diag::An_arithmetic_operand_must_be_of_type_any_number_bigint_or_an_enum_type,
                false,
            );
            return self.get_unary_result_type(ty);
        }
        if self.maybe_type_of_kind_considering_base_constraint(ty, TypeFlags::ES_SYMBOL_LIKE) {
            self.error(
                operand,
                diag::The_0_operator_cannot_be_applied_to_type_symbol,
                args![token_to_string(operator)],
            );
        }
        if operator != SyntaxKind::PlusToken {
            return self.get_unary_result_type(ty);
        }
        if self.maybe_type_of_kind_considering_base_constraint(ty, TypeFlags::BIG_INT_LIKE) {
            let base = self.get_base_type_of_literal_type(ty);
            let base = self.type_to_string_exported(base);
            self.error(
                operand,
                diag::Operator_0_cannot_be_applied_to_type_1,
                args![token_to_string(operator), base],
            );
        }
        self.number_type
    }

    /// The type that `access` reads of the value `object` by an index of the type `ty`, and its
    /// errors: as [`Checker::check_element_access_expression`] has them.
    fn type_of_an_access(&mut self, (access, object): (Node, Node), ty: TypeId) -> TypeId {
        let object = self.type_of_value(object);
        if object.is_nil() {
            return object;
        }
        let object = self.get_non_nullable_type(object);
        let flags = match get_assignment_target_kind(self.ast, access) {
            AssignmentKind::NONE => AccessFlags::EXPRESSION_POSITION,
            AssignmentKind::COMPOUND => AccessFlags::WRITING | AccessFlags::EXPRESSION_POSITION,
            _ => AccessFlags::WRITING,
        };
        // (It notes the member that it finds, which the program's own index names.)
        let named = self.symbol_node_links.get(access).resolved_symbol;
        let read = self.get_indexed_access_type_or_undefined(object, ty, flags, access, None);
        self.symbol_node_links.get(access).resolved_symbol = named;
        read
    }

    /// The type of what `call` gives of a `callee` of the type `ty`, and its errors: nil where
    /// TypeScript says nothing of it. As [`Checker::resolve_call_expression`] has them.
    fn type_of_a_call(&mut self, (call, callee): (Node, Node), ty: TypeId) -> TypeId {
        let kind = if call.kind(self.ast) == SyntaxKind::NewExpression {
            SignatureKind::CONSTRUCT
        } else {
            SignatureKind::CALL
        };
        let is_optional = call.kind(self.ast) == SyntaxKind::CallExpression
            && call.question_dot_token(self.ast).is_some();
        let ty = if is_optional {
            self.get_non_nullable_type(ty)
        } else {
            ty
        };
        let called = self.check_non_null_type_with_reporter(
            ty,
            callee,
            &mut |c: &mut Checker, node: Node, facts: TypeFacts| {
                c.report_cannot_invoke_possibly_null_or_undefined_error(node, facts);
            },
        );
        let apparent = self.get_apparent_type(called);
        if self.is_type_any(apparent) {
            return TypeId::NIL;
        }
        let signatures = self.get_signatures_of_type(apparent, kind);
        if signatures.is_empty() {
            self.invocation_error(callee, apparent, kind, None);
            return TypeId::NIL;
        }
        // (It notes the signature that it fails at, which is none of the program's own call.)
        let known = self.signature_links.get(call).resolved_signature;
        let resolved = self.resolve_call(
            call,
            &signatures,
            None,
            CheckMode::NORMAL,
            SignatureFlags::NONE,
            None,
        );
        self.signature_links.get(call).resolved_signature = known;
        if resolved.is_nil() {
            return TypeId::NIL;
        }
        self.get_return_type_of_signature(resolved)
    }

    /// What `ask` gives of the checker, and the errors that it reports: of a question of the
    /// profile's, which are none of the program's yet. The program's own sites within are not
    /// checked again.
    pub(super) fn asked_apart<R>(
        &mut self,
        ask: impl FnOnce(&mut Self) -> R,
    ) -> (R, Vec<Diagnostic>) {
        let reported = std::mem::take(&mut self.diagnostics);
        let suggested = std::mem::take(&mut self.suggestion_diagnostics);
        let deferred = std::mem::take(&mut self.deferred_diagnostic_callbacks);
        let keeping = self.strict_check.fresh.keeping.take();
        let is_elaborating = std::mem::replace(&mut self.strict_check.elaborating, true);
        let held = &mut self.strict_check.held_empties;
        let is_asking = std::mem::replace(&mut held.is_asking_apart, true);
        let answer = self.elaborating_quietly(|c| {
            let answer = ask(c);
            // (That a value is not iterated, TypeScript says after the check.)
            for report in std::mem::take(&mut c.deferred_diagnostic_callbacks) {
                report(c);
            }
            answer
        });
        self.strict_check.held_empties.is_asking_apart = is_asking;
        self.strict_check.elaborating = is_elaborating;
        self.strict_check.fresh.keeping = keeping;
        self.deferred_diagnostic_callbacks = deferred;
        self.suggestion_diagnostics = suggested;
        let found = std::mem::replace(&mut self.diagnostics, reported);
        (answer, found.get_diagnostics(self.ast))
    }
}

/// Whether the operation `node` is the assignment of an array's pattern.
fn is_array_pattern(ast: &Ast, node: Node) -> bool {
    node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && node.left(ast).kind(ast) == SyntaxKind::ArrayLiteralExpression
}

/// Whether TypeScript asks the types of both operands of `operator` for one that it takes: an
/// arithmetic one, its assignment, a comparison or an `instanceof`. (It relates those of an `in`
/// to the types that it takes, which the relations of the program tell.)
fn is_typed_by_both(operator: SyntaxKind) -> bool {
    makes_a_value(operator)
        || matches!(
            operator,
            SyntaxKind::LessThanToken
                | SyntaxKind::LessThanEqualsToken
                | SyntaxKind::GreaterThanToken
                | SyntaxKind::GreaterThanEqualsToken
                | SyntaxKind::InstanceOfKeyword
        )
}

/// Whether `operator` makes a value of a type that those of its operands say.
fn makes_a_value(operator: SyntaxKind) -> bool {
    makes_a_number(operator)
        || matches!(
            operator,
            SyntaxKind::PlusToken | SyntaxKind::PlusEqualsToken
        )
}

/// The operands of `value`, where it is an operator that makes a value of them whose type theirs
/// say, and not one that gives an operand as it is.
pub(super) fn operands_of(ast: &Ast, value: Node) -> Vec<Node> {
    let is_known = match value.kind(ast) {
        SyntaxKind::BinaryExpression => makes_a_value(value.operator_token(ast).kind(ast)),
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => true,
        _ => false,
    };
    let operation = Operation::of(ast, value).filter(|_| is_known);
    operation.map_or_else(Vec::new, |operation| {
        operation.operands().into_iter().flatten().collect()
    })
}
