//! Whether a value's type, held at a slot's type, holds a generic function
//! type that the slot receives as a plain function type, or as a generic
//! one of other type parameters by position, read on the tree's own types
//! (INT-049, D-328): the validator's check of every held value
//! (`validate::converted_into`), and the lowering's of a flow, a
//! conversion and a value passed as it is (`generic_values`), so that the
//! lowering refuses what the validator would reject.
//!
//! The two types are walked side by side where their structure pairs
//! their parts, as the checker's relation pairs them: an object's members
//! by name (one the slot reads through an index signature of a key its
//! name takes, with that signature's value), its index signatures of one
//! key, an array's or a tuple's elements (a tuple's at an array's
//! element), a function type's result, and its parameters by position the
//! other way round (a rest parameter's element at each position from its
//! own on), which the slot's caller passes and the held function receives;
//! each member of a union held is paired with the slot, and a union
//! receiving a value relates it to each member of its kind on its own,
//! a defect only where every such member's is (the checker relates it to
//! one of them). Two generic function types are compared by position:
//! their counts, and their bounds with the receiving side's type
//! parameters named as the value side's and without alias labels. A pair
//! neither side of which holds a generic function type has nothing to
//! find and is not walked; the walk is bounded by a budget linear in the
//! two types' sizes, with a floor for the pairs of two unions (each
//! member with each, as the relation pairs them), past which it gives
//! [`HeldGenerics::TooLarge`]. A named type (an interface, a class) is
//! no structure here: the rule's walk of the checker's types reads it,
//! which the lowering asks of a flow too and refuses where it could not
//! decide (`generic_conversions::flow_outcome`, I-234, D-329).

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

use std::rc::Rc;

use rustc_hash::FxHashSet;
use submilli_front_end::compiler_limits::MAX_TYPE_DEPTH;
use submilli_front_end::type_size::{for_each_child, map_children, substitute_type_vars};
use submilli_front_end::{GenericParameters, Type};

/// What [`held_generics`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HeldGenerics {
    /// No generic function type of the value is received otherwise.
    Converted,
    /// One is: the defect.
    Unconverted(&'static str),
    /// The walk met its budget before it ended.
    TooLarge,
}

/// How many pairs the walk takes per node of the two types, at most.
const PAIRS_PER_NODE: usize = 4;

/// How many pairs the walk takes at least, whatever the types' sizes: a
/// union held at a function type of a union parameter pairs each member
/// with each, as the relation does.
const PAIRS_AT_LEAST: usize = 1 << 16;

/// The receiving side's type parameters of the generic function types
/// around a pair, each with the value side's of its position: how a bound
/// of the receiving side is read as the value side's (a parameter's pair
/// swaps the sides, and the renames with them).
type Renames = Rc<Vec<(String, String)>>;

/// [`HeldGenerics`] of a value of the type `held` held at `slot`.
pub(super) fn held_generics(held: &Type, slot: &Type) -> HeldGenerics {
    let (held_holders, held_nodes) = generic_holders(held);
    let (slot_holders, slot_nodes) = generic_holders(slot);
    if held_holders.is_empty() && slot_holders.is_empty() {
        return HeldGenerics::Converted;
    }
    let mut walk = Pairing {
        held_holders,
        slot_holders,
        budget: held_nodes
            .saturating_add(slot_nodes)
            .saturating_mul(PAIRS_PER_NODE)
            .max(PAIRS_AT_LEAST),
    };
    walk.pairs(held, slot, Rc::new(Vec::new()), 0)
}

/// The walk of [`held_generics`]: the nodes that hold a generic function
/// type, and the pairs it may still take.
struct Pairing {
    held_holders: FxHashSet<*const Type>,
    slot_holders: FxHashSet<*const Type>,
    budget: usize,
}

impl Pairing {
    /// Whether `ty`, a node of either type, holds a generic function type.
    fn holds(&self, ty: &Type) -> bool {
        let at = std::ptr::from_ref(ty);
        self.held_holders.contains(&at) || self.slot_holders.contains(&at)
    }

    /// The walk from the pair of `held` received as `slot`, under
    /// `renames`, `nested` unions deep: a union receiving a value relates
    /// it to the members of its kind (the checker's relation relates it to
    /// one of them), each walked on its own, and it is a defect only where
    /// every such member's is.
    fn pairs<'t>(
        &mut self,
        held: &'t Type,
        slot: &'t Type,
        renames: Renames,
        nested: u32,
    ) -> HeldGenerics {
        if nested > MAX_TYPE_DEPTH {
            return HeldGenerics::TooLarge;
        }
        let mut pending: Vec<(&Type, &Type, Renames)> = vec![(held, slot, renames)];
        while let Some((value, receiver, renames)) = pending.pop() {
            let Some(left) = self.budget.checked_sub(1) else {
                return HeldGenerics::TooLarge;
            };
            self.budget = left;
            let (value, receiver) = (value.peel(), receiver.peel());
            if !self.holds(value) && !self.holds(receiver) {
                continue;
            }
            // A type held at itself, its names read as they are: passed as
            // it is (the relation's identity).
            let as_written = renames.iter().all(|(receiving, held)| receiving == held);
            if as_written && value == receiver {
                continue;
            }
            if let Type::Union(members) = value {
                pending.extend(
                    members
                        .iter()
                        .map(|member| (member, receiver, Rc::clone(&renames))),
                );
                continue;
            }
            if let Type::Union(members) = receiver {
                if as_written && members.iter().any(|member| member.peel() == value) {
                    continue;
                }
                let mut found = None;
                for member in members.iter().filter(|member| comparable(value, member)) {
                    match self.pairs(value, member, Rc::clone(&renames), nested.saturating_add(1)) {
                        HeldGenerics::Converted => {
                            found = None;
                            break;
                        }
                        HeldGenerics::TooLarge => return HeldGenerics::TooLarge,
                        defect @ HeldGenerics::Unconverted(_) => {
                            found = found.or(Some(defect));
                        }
                    }
                }
                if let Some(defect) = found {
                    return defect;
                }
                continue;
            }
            if let Some(defect) = self.children(value, receiver, &renames, &mut pending) {
                return defect;
            }
        }
        HeldGenerics::Converted
    }

    /// The pairs below `value` received as `receiver`, pushed on
    /// `pending`, or the defect of the pair itself.
    fn children<'t>(
        &mut self,
        value: &'t Type,
        receiver: &'t Type,
        renames: &Renames,
        pending: &mut Vec<(&'t Type, &'t Type, Renames)>,
    ) -> Option<HeldGenerics> {
        match (value, receiver) {
            (
                Type::Function {
                    generics,
                    params,
                    ret,
                    has_rest,
                    ..
                },
                Type::Function {
                    generics: slot_generics,
                    params: slot_params,
                    ret: slot_ret,
                    has_rest: slot_rest,
                    ..
                },
            ) => {
                let renames = match (generics.is_empty(), slot_generics.is_empty()) {
                    // (A plain function at a generic type ignores the type
                    // arguments a call passes it; its parameters still
                    // receive what the slot's caller passes.)
                    (true, _) => Rc::clone(renames),
                    (false, true) => {
                        return Some(HeldGenerics::Unconverted(
                            "a value of a generic function type is held at a plain function type",
                        ));
                    }
                    (false, false) => match by_position(generics, slot_generics, renames) {
                        Some(renames) => renames,
                        None => {
                            return Some(HeldGenerics::Unconverted(
                                "a value of a generic function type is held at a generic function type of other type parameters",
                            ));
                        }
                    },
                };
                // The slot's caller passes its parameters, which the held
                // function receives, by position (a rest parameter's
                // element at each position from its own on): the two sides
                // swap, and so do the renames (each from the receiving
                // side's name to the value side's).
                pending.push((ret, slot_ret, Rc::clone(&renames)));
                let swapped: Renames = Rc::new(
                    renames
                        .iter()
                        .map(|(receiving, value)| (value.clone(), receiving.clone()))
                        .collect(),
                );
                let count = params.len().max(slot_params.len());
                for position in 0..count {
                    if let (Some(passed), Some(received)) = (
                        parameter_at(slot_params, *slot_rest, position),
                        parameter_at(params, *has_rest, position),
                    ) {
                        pending.push((passed, received, Rc::clone(&swapped)));
                    }
                }
            }
            (
                Type::Object {
                    fields,
                    index,
                    more_indexes,
                },
                Type::Object {
                    fields: slot_fields,
                    index: slot_index,
                    more_indexes: slot_more,
                },
            ) => {
                for (name, field) in fields {
                    // Each member read is charged, as each pair is.
                    let Some(left) = self.budget.checked_sub(1) else {
                        return Some(HeldGenerics::TooLarge);
                    };
                    self.budget = left;
                    match slot_fields.get(name) {
                        Some(slot_field) => {
                            pending.push((&field.ty, &slot_field.ty, Rc::clone(renames)));
                        }
                        // A member the slot reads through an index
                        // signature of a key its name takes.
                        None => {
                            let numeric = crate::checker::is_numeric_literal_name(name);
                            for slot_signature in
                                submilli_front_end::stored_index_signatures(slot_index, slot_more)
                            {
                                let takes = match slot_signature.key.peel() {
                                    Type::String => true,
                                    Type::Number => numeric,
                                    _ => false,
                                };
                                if takes {
                                    pending.push((
                                        &field.ty,
                                        &slot_signature.value,
                                        Rc::clone(renames),
                                    ));
                                }
                            }
                        }
                    }
                }
                for signature in submilli_front_end::stored_index_signatures(index, more_indexes) {
                    if let Some(slot_signature) =
                        submilli_front_end::stored_index_signatures(slot_index, slot_more)
                            .find(|slot_signature| slot_signature.key == signature.key)
                    {
                        pending.push((&signature.value, &slot_signature.value, Rc::clone(renames)));
                    }
                }
            }
            (Type::Array(element), Type::Array(slot_element)) => {
                pending.push((element, slot_element, Rc::clone(renames)));
            }
            (Type::Tuple(tuple), Type::Tuple(slot_tuple)) => {
                pending.extend(
                    tuple
                        .elements
                        .iter()
                        .zip(slot_tuple.elements.iter())
                        .map(|(element, slot_element)| (element, slot_element, Rc::clone(renames))),
                );
            }
            (Type::Tuple(tuple), Type::Array(slot_element)) => {
                pending.extend(
                    tuple
                        .elements
                        .iter()
                        .map(|element| (element, &**slot_element, Rc::clone(renames))),
                );
            }
            _ => {}
        }
        None
    }
}

/// The type a function of the parameters `params` (its last a rest
/// parameter where `has_rest` says) receives at `position`: a fixed
/// parameter's, else the rest parameter's element (or its type, where it
/// is no array).
fn parameter_at(params: &[Type], has_rest: bool, position: usize) -> Option<&Type> {
    let last = params.len().checked_sub(1)?;
    if has_rest && position >= last {
        let rest = params.get(last)?;
        return Some(match rest.peel() {
            Type::Array(element) => element,
            _ => rest,
        });
    }
    params.get(position)
}

/// Whether a value of `value` may be related to the union member
/// `member`: of its kind (a function, an object, an array or a tuple, a
/// reference to one declaration, whose structure this check does not
/// read).
fn comparable(value: &Type, member: &Type) -> bool {
    match (value, member.peel()) {
        (Type::Function { .. }, Type::Function { .. })
        | (Type::Object { .. }, Type::Object { .. })
        | (Type::Array(_) | Type::Tuple(_), Type::Array(_))
        | (Type::Tuple(_), Type::Tuple(_)) => true,
        (Type::InterfaceRef { mangled, .. }, Type::InterfaceRef { mangled: other, .. })
        | (Type::ClassRef { mangled, .. }, Type::ClassRef { mangled: other, .. }) => {
            mangled == other
        }
        _ => false,
    }
}

/// The renames `renames` (each from a name of the receiving side to the
/// value side's) with the receiving side's type parameters `slot` named as
/// the value side's `own` of their positions, where the two are the same by
/// position: as many, each of the same bound (none, or one equal without
/// alias labels once the slot's names around it are the value's). `None`
/// where they differ.
fn by_position(
    own: &GenericParameters,
    slot: &GenericParameters,
    renames: &Renames,
) -> Option<Renames> {
    if own.names.len() != slot.names.len() {
        return None;
    }
    let mut inner: Vec<(String, String)> = renames.as_ref().clone();
    inner.extend(slot.names.iter().cloned().zip(own.names.iter().cloned()));
    let lookup = |name: &str| {
        inner
            .iter()
            .rev()
            .find(|(from, _)| from == name)
            .map(|(_, to)| Type::TypeVar(to.clone()))
    };
    for (own_name, slot_name) in own.names.iter().zip(&slot.names) {
        let same = match (
            own.constraints.get(own_name),
            slot.constraints.get(slot_name),
        ) {
            (None, None) => true,
            (Some(own_bound), Some(slot_bound)) => {
                without_labels(own_bound)
                    == without_labels(&substitute_type_vars(slot_bound, &lookup))
            }
            _ => false,
        };
        if !same {
            return None;
        }
    }
    Some(Rc::new(inner))
}

/// `ty` without its aliases' labels anywhere inside it. Recursive, as
/// deep as the type (within the contract's type limits).
fn without_labels(ty: &Type) -> Type {
    let ty = ty.without_aliases();
    match map_children(ty, |child| {
        Ok::<_, std::convert::Infallible>(without_labels(child))
    }) {
        Ok(rebuilt) => rebuilt,
        Err(never) => match never {},
    }
}

/// The nodes of `ty` that hold a generic function type (one, or one of
/// their parts), by address, and how many nodes `ty` has. Iterative, each
/// node once.
fn generic_holders(ty: &Type) -> (FxHashSet<*const Type>, usize) {
    let mut holders = FxHashSet::default();
    let mut nodes = 0usize;
    // Each node with whether its parts are done.
    let mut pending: Vec<(&Type, bool)> = vec![(ty, false)];
    while let Some((node, done)) = pending.pop() {
        if !done {
            nodes = nodes.saturating_add(1);
            pending.push((node, true));
            for_each_child(node, |child| pending.push((child, false)));
            continue;
        }
        let mut holds = matches!(node, Type::Function { generics, .. } if !generics.is_empty());
        for_each_child(node, |child| {
            holds = holds || holders.contains(&std::ptr::from_ref(child));
        });
        if holds {
            holders.insert(std::ptr::from_ref(node));
        }
    }
    (holders, nodes)
}

/// `ty` with the type parameters of every generic function type inside it
/// renamed by their depth among such types and their position (`$d_p`),
/// so two types that differ only in those names, at any level, are equal
/// (upstream's `with_positional_type_parameters` renames the outermost
/// only). A free type variable keeps its name. Recursive, as deep as the
/// type (within the contract's type limits).
pub(super) fn with_canonical_binders(ty: &Type) -> Type {
    canonical(ty, &mut Vec::new())
}

/// [`with_canonical_binders`] of `ty` under the renames `bound` of the
/// generic function types around it, innermost last.
fn canonical(ty: &Type, bound: &mut Vec<(String, String)>) -> Type {
    match ty {
        Type::TypeVar(name) => bound
            .iter()
            .rev()
            .find(|(from, _)| from == name)
            .map_or_else(|| ty.clone(), |(_, to)| Type::TypeVar(to.clone())),
        Type::Function { generics, .. } if !generics.is_empty() => {
            let around = bound.len();
            let depth = around;
            let names: Vec<String> = (0..generics.names.len())
                .map(|position| format!("${depth}_{position}"))
                .collect();
            bound.extend(generics.names.iter().cloned().zip(names.iter().cloned()));
            let constraints = generics
                .names
                .iter()
                .zip(&names)
                .filter_map(|(name, renamed)| {
                    generics
                        .constraints
                        .get(name)
                        .map(|constraint| (renamed.clone(), canonical(constraint, bound)))
                })
                .collect();
            let defaults = generics
                .names
                .iter()
                .zip(&names)
                .filter_map(|(name, renamed)| {
                    generics
                        .defaults
                        .get(name)
                        .map(|default| (renamed.clone(), canonical(default, bound)))
                })
                .collect();
            let body = ty
                .clone()
                .with_type_parameters(GenericParameters::default());
            let rebuilt = match map_children(&body, |child| {
                Ok::<_, std::convert::Infallible>(canonical(child, bound))
            }) {
                Ok(rebuilt) => rebuilt,
                Err(never) => match never {},
            };
            bound.truncate(around);
            rebuilt.with_type_parameters(GenericParameters {
                names,
                constraints: Box::new(constraints),
                defaults: Box::new(defaults),
            })
        }
        _ => match map_children(ty, |child| {
            Ok::<_, std::convert::Infallible>(canonical(child, bound))
        }) {
            Ok(rebuilt) => rebuilt,
            Err(never) => match never {},
        },
    }
}
