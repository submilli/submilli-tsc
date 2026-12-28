//! What a call packs for a rest parameter of a variadic tuple that its
//! instance makes a tuple of a rest element (INT-126, I-586, D-1348):
//! `m<A extends readonly unknown[]>(...a: [string, ...A])` called
//! `c.m("b", ...xs)` of an `xs: number[]`, whose rest parameter TypeScript
//! types `[string, ...number[]]` there.
//!
//! A call of a script's function binds its arguments by the declaration's
//! parameters, whose tuple is variadic. A call of a method, of a call
//! signature or of a constructor binds them by the signature it resolved
//! to, whose tuple has no form as a type of the program's (row
//! `tuple-rest`), and needs none: the callee holds the arguments in one
//! array, as its own declaration's variadic tuple. So the call packs them
//! as that tuple, its variadic element the array of the instance's rest
//! element.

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

use rustc_hash::FxHashSet;
use submilli_front_end::Type;
use submilli_front_end::compiler_limits::{MAX_TYPE_DEPTH, MAX_TYPE_NODES};
use submilli_front_end::type_size::{TypeTooLarge, check, measure};
use submilli_front_end::types::{TupleType, Variadic};

use super::script::{Lowerer, Step, Stop};
use super::spreads::Packing;
use super::types::TypeLimit;
use crate::prelude::{ElementFlags, Node, SignatureId, TypeData, TypeId};

/// The elements of the tuples a rest parameter's type is of, by what a
/// call packs of them.
#[derive(Default)]
struct RestElements {
    /// The types of the elements before the rest one, by position (of
    /// each tuple).
    prefix: Vec<Vec<TypeId>>,
    /// How many of `prefix` may be left out.
    optional: usize,
    /// The types the rest element's array holds.
    rest: Vec<TypeId>,
    /// The types of the elements after it.
    suffix: Vec<TypeId>,
}

impl Lowerer<'_, '_> {
    /// What the call `node` packs for the rest parameter of the checker's
    /// type `rest` of `signature`, the one it resolved to, where that is an
    /// instance of a variadic tuple that has a rest element, or a union of
    /// tuples one of which has (`A` at a `number[] | string[]`); `None` for
    /// any other rest parameter.
    ///
    /// The packed type is the contract's variadic tuple of an array
    /// (CD-032). Of a union, whose members' own elements no one tuple
    /// states, it is the tuple every member is assignable to: the elements
    /// all of them require first, then an array of all the others (of a
    /// caller's own type parameter among them, `B | number[]`, its bound's).
    pub(super) fn rest_element_packing(
        &mut self,
        node: Node,
        signature: Option<SignatureId>,
        rest: TypeId,
    ) -> Step<Option<Packing>> {
        let Some(elements) = self.rest_elements(rest) else {
            return Ok(None);
        };
        if !signature.is_some_and(|signature| self.instantiates_variadic_rest(signature)) {
            return Ok(None);
        }
        let required = elements.prefix.len().saturating_sub(elements.optional);
        let mut parts = 0;
        let mut fixed = Vec::with_capacity(elements.prefix.len());
        for (index, types) in elements.prefix.iter().enumerate() {
            let mut element = self.union_at(types, node, &mut parts)?;
            if index >= required {
                element = Type::union(vec![element, Type::Undefined]);
            }
            fixed.push(element);
        }
        let at = fixed.len();
        for element in elements.suffix {
            fixed.push(self.union_at(&[element], node, &mut parts)?);
        }
        let array = Type::Array(Box::new(self.union_at(&elements.rest, node, &mut parts)?));
        let packed = TupleType {
            elements: fixed,
            optional: elements.optional,
            variadic: Some(Variadic {
                at,
                ty: Box::new(array),
            }),
        };
        // (The tuple is levels above its elements: every type of the tree
        // is within the contract's limits.)
        self.within_limits(check(&Type::Tuple(packed.clone())), node)?;
        Ok(Some(Packing::Tuple(packed)))
    }

    /// The union of the checker's `types`, each lowered at `node` once (a
    /// union of thousands of arrays names an element before them thousands
    /// of times), their parts counted in `parts`: the first that takes them
    /// past the contract's limit of a type is that limit's failure, with no
    /// other lowered.
    fn union_at(&mut self, types: &[TypeId], node: Node, parts: &mut u64) -> Step<Type> {
        let mut met = FxHashSet::default();
        let mut lowered = Vec::new();
        for ty in types {
            if !met.insert(*ty) {
                continue;
            }
            let element = self.lower_type_at(*ty, node)?;
            let left = MAX_TYPE_NODES.saturating_sub(*parts);
            // (`measure` stops past `left` and gives the count it got to.)
            let counted = measure(&element, left, MAX_TYPE_DEPTH).and_then(|extent| {
                if extent.nodes > left {
                    Err(TypeTooLarge::Nodes)
                } else {
                    Ok(extent.nodes)
                }
            });
            *parts = parts.saturating_add(self.within_limits(counted, node)?);
            lowered.push(element);
        }
        Ok(Type::union(lowered))
    }

    /// What `measured` gives, or the failure at `node` of the limit it met.
    fn within_limits<T>(&mut self, measured: Result<T, TypeTooLarge>, node: Node) -> Step<T> {
        match measured {
            Ok(measured) => Ok(measured),
            Err(exceeded) => {
                let span = self.span(node)?;
                Err(Stop::Failed(
                    TypeLimit::from(exceeded).into_failure(Some(span)),
                ))
            }
        }
    }

    /// The elements of the rest parameter's type `rest`, a tuple of a rest
    /// element or a union of tuples one of which has one; `None` for any
    /// other type.
    fn rest_elements(&mut self, rest: TypeId) -> Option<RestElements> {
        let members = match &self.checker.ty(rest).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![rest],
        };
        let mut tuples = Vec::with_capacity(members.len());
        for member in members {
            let (_, flags) = self.tuple_type_flags(member)?;
            self.checker.begin_query();
            let types = self.checker.get_element_types(member);
            tuples.push(
                types
                    .iter()
                    .copied()
                    .zip(flags)
                    .collect::<Vec<(TypeId, ElementFlags)>>(),
            );
        }
        let is_rest = |(_, flags): &(TypeId, ElementFlags)| flags.intersects(ElementFlags::REST);
        if !tuples.iter().flatten().any(is_rest) {
            return None;
        }
        if let [only] = tuples.as_slice() {
            // (A generic element beside the rest one has no form, CD-034.)
            let generic = only.iter().any(|(_, flags)| is_variadic(*flags));
            return (!generic).then(|| elements_of(only));
        }
        // What a caller's own type parameter spreads in a member (`B |
        // number[]`) is its bound's elements.
        for (ty, flags) in tuples.iter_mut().flatten() {
            if is_variadic(*flags) {
                *ty = self.elements_of_bound(*ty)?;
            }
        }
        let prefix = tuples
            .iter()
            .map(|tuple| {
                tuple
                    .iter()
                    .take_while(|(_, flags)| *flags == ElementFlags::REQUIRED)
                    .count()
            })
            .min()
            .unwrap_or(0);
        let mut elements = RestElements {
            prefix: vec![Vec::with_capacity(tuples.len()); prefix],
            ..RestElements::default()
        };
        for tuple in &tuples {
            for (types, (ty, _)) in elements.prefix.iter_mut().zip(tuple) {
                types.push(*ty);
            }
            elements
                .rest
                .extend(tuple.iter().skip(prefix).map(|(ty, _)| *ty));
        }
        Some(elements)
    }

    /// The type of any element of the variadic element `ty`, by its bound:
    /// of a `B extends readonly unknown[]`, `unknown`.
    fn elements_of_bound(&mut self, ty: TypeId) -> Option<TypeId> {
        self.checker.begin_query();
        let bound = self.checker.get_base_constraint_of_type(ty);
        if bound.is_nil() {
            return None;
        }
        let number = self.checker.number_type;
        let element = self.checker.get_index_type_of_type(bound, number);
        (!element.is_nil()).then_some(element)
    }
}

/// Whether an element of the flags `flags` is a type parameter's spread.
fn is_variadic(flags: ElementFlags) -> bool {
    flags.intersects(ElementFlags::VARIADIC)
}

/// The elements of one tuple of a rest element, `tuple`: TypeScript's
/// normalized one (`createNormalizedTupleType`), of one rest element, its
/// optional elements at the end of those before it.
fn elements_of(tuple: &[(TypeId, ElementFlags)]) -> RestElements {
    let mut elements = RestElements::default();
    for (ty, flags) in tuple {
        if flags.intersects(ElementFlags::REST) {
            elements.rest.push(*ty);
        } else if elements.rest.is_empty() {
            if flags.intersects(ElementFlags::OPTIONAL) {
                elements.optional = elements.optional.saturating_add(1);
            }
            elements.prefix.push(vec![*ty]);
        } else {
            elements.suffix.push(*ty);
        }
    }
    elements
}
