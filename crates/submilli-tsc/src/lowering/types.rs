//! The checker's types the first lowering expresses (D-154): `number`,
//! `string`, `boolean` and their literal types, `void`, and the types of
//! functions over these (one call signature, no type parameters, every
//! parameter required, no rest, no predicate). Any other type is an STC0025
//! error at the node whose type it is; INT-005 lowers the rest.

use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::compiler_limits::{
    MAX_TYPE_DEPTH, MAX_TYPE_NODES, checked_closure_arity,
};
use submilli_tsc_contract::type_size::{TypeTooLarge, measure};
use submilli_tsc_contract::types::LiteralF64;
use submilli_tsc_contract::{Span, Type};

use super::script::{Lowerer, Step, Stop};
use crate::prelude::{
    LiteralValue, Node, SignatureKind, TypeData, TypeFlags, TypeId, TypePredicateId,
};

/// A lowered type, `None` outside the subset, or a type limit.
type Lowered = Result<Option<Type>, TypeLimit>;

/// The lowering's own budget on the type parts it builds and copies
/// (D-160): every expression, declaration, binding and runtime test keeps
/// a copy of its type, so a large type used in many places is copied as
/// often. Each part copied counts (a node, and a part per 32 bytes of a
/// string literal), kept or not, so the budget
/// bounds the lowering's memory and its work: about 330 MB resident at the
/// limit (measured, see the work item), far above an ordinary script's.
pub(super) const MAX_COPIED_TYPE_PARTS: u64 = 1 << 22;

/// The deepest type the lowering keeps (D-165): the pin's relation stops
/// relating at 100 levels of nesting and answers "maybe"
/// (`relater.go`, `len(r.sourceStack) == 100`), which the checker takes as
/// related, so it would accept a deeper type that is not assignable. A
/// comparison at a type's level `n` runs with at most `n - 1` levels on the
/// relation's stacks, so a type of at most 100 levels is related exactly.
pub(super) const MAX_RELATED_TYPE_DEPTH: u32 = 100;

/// The STC0025 phrase of a type deeper than `MAX_RELATED_TYPE_DEPTH`.
pub(super) fn too_deep() -> String {
    format!(
        "a type nested more than {MAX_RELATED_TYPE_DEPTH} levels deep, which the type checker does not relate"
    )
}

/// The depth of the lowered type of `t`, if it is lowered.
pub(super) fn lowered_depth(lowered: Option<&Option<Type>>) -> Option<u32> {
    let ty = lowered?.as_ref()?;
    measure(ty, MAX_TYPE_NODES, MAX_TYPE_DEPTH)
        .ok()
        .map(|extent| extent.depth)
}

/// The bytes of a string literal type counted as one part.
const BYTES_PER_PART: usize = 32;

/// What a copy of `ty` costs the budget: a part per node, and a part per
/// `BYTES_PER_PART` bytes of each string literal it holds, which a copy
/// copies too. Iterative.
pub(super) fn copy_parts(ty: &Type) -> u64 {
    let mut parts = 0u64;
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        parts = parts.saturating_add(1);
        if let Type::StringLiteral(text) = ty {
            let bytes = u64::try_from(text.len() / BYTES_PER_PART).unwrap_or(u64::MAX);
            parts = parts.saturating_add(bytes);
        }
        submilli_tsc_contract::type_size::for_each_child(ty, |child| pending.push(child));
    }
    parts
}

/// Which type limit a type met.
#[derive(Clone, Copy, Debug)]
pub(super) enum TypeLimit {
    /// A limit of the contract's types (`type_size`: nodes, depth), which
    /// the back end's walks of a type assume.
    Size(TypeTooLarge),
    /// The lowering's budget on copied parts (`MAX_COPIED_TYPE_PARTS`).
    Copies,
}

impl From<TypeTooLarge> for TypeLimit {
    fn from(exceeded: TypeTooLarge) -> Self {
        TypeLimit::Size(exceeded)
    }
}

impl TypeLimit {
    /// The failure at `span`.
    pub(super) fn into_failure(self, span: Option<Span>) -> CompilerFailure {
        match self {
            TypeLimit::Size(exceeded) => exceeded.into_failure(CompilerStage::Infer, span),
            TypeLimit::Copies => CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span,
                message: format!(
                    "lowering copies more than the compiler limit of {MAX_COPIED_TYPE_PARTS} type parts"
                ),
                help: vec![
                    "every expression and declaration carries a copy of its type: use a large type in fewer places, or declare it as an `interface`".into(),
                ],
            },
        }
    }
}

impl Lowerer<'_, '_> {
    /// `t` lowered, or the STC0025 error of its type at `node`, or the type
    /// limit it meets there.
    pub(super) fn lower_type_at(&mut self, t: TypeId, node: Node) -> Step<Type> {
        self.lower_annotated_type_at(t, node, None)
    }

    /// [`lower_type_at`](Self::lower_type_at) of the type of the
    /// declaration `node`, located (its refusal or its type limit) at
    /// `annotation` when it has one, where the type is written, at `node`
    /// otherwise.
    pub(super) fn lower_annotated_type_at(
        &mut self,
        t: TypeId,
        node: Node,
        annotation: Option<Node>,
    ) -> Step<Type> {
        // A type the subset lacks is located where it is written.
        let at = annotation.unwrap_or(node);
        match self.lower_type(t) {
            Ok(Some(lowered)) => Ok(lowered),
            Ok(None) if self.lowered_types.get(&t).is_some_and(Option::is_some) => {
                // Lowered, but deeper than the checker relates.
                Err(self.refuse(at, &too_deep()))
            }
            Ok(None) => Err(self.refuse_type(at, t)),
            Err(exceeded) => {
                let span = self.span(at)?;
                Err(Stop::Failed(exceeded.into_failure(Some(span))))
            }
        }
    }

    /// `t` lowered, once per type: a later use copies it, charged to the
    /// work allowance. A type deeper than `MAX_RELATED_TYPE_DEPTH` is
    /// outside the subset.
    pub(super) fn lower_type(&mut self, t: TypeId) -> Lowered {
        let mut nodes = 0;
        let mut active = Vec::new();
        let lowered = self.lower_type_within(t, 1, &mut nodes, &mut active)?;
        Ok(lowered.filter(|ty| {
            measure(ty, MAX_TYPE_NODES, MAX_RELATED_TYPE_DEPTH)
                .is_ok_and(|extent| extent.depth <= MAX_RELATED_TYPE_DEPTH)
        }))
    }

    /// `t` lowered as a part at `depth` (the root at 1) of a type that has
    /// `nodes` nodes so far, inside the function types `active`. The
    /// contract's limits hold, `MAX_TYPE_NODES` nodes and `MAX_TYPE_DEPTH` levels, and
    /// every part built or copied counts to `MAX_COPIED_TYPE_PARTS`; so the
    /// checker's shared types cannot make the copy grow past them (`typeof f` of a function of two `typeof g`
    /// parameters doubles at each level). A recursive type
    /// (`type F = () => F`) is outside the subset (INT-005 lowers its
    /// back-edge).
    fn lower_type_within(
        &mut self,
        t: TypeId,
        depth: u32,
        nodes: &mut u64,
        active: &mut Vec<TypeId>,
    ) -> Lowered {
        // The recursion's bound: past it the descent has only `MAX_TYPE_NODES`
        // to stop it; the memo's own check meets a copy placed too deep.
        if depth > MAX_TYPE_DEPTH {
            return Err(TypeTooLarge::Depth.into());
        }
        let remaining = MAX_TYPE_NODES.saturating_sub(*nodes);
        let remaining_depth = MAX_TYPE_DEPTH.saturating_sub(depth.saturating_sub(1));
        let memo = match self.lowered_types.get(&t) {
            Some(None) => return Ok(None),
            // Measured before it is copied.
            Some(Some(memo)) => Some(measure(memo, remaining, remaining_depth)?),
            None => None,
        };
        if let Some(extent) = memo {
            if depth.saturating_sub(1).saturating_add(extent.depth) > MAX_TYPE_DEPTH {
                return Err(TypeTooLarge::Depth.into());
            }
            self.charge_nodes(nodes, extent.nodes)?;
            let copy = self.lowered_types.get(&t).cloned().flatten();
            if let Some(copy) = &copy {
                self.charge_parts(copy_parts(copy))?;
            }
            return Ok(copy);
        }
        if active.contains(&t) {
            return Ok(None);
        }
        self.charge_nodes(nodes, 1)?;
        let lowered = self.lower_type_kind(t, depth, nodes, active)?;
        // The memo keeps a copy.
        if let Some(lowered) = &lowered {
            self.charge_parts(copy_parts(lowered))?;
        }
        self.lowered_types.insert(t, lowered.clone());
        Ok(lowered)
    }

    /// One more `count` nodes of the type being lowered, against its limit
    /// (the copies it makes count to the budget where they are made).
    fn charge_nodes(&mut self, nodes: &mut u64, count: u64) -> Result<(), TypeLimit> {
        *nodes = nodes.saturating_add(count);
        if *nodes > MAX_TYPE_NODES {
            return Err(TypeTooLarge::Nodes.into());
        }
        Ok(())
    }

    /// `count` more parts against `MAX_COPIED_TYPE_PARTS`.
    fn charge_parts(&mut self, count: u64) -> Result<(), TypeLimit> {
        self.copied_type_parts = self.copied_type_parts.saturating_add(count);
        if self.copied_type_parts > MAX_COPIED_TYPE_PARTS {
            Err(TypeLimit::Copies)
        } else {
            Ok(())
        }
    }

    fn lower_type_kind(
        &mut self,
        t: TypeId,
        depth: u32,
        nodes: &mut u64,
        active: &mut Vec<TypeId>,
    ) -> Lowered {
        let flags = self.checker.ty(t).flags;
        if flags.intersects(TypeFlags::ENUM_LIKE) {
            return Ok(None);
        }
        if flags.intersects(TypeFlags::BOOLEAN) {
            return Ok(Some(Type::Boolean));
        }
        if flags.intersects(TypeFlags::NUMBER) {
            return Ok(Some(Type::Number));
        }
        if flags.intersects(TypeFlags::STRING) {
            return Ok(Some(Type::String));
        }
        if flags.intersects(TypeFlags::VOID) {
            return Ok(Some(Type::Void));
        }
        if flags.intersects(TypeFlags::LITERAL) {
            return Ok(self.lower_literal_type(t));
        }
        if flags.intersects(TypeFlags::OBJECT) {
            active.push(t);
            let lowered = self.lower_function_type(t, depth, nodes, active);
            active.pop();
            return lowered;
        }
        Ok(None)
    }

    /// `parts` copied into a runtime test, against `MAX_COPIED_TYPE_PARTS`.
    pub(super) fn charge_runtime_test_parts(&mut self, parts: u64) -> Step<()> {
        self.charge_parts(parts)
            .map_err(|exceeded| Stop::Failed(exceeded.into_failure(None)))
    }

    /// A copy of `ty` the lowering makes at `span` (an expression's, a
    /// statement's, a binding's, a parameter's or a runtime test's),
    /// against `MAX_COPIED_TYPE_PARTS`.
    pub(super) fn charge_copy(&mut self, ty: &Type, span: Span) -> Step<()> {
        self.charge_parts(copy_parts(ty))
            .map_err(|exceeded| Stop::Failed(exceeded.into_failure(Some(span))))
    }

    /// A number, string or boolean literal type.
    fn lower_literal_type(&self, t: TypeId) -> Option<Type> {
        let TypeData::Literal(literal) = &self.checker.ty(t).data else {
            return None;
        };
        match literal.value.as_ref()? {
            LiteralValue::Number(number) => {
                // A defence: the contract's literal types compare by bits, and
                // the pin already types `-0` as `0`
                // (`a_negative_zero_literal_type_is_zeros`).
                let canonical = if number.0 == 0.0 { 0.0 } else { number.0 };
                Some(Type::NumberLiteral(LiteralF64(canonical)))
            }
            LiteralValue::String(value) => {
                Some(Type::StringLiteral(crate::sources::literal_text(value)))
            }
            LiteralValue::Bool(value) => Some(Type::BooleanLiteral(*value)),
            LiteralValue::PseudoBigInt(_) => None,
        }
    }

    /// The type of a function: an object type of one call signature and
    /// nothing else.
    fn lower_function_type(
        &mut self,
        t: TypeId,
        depth: u32,
        nodes: &mut u64,
        active: &mut Vec<TypeId>,
    ) -> Lowered {
        if !self.checker.get_properties_of_type(t).is_empty()
            || !self.checker.get_index_infos_of_type(t).is_empty()
            || !self
                .checker
                .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
                .is_empty()
        {
            return Ok(None);
        }
        let signatures = self.checker.get_signatures_of_type(t, SignatureKind::CALL);
        let [signature] = &*signatures else {
            return Ok(None);
        };
        let signature = *signature;
        let data = self.checker.sig(signature);
        let parameters = data.parameters.clone();
        if !data.type_parameters.is_empty()
            || data.this_parameter.is_some()
            // A defence: a rest or optional parameter's type (a tuple, a
            // `| undefined`) is refused first.
            || self.checker.signature_has_rest_parameter(signature)
            || usize::try_from(self.checker.get_min_argument_count(signature)).ok()
                != Some(parameters.len())
            || self.checker.get_type_predicate_of_signature(signature) != TypePredicateId::NIL
        {
            return Ok(None);
        }
        // The closure ABI has `MAX_CLOSURE_ARITY` slots.
        if checked_closure_arity(parameters.len()).is_err() {
            return Ok(None);
        }
        let mut params = Vec::with_capacity(parameters.len());
        for parameter in parameters {
            let ty = self.checker.get_type_of_parameter(parameter);
            let Some(param) = self.lower_type_within(ty, depth.saturating_add(1), nodes, active)?
            else {
                return Ok(None);
            };
            params.push(param);
        }
        let ret = self.checker.get_return_type_of_signature(signature);
        let Some(ret) = self.lower_type_within(ret, depth.saturating_add(1), nodes, active)? else {
            return Ok(None);
        };
        Ok(Some(Type::Function {
            params,
            optional: 0,
            ret: Box::new(ret),
            predicate: None,
            has_rest: false,
        }))
    }
}
