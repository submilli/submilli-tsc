//! Higher-order inference (INT-051, D-345, D-347): the reading of a call
//! whose type arguments are free at it, which the lowering
//! (`lowering::higher_order`) and the rule of row
//! `generic-value-conversions` (`generic_conversions`, STC0036) share, so
//! that the rule rejects exactly the calls the lowering has no instance
//! for.
//!
//! Where a call's callee declares a plain function result and an argument
//! is a generic function value (`pipe(id)` of a `pipe<A, B>(f: (a: A) =>
//! B): (a: A) => B`), TypeScript's higher-order inference passes the
//! argument's own type parameters to the call (`A = T`, `B = T`) and gives
//! the call a generic result of them (`<T>(a: T) => T`; the checker's
//! `instantiateTypeWithSingleGenericCallSignature`, whose
//! `inferredTypeParameters` `getSignatureInstantiation` makes the result
//! signature's own). Those type arguments are free at the call. The call
//! is exact where its result is instantiated once, at one place the tree
//! can see ([`instance`]): the callee of a call, a branch of a conditional
//! callee, a flow to a plain function type. Anywhere else the result is
//! held as a generic value (`const h = pipe(id)`), whose calls would each
//! instantiate it again while the call ran once: the rule rejects it in
//! `submilli` mode (the operator, D-347), until upstream's back end has a
//! design of reified generics that carries such type arguments (INT-047).
//!
//! The same holds for a call held at a generic function type whose own
//! type parameters TypeScript infers the call's type arguments from
//! (`const g: <U>(u: U) => U = pipe(id)` is `pipe<U, U>(id)`, whose `U`
//! no scope of the call declares; [`free_contextual_type`]).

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

use rustc_hash::{FxHashMap, FxHashSet};

use super::{ArgumentPositions, RootConversion};
use crate::ast::Ast;
use crate::prelude::{
    Checker, ContextFlags, InferenceContextId, Node, ObjectFlags, SignatureId, SignatureKind,
    SyntaxKind, TypeData, TypeFlags, TypeId,
};

/// The instances of the generic branches of conditional callees, by the
/// branch (`generic_conversions::conditional_callee`): its type arguments
/// and the checker's type of the instance.
pub(crate) type BranchInstances = FxHashMap<Node, (Vec<TypeId>, TypeId)>;

/// The one instance a higher-order call's generic result is given where
/// it is used.
pub(crate) struct Instance {
    /// The type arguments of the result's type parameters, one each.
    pub(crate) arguments: Vec<TypeId>,
    /// The checker's type of the instance.
    pub(crate) ty: TypeId,
    /// The plain function type the result flows to, where it is converted
    /// there (the relation's instance, which the checker related to it).
    pub(crate) slot: Option<TypeId>,
}

/// The generic result signature of the call `node` where TypeScript's
/// higher-order inference gave it one (see the module documentation): the
/// call's resolved signature's result, of one call signature whose type
/// parameters the inference made.
pub(crate) fn generic_result(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
) -> Option<SignatureId> {
    if !matches!(
        node.kind(ast),
        SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression
    ) {
        return None;
    }
    let resolved = checker.typed_facts().expression(node)?.signature?;
    if !infers_a_generic_result(checker, resolved) {
        return None;
    }
    let result = checker.get_return_type_of_signature(resolved);
    match checker
        .get_signatures_of_type(result, SignatureKind::CALL)
        .as_ref()
    {
        [signature] if !checker.sig(*signature).type_parameters.is_empty() => Some(*signature),
        _ => None,
    }
}

/// Whether the call that resolved to `resolved` has a generic result
/// where its callee's declared one is plain: TypeScript's higher-order
/// inference (`pipe(id)` is `<T>(a: T) => T`, `getSignatureInstantiation`
/// with inferred type parameters), whose type arguments are the
/// argument's own type parameters, free at the call (D-323).
pub(crate) fn infers_a_generic_result(checker: &mut Checker<'_>, resolved: SignatureId) -> bool {
    let target = checker.sig(resolved).target;
    if target.is_nil() {
        return false;
    }
    let result = checker.get_return_type_of_signature(resolved);
    let declared = checker.get_return_type_of_signature(target);
    // (A declared result of a type parameter instantiated at a generic
    // function type, `id(id)`, is that type argument's, no inference's,
    // a type parameter bounded by a function type's too: TypeScript's
    // `isGenericFunctionReturningFunction` asks for an object type.)
    if !checker.ty(declared).flags.intersects(TypeFlags::OBJECT) {
        return false;
    }
    let declared_plain = match checker
        .get_signatures_of_type(declared, SignatureKind::CALL)
        .as_ref()
    {
        [signature] => checker.sig(*signature).type_parameters.is_empty(),
        _ => false,
    };
    declared_plain && super::is_generic_function_type(checker, result)
}

/// Whether the callee `callee` is a conditional (in parentheses or not,
/// nested or not) a branch of which is a higher-order call
/// ([`generic_result`]): its generic branches are instantiated at the
/// call's type arguments (`generic_conversions::conditional_callee`).
pub(crate) fn has_higher_order_branch(checker: &mut Checker<'_>, ast: &Ast, callee: Node) -> bool {
    let skip = super::skip_passing;
    let root = skip(ast, callee);
    if root.kind(ast) != SyntaxKind::ConditionalExpression {
        return false;
    }
    // (Its nested conditionals through parentheses, as `conditional_callee`
    // reads them; a leaf through a `!` or a comma too.)
    let mut pending = vec![root];
    while let Some(part) = pending.pop() {
        let part = super::skip_parentheses(ast, part);
        if part.kind(ast) == SyntaxKind::ConditionalExpression {
            pending.push(part.when_false(ast));
            pending.push(part.when_true(ast));
        } else if generic_result(checker, ast, skip(ast, part)).is_some() {
            // (A branch through a `!` or a comma, recorded at the wrapper,
            // `branch_instance`.)
            return true;
        }
    }
    false
}

/// The instance the higher-order call `node` of the generic result
/// signature `result` is given where it is used, if it is used at one
/// place the tree sees: as a generic branch of a conditional callee (in
/// `branches`, at the call's type arguments), as the callee of a call (through
/// parentheses, a `!` or a comma or not; at that call's type arguments, its signature an
/// instance of the result's), or where it flows to a plain function type
/// (the relation's instance, `instantiateSignatureInContextOf`). `None`
/// where the result is held as a generic value.
pub(crate) fn instance(
    checker: &mut Checker<'_>,
    ast: &Ast,
    positions: &mut ArgumentPositions,
    branches: &BranchInstances,
    node: Node,
    result: SignatureId,
) -> Option<Instance> {
    let count = checker.sig(result).type_parameters.len();
    let instance = if let Some((arguments, ty)) = branch_instance(ast, branches, node) {
        Instance {
            arguments: arguments.clone(),
            ty: *ty,
            slot: None,
        }
    } else if let Some(instantiation) = instantiation_of(ast, node) {
        // An instantiation expression of the result (`pipe(id)<number>`,
        // I-360) fixes its instance: the one call signature of its type,
        // an instance of the result's at its type arguments.
        let ty = checker.typed_facts().expression(instantiation)?.ty;
        let signatures = checker.get_signatures_of_type(ty, SignatureKind::CALL);
        let mut each = signatures.iter();
        let (Some(signature), None) = (each.next(), each.next()) else {
            return None;
        };
        let signature = *signature;
        if checker.sig(signature).target != result {
            return None;
        }
        Instance {
            arguments: checker.resolved_type_arguments(signature)?.to_vec(),
            ty,
            slot: None,
        }
    } else if let Some(call) = call_of_callee(ast, node) {
        let called = checker.typed_facts().expression(call)?.signature?;
        // (The call resolved to an instance of the result's signature.)
        if checker.sig(called).target != result {
            return None;
        }
        let arguments: Vec<TypeId> = checker.resolved_type_arguments(called)?.to_vec();
        let ty = checker.get_or_create_type_from_signature(called);
        Instance {
            arguments,
            ty,
            slot: None,
        }
    } else {
        instance_at_slot(checker, ast, positions, node, result)?
    };
    (instance.arguments.len() == count).then_some(instance)
}

/// Whether `parent` passes the value of its operand `child` on as it is:
/// parentheses, a `!`, a comma of which it is the right operand (the
/// upward form of [`super::skip_passing`]).
fn passes_on(ast: &Ast, parent: Node, child: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => true,
        SyntaxKind::BinaryExpression => {
            parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                && parent.right(ast) == child
        }
        _ => false,
    }
}

/// The instance of the branch of a conditional callee that `node` is, as
/// it is or through what passes it on ([`super::skip_passing`]: a `!`, a
/// comma's right operand, parentheses), where the branch is recorded.
fn branch_instance<'b>(
    ast: &Ast,
    branches: &'b BranchInstances,
    node: Node,
) -> Option<&'b (Vec<TypeId>, TypeId)> {
    let mut at = node;
    loop {
        if let Some(instance) = branches.get(&at) {
            return Some(instance);
        }
        let parent = at.parent(ast);
        if !passes_on(ast, parent, at) {
            return None;
        }
        at = parent;
    }
}

/// The instantiation expression whose expression is `node` (in
/// parentheses), if it is one: `pipe(id)<number>`.
fn instantiation_of(ast: &Ast, node: Node) -> Option<Node> {
    let mut child = node;
    let mut parent = node.parent(ast);
    // Up the parentheses: bounded by the source's size.
    while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
        child = parent;
        parent = parent.parent(ast);
    }
    (parent.kind(ast) == SyntaxKind::ExpressionWithTypeArguments && parent.expression(ast) == child)
        .then_some(parent)
}

/// The call whose callee is `node`, if it is one: its result is called
/// there. The callee is `node` through what passes a value on as it is:
/// parentheses, a `!`, the right operand of a comma.
fn call_of_callee(ast: &Ast, node: Node) -> Option<Node> {
    let mut child = node;
    let mut parent = node.parent(ast);
    while passes_on(ast, parent, child) {
        child = parent;
        parent = parent.parent(ast);
    }
    let is_call = matches!(
        parent.kind(ast),
        SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression
    );
    (is_call && crate::call_like::callee_of(ast, parent) == child).then_some(parent)
}

/// The instance of the generic result signature `result` of `node` where
/// the value flows to a plain function type (`root_conversion`'s
/// `Instantiate`): the relation's type arguments, the instance's type and
/// the slot's member.
fn instance_at_slot(
    checker: &mut Checker<'_>,
    ast: &Ast,
    positions: &mut ArgumentPositions,
    node: Node,
    result: SignatureId,
) -> Option<Instance> {
    let RootConversion::Instantiate { member, signature } =
        super::root_conversion(checker, ast, positions, node)
    else {
        return None;
    };
    let instantiated = checker.instantiate_signature_in_context_of(
        result,
        signature,
        InferenceContextId::NIL,
        None,
    );
    let arguments: Vec<TypeId> = checker.resolved_type_arguments(instantiated)?.to_vec();
    let ty = checker.get_or_create_type_from_signature(instantiated);
    Some(Instance {
        arguments,
        ty,
        slot: Some(member),
    })
}

/// The generic function type the call `node` is held at where TypeScript
/// infers its type arguments from that type's own type parameters, which
/// no scope of the call declares: `const g: <U>(u: U) => U = pipe(id)` is
/// `pipe<U, U>(id)` (`inferTypeArguments` infers from a generic contextual
/// signature's uninstantiated form, `getSignatureInstantiationWithoutFillingInTypeArguments`).
/// Which type arguments name such a type parameter is [`Names::in_type`]'s,
/// within the program's budget ([`HeldWalks`], [`HELD_BUDGET`]); a walk cut short by
/// it or by its depth is [`Held::Undecided`]. `None` for any other call.
pub(crate) fn free_contextual_type(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
    walks: &mut HeldWalks,
) -> Option<Held> {
    if !matches!(
        node.kind(ast),
        SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression
    ) {
        return None;
    }
    let resolved = checker.typed_facts().expression(node)?.signature?;
    let arguments = checker.resolved_type_arguments(resolved)?;
    if arguments.is_empty() {
        return None;
    }
    checker.begin_query();
    let contextual = checker.get_contextual_type(node, ContextFlags::NONE);
    if contextual.is_nil() {
        return None;
    }
    let parameters: Vec<TypeId> = match checker
        .get_signatures_of_type(contextual, SignatureKind::CALL)
        .as_ref()
    {
        [signature] => checker.sig(*signature).type_parameters.to_vec(),
        _ => return None,
    };
    if parameters.is_empty() {
        return None;
    }
    let unknown = checker.unknown_type;
    let elsewhere = vec![unknown; parameters.len()];
    let mapper = checker.new_type_mapper(&parameters, &elsewhere);
    let mut names = Names {
        parameters: &parameters,
        bound: vec![(Vec::new(), Some(mapper))],
        seen: FxHashSet::default(),
        walks,
    };
    let mut undecided = false;
    for argument in arguments.iter() {
        match names.in_type(checker, *argument) {
            Walked::Named => return Some(Held::Named(contextual)),
            Walked::Clean => {}
            Walked::Undecided => undecided = true,
        }
    }
    undecided.then_some(Held::Undecided)
}

/// A call held at a generic function type whose own type parameters its
/// type arguments may name ([`free_contextual_type`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// They name one, free: the call held at the generic function type,
    /// the rule's STC0036.
    Named(TypeId),
    /// The walk was cut short (by the budget or its depth) before it
    /// found one or looked at every part: the rule reports nothing (it
    /// rejects what it found), and the lowering refuses the call as held
    /// (fail-safe, as D-330 and D-339 refuse an undecided flow: lowered,
    /// a type argument that names a type parameter a closure around binds
    /// again would be written as that one).
    Undecided,
}

/// What [`Names::in_type`] found.
enum Walked {
    Named,
    Clean,
    Undecided,
}

/// How many types the walks of [`Names::in_type`] look at and push in one
/// program, at most (each caller, the rule and the lowering, has its own,
/// spent in its own order); past it, a walk is undecided ([`Held`]).
pub(crate) const HELD_BUDGET: usize = 1 << 15;

/// What [`Names::visit`] finds at a type.
enum Visit {
    /// It names a type parameter free.
    Named,
    /// The budget is spent.
    Cut,
    /// It names none, and has no part to look into; `open` where it may
    /// hold a type parameter all the same (one bound, or one of another
    /// type), so what holds it is not closed.
    Leaf { open: bool },
    /// Its parts, each with its set of bound type parameters.
    Parts(Vec<(TypeId, usize)>),
}

/// A type on the path of [`Names::in_type`], with its parts, the next one
/// to look into, and whether it may hold a type parameter (one was met
/// below it, or a part was cut or met again).
struct NamesFrame {
    t: TypeId,
    parts: Vec<(TypeId, usize)>,
    next: usize,
    open: bool,
}

/// What the walks of [`free_contextual_type`] of one program may still
/// look at, and the types they found closed, which hold no type parameter
/// at all (each caller, the rule and the lowering, has its own).
pub(crate) struct HeldWalks {
    budget: usize,
    closed: FxHashSet<TypeId>,
}

impl Default for HeldWalks {
    fn default() -> Self {
        HeldWalks {
            budget: HELD_BUDGET,
            closed: FxHashSet::default(),
        }
    }
}

/// Whether types name any of `parameters` free ([`free_contextual_type`]).
struct Names<'p, 'w> {
    parameters: &'p [TypeId],
    /// The type parameters bound by the generic signatures a walk entered,
    /// one set each (the first empty), with the mapper of `parameters`
    /// but those to `unknown` (`None` where every one is bound).
    bound: Vec<(Vec<TypeId>, Option<crate::prelude::MapperId>)>,
    /// Each type looked at, with its set of `bound`.
    seen: FxHashSet<(TypeId, usize)>,
    walks: &'w mut HeldWalks,
}

impl Names<'_, '_> {
    /// Whether `t` names one of the type parameters, free: it is one that
    /// no generic signature around it inside `t` binds, or a type it is
    /// made of does: its call signatures' parameters and results (a generic
    /// one's own type parameters bound there: the contextual generic type
    /// itself as a type argument, `id(ident)` at `typeof ident`, names none
    /// free), its properties, its index signatures' values, a reference's
    /// or an alias's type arguments, a union's or an intersection's
    /// members. A type built from type parameters that is no object (an
    /// indexed access, a conditional, `keyof`) names one where the
    /// checker's instantiation of it with the free ones mapped to `unknown`
    /// is another type by the identity relation (an instantiation the
    /// caches do not keep, a deferred conditional type's, is identical to
    /// it). The walk is depth first, bounded as the rule's walks are: a
    /// part past [`super::MAX_DEPTH`] levels leaves the walk undecided; a
    /// part where a type of one recursion identity recurs on the path as
    /// the checker's `isDeeplyNestedType` stops it ([`super::MAX_NESTING`]:
    /// an alias that expands at each level) is complete as it is (its
    /// deeper expansions hold what it does, as the rule's walks take it).
    /// Each type is looked at once in each set of bound ones, and a type
    /// found closed (no type parameter below it, nothing cut) is never
    /// looked into again in the program; each type looked at or pushed is
    /// charged to the budget, and past it the walk is undecided.
    fn in_type(&mut self, checker: &mut Checker<'_>, t: TypeId) -> Walked {
        let mut frames: Vec<NamesFrame> = Vec::new();
        let mut path: Vec<TypeId> = Vec::new();
        let mut next = Some((t, 0usize));
        let mut too_deep = false;
        loop {
            if let Some((t, bound)) = next.take() {
                match self.visit(checker, t, bound) {
                    Visit::Named => return Walked::Named,
                    Visit::Cut => return Walked::Undecided,
                    Visit::Leaf { open } => {
                        if open && let Some(frame) = frames.last_mut() {
                            frame.open = true;
                        }
                    }
                    Visit::Parts(parts) => {
                        frames.push(NamesFrame {
                            t,
                            parts,
                            next: 0,
                            open: false,
                        });
                        path.push(t);
                    }
                }
            }
            let Some(frame) = frames.last_mut() else {
                return if too_deep {
                    Walked::Undecided
                } else {
                    Walked::Clean
                };
            };
            let Some(part) = frame.parts.get(frame.next).copied() else {
                let (done, open) = (frame.t, frame.open);
                frames.pop();
                path.pop();
                match frames.last_mut() {
                    Some(parent) if open => parent.open = true,
                    _ if !open => {
                        self.walks.closed.insert(done);
                    }
                    _ => {}
                }
                continue;
            };
            frame.next = frame.next.saturating_add(1);
            if path.len() >= super::MAX_DEPTH {
                too_deep = true;
                frame.open = true;
                continue;
            }
            if checker.is_deeply_nested_type(part.0, &path, super::MAX_NESTING) {
                frame.open = true;
                continue;
            }
            next = Some(part);
        }
    }

    /// What [`Self::in_type`] finds at `t`, in the set `bound` of bound
    /// type parameters.
    fn visit(&mut self, checker: &mut Checker<'_>, t: TypeId, bound: usize) -> Visit {
        // (Before the charge: a type that holds no type parameter costs a
        // look, which its holder paid for when it pushed it.)
        if self.walks.closed.contains(&t) || !checker.could_contain_type_variables(t) {
            return Visit::Leaf { open: false };
        }
        if !self.charge(1) {
            return Visit::Cut;
        }
        // (Met again: open, as what it holds may still be being looked at.)
        if !self.seen.insert((t, bound)) {
            return Visit::Leaf { open: true };
        }
        let Some((bound_here, mapper)) = self.bound.get(bound) else {
            return Visit::Leaf { open: true };
        };
        if self.parameters.contains(&t) && !bound_here.contains(&t) {
            return Visit::Named;
        }
        let flags = checker.ty(t).flags;
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            if let Some(mapper) = *mapper
                && !flags.intersects(TypeFlags::TYPE_PARAMETER)
            {
                let instantiated = checker.instantiate_type(t, mapper);
                if instantiated != t && !checker.is_type_identical_to(instantiated, t) {
                    return Visit::Named;
                }
            }
            return Visit::Leaf { open: true };
        }
        let mut parts = Vec::new();
        Self::parts(checker, t, bound, &mut parts, |signature, checker| {
            self.bound_by(checker, bound, signature)
        });
        if !self.charge(parts.len()) {
            return Visit::Cut;
        }
        Visit::Parts(parts)
    }

    /// Charges `count` to the budget: whether it held.
    fn charge(&mut self, count: usize) -> bool {
        match self.walks.budget.checked_sub(count) {
            Some(left) => {
                self.walks.budget = left;
                true
            }
            None => {
                self.walks.budget = 0;
                false
            }
        }
    }

    /// The set of `bound` with the type parameters of `signature` added
    /// (its index; the same where it has none or adds none).
    fn bound_by(
        &mut self,
        checker: &mut Checker<'_>,
        bound: usize,
        signature: SignatureId,
    ) -> usize {
        let own: Vec<TypeId> = checker
            .sig(signature)
            .type_parameters
            .iter()
            .copied()
            .filter(|parameter| self.parameters.contains(parameter))
            .collect();
        let Some((around, _)) = self.bound.get(bound) else {
            return bound;
        };
        if own.iter().all(|parameter| around.contains(parameter)) {
            return bound;
        }
        let mut set = around.clone();
        set.extend(
            own.into_iter()
                .filter(|parameter| !around.contains(parameter)),
        );
        set.sort_unstable();
        if let Some(index) = self.bound.iter().position(|(other, _)| *other == set) {
            return index;
        }
        let (sources, targets): (Vec<TypeId>, Vec<TypeId>) = self
            .parameters
            .iter()
            .filter(|parameter| !set.contains(parameter))
            .map(|parameter| (*parameter, checker.unknown_type))
            .unzip();
        let mapper = (!sources.is_empty()).then(|| checker.new_type_mapper(&sources, &targets));
        self.bound.push((set, mapper));
        self.bound.len().saturating_sub(1)
    }

    /// Pushes the parts of `t` the walk looks into, each with its set of
    /// bound type parameters (`enter` gives a signature's).
    fn parts(
        checker: &mut Checker<'_>,
        t: TypeId,
        bound: usize,
        pending: &mut Vec<(TypeId, usize)>,
        mut enter: impl FnMut(SignatureId, &mut Checker<'_>) -> usize,
    ) {
        let flags = checker.ty(t).flags;
        match &checker.ty(t).data {
            TypeData::Union(union) => {
                pending.extend(
                    union
                        .union_or_intersection
                        .types
                        .iter()
                        .map(|t| (*t, bound)),
                );
                return;
            }
            TypeData::Intersection(intersection) => {
                pending.extend(
                    intersection
                        .union_or_intersection
                        .types
                        .iter()
                        .map(|t| (*t, bound)),
                );
                return;
            }
            _ => {}
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            return;
        }
        // (An alias's type arguments, which its expansions may hold below
        // the levels the walk looks at.)
        if let Some(alias) = checker.ty(t).alias.clone() {
            pending.extend(alias.type_arguments.iter().map(|t| (*t, bound)));
        }
        if checker
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::REFERENCE)
        {
            pending.extend(checker.get_type_arguments(t).iter().map(|t| (*t, bound)));
            return;
        }
        for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
            for signature in checker.get_signatures_of_type(t, kind).iter() {
                let inside = enter(*signature, checker);
                let count = checker.get_parameter_count(*signature);
                for position in 0..count {
                    pending.push((checker.get_type_at_position(*signature, position), inside));
                }
                pending.push((checker.get_return_type_of_signature(*signature), inside));
            }
        }
        for property in checker.get_properties_of_type(t).iter() {
            pending.push((checker.get_type_of_symbol(*property), bound));
        }
        for index in checker.get_index_infos_of_type(t).iter() {
            pending.push((checker.index_info(*index).value_type, bound));
        }
    }
}
