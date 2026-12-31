//! Whether two lowered types are one type, where one names an alias that the
//! other writes out.
//!
//! A type of no name that holds itself is written by an alias (D-1857): of
//! types that hold each other the outermost is written out and the others by
//! name, so what one place of the tree names another writes out, at any depth.
//! The types are compared as the graphs they are: each part's class is found
//! from its own form and its parts' classes, again until no class divides, as a
//! finite automaton's states are. Two types are one where their classes are.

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

use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashMap;
use submilli_front_end::Type;
use submilli_front_end::type_size::{for_each_child, map_children_infallible};

/// One part of the types compared.
struct Part {
    /// Its form without its parts, by its index among the forms.
    form: usize,
    /// Its parts, by their indices.
    parts: Vec<usize>,
    /// Whether its parts are a set (a union's, an intersection's), whose order
    /// is their text's.
    is_set: bool,
}

/// The class of each of `types`: two of one class are one type. `body` gives
/// the type that a reference to an alias stands for, where it is known.
pub(super) fn classes<'t>(
    types: &[&'t Type],
    body: &dyn Fn(&Type) -> Option<&'t Type>,
) -> Vec<usize> {
    let mut forms: BTreeMap<Type, usize> = BTreeMap::new();
    // (By address: each type is borrowed for the whole comparison.)
    let mut index_of: FxHashMap<*const Type, usize> = FxHashMap::default();
    let mut found: Vec<&'t Type> = Vec::new();
    let mut index = |ty: &'t Type, found: &mut Vec<&'t Type>| {
        let ty = resolved(ty, body);
        *index_of.entry(std::ptr::from_ref(ty)).or_insert_with(|| {
            found.push(ty);
            found.len().saturating_sub(1)
        })
    };
    let roots: Vec<usize> = types.iter().map(|ty| index(ty, &mut found)).collect();
    let mut parts: Vec<Part> = Vec::new();
    while let Some(ty) = found.get(parts.len()).copied() {
        let mut children = Vec::new();
        match ty {
            // An alias written out is compared as its reference.
            Type::Alias { args, .. } => children.extend(args),
            _ => for_each_child(ty, |child| children.push(child)),
        }
        let next = forms.len();
        let form = *forms.entry(form_of(ty)).or_insert(next);
        parts.push(Part {
            form,
            parts: children
                .into_iter()
                .map(|child| index(child, &mut found))
                .collect(),
            is_set: matches!(ty, Type::Union(_) | Type::Intersection(_)),
        });
    }

    let mut class: Vec<usize> = vec![0; parts.len()];
    let mut count = 1;
    loop {
        let mut keys: BTreeMap<(usize, Vec<usize>), usize> = BTreeMap::new();
        let next: Vec<usize> = parts
            .iter()
            .map(|part| {
                let of = part.parts.iter().filter_map(|at| class.get(*at).copied());
                let held: Vec<usize> = if part.is_set {
                    of.collect::<BTreeSet<_>>().into_iter().collect()
                } else {
                    of.collect()
                };
                let fresh = keys.len();
                *keys.entry((part.form, held)).or_insert(fresh)
            })
            .collect();
        class = next;
        // (Each round divides classes or is the last: at most one for each part.)
        if keys.len() <= count {
            break;
        }
        count = keys.len();
    }
    roots
        .into_iter()
        .filter_map(|root| class.get(root).copied())
        .collect()
}

/// Whether the arguments `args` of a reference to an alias are the alias's own
/// type parameters `names`, so that it stands for the body as it is declared.
pub(super) fn is_at_own_parameters(names: &[String], args: &[Type]) -> bool {
    names.len() == args.len()
        && names
            .iter()
            .zip(args)
            .all(|(name, arg)| matches!(arg, Type::TypeVar(own) if own == name))
}

/// `ty`, or what the alias it names stands for.
fn resolved<'t>(ty: &'t Type, body: &dyn Fn(&Type) -> Option<&'t Type>) -> &'t Type {
    let mut ty = ty;
    // (An alias whose body is a reference to another. A defence: one that is
    // its own, through any others, stays the reference.)
    let mut met: BTreeSet<*const Type> = BTreeSet::new();
    while matches!(ty, Type::Alias { .. } | Type::AliasRef { .. })
        && let Some(named) = body(ty)
        && met.insert(std::ptr::from_ref(named))
    {
        ty = named;
    }
    ty
}

/// `ty` with nothing in the place of each of its parts.
fn form_of(ty: &Type) -> Type {
    match ty {
        Type::Union(_) => Type::Union(Vec::new()),
        Type::Intersection(_) => Type::Intersection(Vec::new()),
        Type::Alias {
            mangled,
            package,
            name,
            args,
            ..
        } => Type::alias_ref(
            package.clone(),
            name.clone(),
            mangled.clone(),
            vec![Type::Never; args.len()],
        ),
        other => map_children_infallible(other, |_| Type::Never),
    }
}

#[cfg(test)]
mod tests {
    use submilli_front_end::{ObjectField, Package, Type};

    use super::{classes, is_at_own_parameters};

    fn alias(name: &str) -> Type {
        Type::alias_ref(
            Package("main".to_string()),
            name.to_string(),
            submilli_front_end::mangle::package_symbol("main", name),
            Vec::new(),
        )
    }

    fn object(fields: &[(&str, Type)]) -> Type {
        Type::Object {
            fields: fields
                .iter()
                .map(|(name, ty)| {
                    (
                        (*name).to_string(),
                        ObjectField {
                            ty: ty.clone(),
                            optional: false,
                            readonly: false,
                            method: false,
                        },
                    )
                })
                .collect(),
            index: None,
            more_indexes: Vec::new(),
        }
    }

    fn are_one(a: &Type, b: &Type, bodies: &[(Type, Type)]) -> bool {
        let found = classes(&[a, b], &|ty| {
            bodies
                .iter()
                .find(|(name, _)| name == ty)
                .map(|(_, body)| body)
        });
        matches!(found.as_slice(), [a, b] if a == b)
    }

    #[test]
    fn an_alias_and_its_body_are_one_type_at_any_depth() {
        // `A` holds `B | null` and `B` holds `A`.
        let (a, b) = (alias("A"), alias("B"));
        let body_a = object(&[("b", Type::union(vec![b.clone(), Type::Null]))]);
        let body_b = object(&[("a", a.clone()), ("n", Type::Number)]);
        let bodies = [(a.clone(), body_a.clone()), (b.clone(), body_b.clone())];
        assert!(are_one(&a, &body_a, &bodies));
        assert!(are_one(&a, &a, &bodies));
        let deeper = object(&[("b", Type::union(vec![body_b, Type::Null]))]);
        assert!(are_one(&body_a, &deeper, &bodies));
        assert!(are_one(
            &Type::Array(Box::new(a)),
            &Type::Array(Box::new(deeper)),
            &bodies
        ));
        // Two aliases of bodies that differ in nothing but the names.
        let c = alias("C");
        let body_c = object(&[
            (
                "a",
                object(&[("b", Type::union(vec![c.clone(), Type::Null]))]),
            ),
            ("n", Type::Number),
        ]);
        let with_c = [bodies[0].clone(), bodies[1].clone(), (c.clone(), body_c)];
        assert!(are_one(&b, &c, &with_c));
    }

    #[test]
    fn an_alias_stands_for_its_body_at_its_own_type_parameters_alone() {
        let names = ["T".to_string(), "U".to_string()];
        let (t, u) = (
            Type::TypeVar("T".to_string()),
            Type::TypeVar("U".to_string()),
        );
        assert!(is_at_own_parameters(&names, &[t.clone(), u.clone()]));
        assert!(is_at_own_parameters(&[], &[]));
        assert!(!is_at_own_parameters(&names, &[u, t.clone()]));
        assert!(!is_at_own_parameters(&names, &[t.clone(), Type::Number]));
        assert!(!is_at_own_parameters(&names, &[t]));
    }

    #[test]
    fn types_that_differ_in_any_part_are_two() {
        let (a, b) = (alias("A"), alias("B"));
        let body_a = object(&[("b", Type::union(vec![b.clone(), Type::Null]))]);
        let body_b = object(&[("a", a.clone()), ("n", Type::Number)]);
        let bodies = [(a.clone(), body_a.clone()), (b.clone(), body_b)];
        assert!(!are_one(&a, &b, &bodies));
        // Another type two levels down.
        let other = object(&[("a", a), ("n", Type::String)]);
        let deeper = object(&[("b", Type::union(vec![other, Type::Null]))]);
        assert!(!are_one(&body_a, &deeper, &bodies));
        // One member of the union less, and one field more.
        assert!(!are_one(&body_a, &object(&[("b", b.clone())]), &bodies));
        assert!(!are_one(
            &body_a,
            &object(&[("b", Type::union(vec![b, Type::Null])), ("c", Type::Number)]),
            &bodies
        ));
        // An alias of no known body is itself alone.
        assert!(are_one(&alias("X"), &alias("X"), &bodies));
        assert!(!are_one(&alias("X"), &body_a, &bodies));
        // One that is its own body stays the reference.
        let own = [(alias("X"), alias("X"))];
        assert!(!are_one(&alias("X"), &Type::Number, &own));
    }
}
