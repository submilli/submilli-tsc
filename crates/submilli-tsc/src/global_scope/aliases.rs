//! Whether a reference carrying an alias's body may be written as a
//! reference to the alias's declaration (D-108): [`same`] compares the
//! declaration's body, its type parameters bound to the reference's
//! arguments, with the body the reference carries, in step, never building
//! the instance.

use std::cell::Cell;
use std::collections::BTreeMap;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::{IndexSignature, ObjectField, Type};

use super::render::deeper;

/// The comparison steps one compile's renderer may take: a comparison is
/// linear in the carried body, but a nest of aliases compares each level
/// again, so the steps are counted across the compile (upstream counts its
/// type work alike, `MAX_TYPE_WORK`).
pub(super) const MAX_COMPARISON_STEPS: usize = 1 << 24;

/// Whether `declared`, each type variable `bindings` names standing for
/// its binding, is `carried`. Each step consumes a node of `carried` (a
/// binding is compared with the carried type it stands for, unbound), so
/// one comparison is linear in `carried`; it is depth-bounded, and its
/// steps count in `steps` against [`MAX_COMPARISON_STEPS`].
///
/// # Errors
///
/// A limit past the renderer's depth bound or the step allowance.
pub(super) fn same(
    declared: &Type,
    carried: &Type,
    bindings: &BTreeMap<&str, &Type>,
    steps: &Cell<usize>,
    depth: usize,
) -> Result<bool, CompilerFailure> {
    let depth = deeper(depth)?;
    let taken = steps.get().saturating_add(1);
    if taken > MAX_COMPARISON_STEPS {
        return Err(CompilerFailure::Limit {
            stage: CompilerStage::Infer,
            span: None,
            message: format!(
                "the declarations of this compile compare more than {MAX_COMPARISON_STEPS} alias bodies' types"
            ),
            help: vec!["flatten the nesting of aliases in the declarations".to_string()],
        });
    }
    steps.set(taken);
    let unbound = BTreeMap::new();
    let all = |declared: &[Type], carried: &[Type]| -> Result<bool, CompilerFailure> {
        if declared.len() != carried.len() {
            return Ok(false);
        }
        for (declared, carried) in declared.iter().zip(carried) {
            if !same(declared, carried, bindings, steps, depth)? {
                return Ok(false);
            }
        }
        Ok(true)
    };
    let one = |declared: &Type, carried: &Type| same(declared, carried, bindings, steps, depth);
    Ok(match (declared, carried) {
        (Type::TypeVar(name) | Type::GenericParam { name, .. }, _)
            if bindings.contains_key(name.as_str()) =>
        {
            match bindings.get(name.as_str()) {
                Some(binding) => same(binding, carried, &unbound, steps, depth)?,
                None => false,
            }
        }
        (
            Type::TemplateLiteral {
                parts,
                substitutions,
            },
            Type::TemplateLiteral {
                parts: carried_parts,
                substitutions: carried_substitutions,
            },
        ) => parts == carried_parts && all(substitutions, carried_substitutions)?,
        // A generic function type's own type parameters are bound inside
        // it, as a mapped type's key is (below): the same names, none a
        // declaration's type parameter, with the same bounds and defaults.
        (
            Type::Function {
                generics,
                params,
                optional,
                ret,
                predicate,
                has_rest,
            },
            Type::Function {
                generics: carried_generics,
                params: carried_params,
                optional: carried_optional,
                ret: carried_ret,
                predicate: carried_predicate,
                has_rest: carried_has_rest,
            },
        ) => {
            generics.names == carried_generics.names
                && !generics
                    .names
                    .iter()
                    .any(|name| bindings.contains_key(name.as_str()))
                && same_bounds(&generics.constraints, &carried_generics.constraints, &one)?
                && same_bounds(&generics.defaults, &carried_generics.defaults, &one)?
                && optional == carried_optional
                && has_rest == carried_has_rest
                && all(params, carried_params)?
                && one(ret, carried_ret)?
                && match (predicate, carried_predicate) {
                    (None, None) => true,
                    (Some(predicate), Some(carried)) => {
                        // (A predicate of `this` names no parameter, CD-037.)
                        predicate.subject == carried.subject
                            && (predicate.subject.is_this()
                                || predicate.parameter_index == carried.parameter_index)
                            && predicate.kind == carried.kind
                            && one(&predicate.asserted_type, &carried.asserted_type)?
                    }
                    _ => false,
                }
        }
        (
            Type::Object {
                fields,
                index,
                more_indexes,
            },
            Type::Object {
                fields: carried_fields,
                index: carried_index,
                more_indexes: carried_more_indexes,
            },
        ) => {
            if more_indexes.len() != carried_more_indexes.len() {
                return Ok(false);
            }
            if fields.len() != carried_fields.len() {
                return Ok(false);
            }
            for ((name, field), (carried_name, carried_field)) in fields.iter().zip(carried_fields)
            {
                if name != carried_name
                    || !same_field(field, carried_field, bindings, steps, depth)?
                {
                    return Ok(false);
                }
            }
            let same_index = |index: &IndexSignature, carried: &IndexSignature| {
                Ok::<bool, CompilerFailure>(
                    index.string_keyof_includes_number == carried.string_keyof_includes_number
                        && index.readonly == carried.readonly
                        && one(&index.key, &carried.key)?
                        && one(&index.value, &carried.value)?,
                )
            };
            let first = match (index, carried_index) {
                (None, None) => true,
                (Some(index), Some(carried)) => same_index(index, carried)?,
                _ => false,
            };
            if !first {
                return Ok(false);
            }
            for (index, carried) in more_indexes.iter().zip(carried_more_indexes) {
                if !same_index(index, carried)? {
                    return Ok(false);
                }
            }
            true
        }
        // A mapped type's key and a conditional type's `infer` names are
        // bound inside it. A declaration whose type parameter has the
        // same name (the contract rules it out) is compared as different,
        // which writes the body the reference carries instead.
        (
            Type::Mapped {
                key,
                constraint,
                name,
                template,
                optional,
                readonly,
            },
            Type::Mapped {
                key: carried_key,
                constraint: carried_constraint,
                name: carried_name,
                template: carried_template,
                optional: carried_optional,
                readonly: carried_readonly,
            },
        ) => {
            key == carried_key
                && !bindings.contains_key(key.as_str())
                && optional == carried_optional
                && readonly == carried_readonly
                && one(constraint, carried_constraint)?
                && match (name, carried_name) {
                    (None, None) => true,
                    (Some(name), Some(carried)) => one(name, carried)?,
                    _ => false,
                }
                && one(template, carried_template)?
        }
        (
            Type::Conditional {
                check,
                extends,
                infers,
                infer_constraints,
                true_ty,
                false_ty,
            },
            Type::Conditional {
                check: carried_check,
                extends: carried_extends,
                infers: carried_infers,
                infer_constraints: carried_constraints,
                true_ty: carried_true,
                false_ty: carried_false,
            },
        ) => {
            infers == carried_infers
                && !infers
                    .iter()
                    .any(|name| bindings.contains_key(name.as_str()))
                && same_constraints(infer_constraints, carried_constraints, &one)?
                && one(check, carried_check)?
                && one(extends, carried_extends)?
                && one(true_ty, carried_true)?
                && one(false_ty, carried_false)?
        }
        (Type::Intersection(members), Type::Intersection(carried)) => all(members, carried)?,
        (Type::Array(element), Type::Array(carried))
        | (Type::Readonly(element), Type::Readonly(carried))
        | (Type::KeyOf(element), Type::KeyOf(carried)) => one(element, carried)?,
        (
            Type::IndexedAccess { object, index },
            Type::IndexedAccess {
                object: carried_object,
                index: carried_index,
            },
        ) => one(object, carried_object)? && one(index, carried_index)?,
        (Type::Tuple(tuple), Type::Tuple(carried)) => {
            tuple.optional == carried.optional
                && all(&tuple.elements, &carried.elements)?
                // (A variadic element at the same position, INT-091.)
                && match (&tuple.variadic, &carried.variadic) {
                    (None, None) => true,
                    (Some(variadic), Some(carried)) => {
                        variadic.at == carried.at && one(&variadic.ty, &carried.ty)?
                    }
                    _ => false,
                }
        }
        (
            Type::Refined { original, ty },
            Type::Refined {
                original: carried_original,
                ty: carried_ty,
            },
        ) => one(original, carried_original)? && one(ty, carried_ty)?,
        (
            Type::InterfaceRef {
                mangled,
                package,
                name,
                args,
            },
            Type::InterfaceRef {
                mangled: carried_mangled,
                package: carried_package,
                name: carried_name,
                args: carried_args,
            },
        )
        | (
            Type::ClassRef {
                mangled,
                package,
                name,
                args,
            },
            Type::ClassRef {
                mangled: carried_mangled,
                package: carried_package,
                name: carried_name,
                args: carried_args,
            },
        )
        | (
            Type::AliasRef {
                mangled,
                package,
                name,
                args,
            },
            Type::AliasRef {
                mangled: carried_mangled,
                package: carried_package,
                name: carried_name,
                args: carried_args,
            },
        ) => {
            mangled == carried_mangled
                && package == carried_package
                && name == carried_name
                && all(args, carried_args)?
        }
        (
            Type::Alias {
                mangled,
                package,
                name,
                args,
                ty,
            },
            Type::Alias {
                mangled: carried_mangled,
                package: carried_package,
                name: carried_name,
                args: carried_args,
                ty: carried_ty,
            },
        ) => {
            mangled == carried_mangled
                && package == carried_package
                && name == carried_name
                && all(args, carried_args)?
                && one(ty, carried_ty)?
        }
        (Type::Union(members), Type::Union(carried)) => all(members, carried)?,
        // A type of no inner types compares as a whole; a pair of other
        // kinds differs at its tag, before any inner type is read.
        (declared, carried) if is_leaf(declared) => declared == carried,
        _ => false,
    })
}

/// [`same`] of two conditional types' `infer` constraints, by position
/// (`infer N extends C`, CD-031): each both absent or both the same type.
fn same_constraints(
    declared: &[Option<Type>],
    carried: &[Option<Type>],
    one: &dyn Fn(&Type, &Type) -> Result<bool, CompilerFailure>,
) -> Result<bool, CompilerFailure> {
    if declared.len() != carried.len() {
        return Ok(false);
    }
    for pair in declared.iter().zip(carried) {
        let same = match pair {
            (None, None) => true,
            (Some(declared), Some(carried)) => one(declared, carried)?,
            _ => false,
        };
        if !same {
            return Ok(false);
        }
    }
    Ok(true)
}

/// [`same`] of two object fields.
fn same_field(
    declared: &ObjectField,
    carried: &ObjectField,
    bindings: &BTreeMap<&str, &Type>,
    steps: &Cell<usize>,
    depth: usize,
) -> Result<bool, CompilerFailure> {
    Ok(declared.optional == carried.optional
        && declared.readonly == carried.readonly
        && declared.method == carried.method
        && same(&declared.ty, &carried.ty, bindings, steps, depth)?)
}

/// Whether `ty` holds no type.
fn is_leaf(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Number
            | Type::NumberLiteral(_)
            | Type::BigInt
            | Type::BigIntLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::Uint8Array
            | Type::Boolean
            | Type::BooleanLiteral(_)
            | Type::Null
            | Type::Undefined
            | Type::Void
            | Type::Unknown
            | Type::Error
            | Type::Never
            | Type::TypeVar(_)
            | Type::GenericParam { .. }
            | Type::NumberEnum { .. }
            | Type::StringEnum { .. }
            | Type::NonPrimitive
    )
}

/// Whether two generic function types' bounds, by type parameter, are the
/// same by `one`.
fn same_bounds(
    declared: &BTreeMap<String, Type>,
    carried: &BTreeMap<String, Type>,
    one: &dyn Fn(&Type, &Type) -> Result<bool, CompilerFailure>,
) -> Result<bool, CompilerFailure> {
    if declared.len() != carried.len() {
        return Ok(false);
    }
    for ((name, bound), (carried_name, carried_bound)) in declared.iter().zip(carried) {
        if name != carried_name || !one(bound, carried_bound)? {
            return Ok(false);
        }
    }
    Ok(true)
}
