//! The rule of row `flat-static-type` (O-140, D-298; STC0089): a call of
//! `Array#flat` whose type, TypeScript's `FlatArray`, may not be what the
//! run gives, as it decides from the types what JavaScript decides from
//! the values.
//!
//! `flat<A, D extends number = 1>(this: A, depth?: D): FlatArray<A, D>[]`,
//! where `FlatArray<Arr, Depth>` is `Arr` for a `Depth` of `-1`, and
//! otherwise, for an `Arr` that is an array type, `FlatArray` of its
//! element and of the depth one lower in a table of `-1` and the integers
//! from 0 to 20 (else `Arr`). JavaScript flattens by the depth's value,
//! truncated, one level where there is none (no argument, or an
//! `undefined` one), every element that is an array. A call is accepted
//! where both inputs are sure to be the run's:
//!
//! - the depth, `D`: integer literals from 0 to 20, or `number` (typed by
//!   every level); a type parameter only by a bound of such literals; and
//!   where the call may run with no depth, one that holds `1` or `number`
//!   (a type parameter: a bound of `1`);
//! - the array, `A`: every element the depth reaches is an array (or an
//!   interface over one), a primitive, `unknown` or `any`, or an object
//!   type that no array is a value of: with a required member no array has
//!   (a name that is no member of `Array`, `length` among them, and no
//!   index), or with a call or construct signature. A type parameter is
//!   read by its bound, where a caller may give an array for `unknown`.
//!
//! What it does not read is the row's form (f): an array a package types
//! with a required member of its own, held at an object type that names
//! that member.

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
use submilli_front_end::Span;

use super::methods::{MethodCall, iterated_type};
use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    Checker, LiteralValue, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeData, TypeFlags,
    TypeId,
};
use crate::quoting::shortened;
use crate::sources::text_of;
use crate::type_parts::{recorded_type, union_members};

/// The deepest level of `FlatArray`'s table of depths.
const TABLE: u8 = 20;

/// The levels a depth of type `number` is typed by: every one of the
/// table, after the array's own.
const EVERY_LEVEL: u8 = 22;

/// The most array types one call's walk reads ([`FlatTypes::walk_elements`]):
/// a generic interface over arrays of itself (`interface N<T> extends
/// Array<N<[T]> | N<T[]>> {}`) has new ones at each level.
const MAX_ARRAYS: usize = 1_024;

/// What a member of a depth's type is to `FlatArray`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Depth {
    /// An integer literal of the table, from 0.
    Level(u8),
    /// `number`: every level.
    Number,
    /// A literal that is no integer of the table from 0 (`-1`, the
    /// table's end, typed the array itself; `0.5`), or a type that is no
    /// number's.
    Unlisted,
}

/// The input of a call whose type may not be what the run reads, and its
/// repair.
#[derive(Clone)]
struct Differs {
    what: String,
    repair: &'static str,
}

/// What the rule has read of the program's types, each once.
#[derive(Default)]
pub(super) struct FlatTypes {
    /// The names of `Array`'s members, once asked.
    array_members: Option<FxHashSet<String>>,
    /// Whether no array is a value of each object type
    /// ([`Self::is_no_array`]).
    no_arrays: FxHashMap<TypeId, bool>,
    /// The element that may differ of each array type flattened by so many
    /// levels ([`Self::differing_element`]).
    elements: FxHashMap<(TypeId, u8), Option<Differs>>,
    /// The array types that finished walks read, each by so many levels and
    /// as of a type parameter's bound or not: none of their elements may
    /// differ.
    alike: FxHashSet<(TypeId, u8, Option<TypeId>)>,
}

impl FlatTypes {
    /// The STC0089 error of the call `call` of `flat`, at `span`, where its
    /// type may not be what the run gives.
    pub(super) fn error(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        call: &MethodCall,
        span: Span,
    ) -> Option<Diagnostic> {
        let signature = checker.typed_facts().expression(call.call)?.signature?;
        let arguments = checker.resolved_type_arguments(signature)?;
        let mut arguments = arguments.iter().copied();
        let (array, depth) = (arguments.next()?, arguments.next()?);
        checker.begin_query();
        let absent = may_have_no_depth(checker, ast, call);
        let differs = match flattened_levels(checker, depth, absent) {
            Ok(levels) => self.differing_element(checker, ast, array, levels)?,
            Err(differs) => differs,
        };
        Some(
            Diagnostic::stc(
                Stc::FlatStaticType,
                span,
                format!(
                    "the type of this `flat` may not be what it gives: {}",
                    differs.what
                ),
            )
            .with_note(differs.repair),
        )
    }

    /// The element of the array type `array` that a run of `levels` levels
    /// may flatten and whose type is not sure to be flattened alike, if
    /// there is one. A work list, each type once a level.
    fn differing_element(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        array: TypeId,
        levels: u8,
    ) -> Option<Differs> {
        if let Some(known) = self.elements.get(&(array, levels)) {
            return known.clone();
        }
        let differs = self.walk_elements(checker, ast, array, levels);
        self.elements.insert((array, levels), differs.clone());
        differs
    }

    /// [`Self::differing_element`], not asked before; none in a type past
    /// [`MAX_ARRAYS`].
    fn walk_elements(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        array: TypeId,
        levels: u8,
    ) -> Option<Differs> {
        let mut seen: FxHashSet<(TypeId, u8, Option<TypeId>)> = FxHashSet::default();
        // Each array type, the levels it is flattened by, and the type
        // parameter whose bound it is of, if any.
        let mut pending = vec![(array, levels, None)];
        while let Some((array, levels, bounded)) = pending.pop() {
            let Some(below) = levels.checked_sub(1) else {
                continue;
            };
            let read = (array, levels, bounded);
            if self.alike.contains(&read) || !seen.insert(read) {
                continue;
            }
            if seen.len() > MAX_ARRAYS {
                return None;
            }
            for (member, parameter) in read_members(checker, array) {
                let bounded = parameter.or(bounded);
                let Some(element) = iterated_type(checker, member) else {
                    continue;
                };
                for (element, parameter) in read_members(checker, element) {
                    let parameter = parameter.or(bounded);
                    let flags = checker.ty(element).flags;
                    if flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                        // `unknown` and `any` hold what the run gives; a
                        // caller may give a type parameter of that bound
                        // any type.
                        if let Some(parameter) = parameter {
                            return Some(of_a_type_parameter(checker, parameter));
                        }
                    } else if flags.intersects(TypeFlags::PRIMITIVE | TypeFlags::NEVER)
                        || is_primitive_brand(checker, element)
                    {
                        // Neither the type nor the run flattens it.
                    } else if checker.is_array_like_type(element) {
                        pending.push((element, below, parameter));
                    } else if !self.is_no_array(checker, ast, element) {
                        return Some(match parameter {
                            Some(parameter) => of_a_type_parameter(checker, parameter),
                            None => of_an_element(checker, element),
                        });
                    }
                }
            }
        }
        self.alike.extend(seen);
        None
    }

    /// Whether no array is a value of the object type `t`: it has a call or
    /// construct signature, or a required member that no array and no tuple
    /// has, one named neither as a member of `Array` nor as an index.
    fn is_no_array(&mut self, checker: &mut Checker<'_>, ast: &Ast, t: TypeId) -> bool {
        if let Some(&known) = self.no_arrays.get(&t) {
            return known;
        }
        let array_members = self.array_members.get_or_insert_with(|| {
            let array = checker.global_array_type;
            let members = checker.get_properties_of_type(array);
            members
                .iter()
                .map(|member| member_name(checker, ast, *member))
                .collect()
        });
        let signed = [SignatureKind::CALL, SignatureKind::CONSTRUCT]
            .into_iter()
            .any(|kind| !checker.get_signatures_of_type(t, kind).is_empty());
        let no_array = signed || {
            let members = checker.get_properties_of_type(t);
            members.iter().any(|member| {
                let name = member_name(checker, ast, *member);
                let index = !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit());
                let optional = checker.sym(*member).flags.intersects(SymbolFlags::OPTIONAL);
                !optional && !index && !array_members.contains(&name)
            })
        };
        self.no_arrays.insert(t, no_array);
        no_array
    }
}

/// The members of the type `t`, a union's each, and of a member of a type
/// parameter's kind (a type parameter, an indexed access, a conditional
/// type) those of its base constraint, each with that member: a caller may
/// give any type of the bound. One of no bound is `unknown`'s.
fn read_members(checker: &mut Checker<'_>, t: TypeId) -> Vec<(TypeId, Option<TypeId>)> {
    let mut members = Vec::new();
    for member in union_members(checker, t) {
        if !checker
            .ty(member)
            .flags
            .intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
        {
            members.push((member, None));
            continue;
        }
        let constraint = checker.get_base_constraint_of_type_exported(member);
        if constraint.is_nil() || constraint == member {
            members.push((checker.unknown_type, Some(member)));
            continue;
        }
        members.extend(
            union_members(checker, constraint)
                .into_iter()
                .map(|bound| (bound, Some(member))),
        );
    }
    members
}

/// Whether `t` is an intersection with a primitive (`number & { __brand?:
/// "N" }`), whose values are the primitive's.
fn is_primitive_brand(checker: &Checker<'_>, t: TypeId) -> bool {
    checker.ty(t).flags.intersects(TypeFlags::INTERSECTION)
        && intersected(checker, t)
            .into_iter()
            .any(|part| checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE))
}

/// The difference of an element of the type parameter `parameter`.
fn of_a_type_parameter(checker: &mut Checker<'_>, parameter: TypeId) -> Differs {
    let text = shortened(&checker.type_to_string(parameter));
    Differs {
        what: format!(
            "a caller may give the type parameter `{text}` an element type that an array is a value of (`{{ length: number }}`), which the run flattens and the type keeps"
        ),
        repair: "bound the type parameter by a type no array is a value of (`T extends string | number`), or write the element type out",
    }
}

/// The difference of an element of the object type `element`.
fn of_an_element(checker: &mut Checker<'_>, element: TypeId) -> Differs {
    let text = shortened(&checker.type_to_string(element));
    Differs {
        what: format!(
            "an array may be a value of its element type `{text}`, which the run flattens and the type keeps"
        ),
        repair: "write an element type that says what it holds (`(number | number[])[]`), or a member that no array has",
    }
}

/// Whether the call `call` of `flat` may run with no depth: it passes none,
/// spreads its arguments (of which there may be none), or passes one whose
/// type holds `undefined`.
fn may_have_no_depth(checker: &Checker<'_>, ast: &Ast, call: &MethodCall) -> bool {
    let Some(depth) = call.call.arguments(ast).iter().next() else {
        return true;
    };
    if depth.kind(ast) == SyntaxKind::SpreadElement {
        return true;
    }
    recorded_type(checker, depth).is_some_and(|ty| {
        union_members(checker, ty)
            .into_iter()
            .any(|member| checker.ty(member).flags.intersects(TypeFlags::UNDEFINED))
    })
}

/// The levels a call of `flat` typed by the depth `depth` may flatten
/// (`absent`: whether it may run with no depth), where the type and the run
/// agree on them; else how they may not.
fn flattened_levels(checker: &mut Checker<'_>, depth: TypeId, absent: bool) -> Result<u8, Differs> {
    let read = read_members(checker, depth);
    let of_a_type_parameter = read.iter().any(|(_, parameter)| parameter.is_some());
    let members: Vec<Depth> = read
        .into_iter()
        .map(|(member, _)| depth_member(checker, member))
        .collect();
    let text = shortened(&checker.type_to_string(depth));
    if members.contains(&Depth::Unlisted) {
        return Err(Differs {
            what: format!(
                "its depth is `{text}`, and TypeScript knows the levels of the integers from 0 to {TABLE} alone (it types a depth of `-1` as the array itself)"
            ),
            repair: "pass an integer depth from 0 to 20; `flat(0)` copies the array",
        });
    }
    let any_number = members.contains(&Depth::Number);
    if of_a_type_parameter && any_number {
        return Err(Differs {
            what: format!(
                "a caller may give its depth's type parameter `{text}` a depth TypeScript does not know the levels of (`-1`)"
            ),
            repair: "bound the type parameter by the depths it takes (`D extends 0 | 1 | 2`), or type the depth `number`",
        });
    }
    // Whether a run of no depth, one level, is typed: by a type that holds
    // `1`; by a type parameter only where its bound is `1`.
    let one_level_is_typed = if of_a_type_parameter {
        members.iter().all(|member| *member == Depth::Level(1))
    } else {
        any_number || members.contains(&Depth::Level(1))
    };
    if absent && !one_level_is_typed {
        return Err(Differs {
            what: format!(
                "it may run with no depth, which flattens one level, and is typed by a depth of `{text}`"
            ),
            repair: "pass a depth that is not `undefined`, or leave the type arguments out",
        });
    }
    Ok(members
        .iter()
        .map(|member| match member {
            Depth::Level(level) => *level,
            Depth::Number => EVERY_LEVEL,
            Depth::Unlisted => 0,
        })
        .max()
        .unwrap_or(0))
}

/// What the member `t` of a depth's type is to `FlatArray`: a literal by
/// its value (through a brand's intersection), else `number`.
fn depth_member(checker: &Checker<'_>, t: TypeId) -> Depth {
    let parts = intersected(checker, t);
    let literal = parts.iter().find_map(|part| match &checker.ty(*part).data {
        TypeData::Literal(literal) => match &literal.value {
            Some(LiteralValue::Number(number)) => Some(number.0),
            _ => None,
        },
        _ => None,
    });
    if let Some(value) = literal {
        return (0..=TABLE)
            .find(|level| f64::from(*level).to_bits() == value.to_bits())
            .map_or(Depth::Unlisted, Depth::Level);
    }
    let number = parts
        .iter()
        .any(|part| checker.ty(*part).flags.intersects(TypeFlags::NUMBER));
    if number {
        Depth::Number
    } else {
        Depth::Unlisted
    }
}

/// The parts of `t` when it is an intersection, else `t` alone.
fn intersected(checker: &Checker<'_>, t: TypeId) -> Vec<TypeId> {
    let ty = checker.ty(t);
    if ty.flags.intersects(TypeFlags::INTERSECTION) {
        ty.types().to_vec()
    } else {
        vec![t]
    }
}

/// The name of the member `member`.
fn member_name(checker: &Checker<'_>, ast: &Ast, member: SymbolId) -> String {
    text_of(ast.names.text(&checker.sym(member).name))
}
