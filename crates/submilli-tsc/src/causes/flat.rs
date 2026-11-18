//! The detector of `flat-static-type` (`docs/divergences.md` §7,
//! `Proposed`, INT-036): a call of `Array#flat` whose type, TypeScript's
//! `FlatArray`, decides from the types what JavaScript decides from the
//! values.
//!
//! `flat<A, D extends number = 1>(this: A, depth?: D): FlatArray<A, D>[]`,
//! where `FlatArray<Arr, Depth>` is `Arr` for a `Depth` of `-1`, and
//! otherwise, for an `Arr` that is an array type, `FlatArray` of its
//! element and of the depth one lower in a table of `-1` and the integers
//! from 0 to 20 (else `Arr`). JavaScript flattens by the depth's value,
//! truncated, one level where there is none (no argument, or an
//! `undefined` one), every element that is an array. The type's two
//! inputs each differ from what the run reads:
//!
//! - the depth, `D`: where it may be `-1` (typed the array itself, one
//!   level deeper than the copy the run gives), where it is a literal
//!   that is no integer of the table (`0.5`, which runs as `0`), where it
//!   is a type parameter that a caller may give either (its bound holds
//!   one, or is `number`), and where the call may run with no depth while
//!   `D` is not sure to be `1`'s (it holds neither `1` nor `number`, or
//!   is a type parameter whose bound is not `1`);
//! - the array, `A`: where an element the run may flatten has a type
//!   that is no array type and that an array or a tuple may be a value
//!   of (`{ length: number }`, `{ 0: number }`, `{ a?: number }`,
//!   `object`: kept in the type, flattened in the run), or a type
//!   parameter's, which a caller may give such a type. An object type
//!   holds no array where it has a required member that no array has (a
//!   name that is no member of `Array`, `length` among them, and no
//!   index): an array of the script has no member of its own that a
//!   type states (the prelude's `Object.assign` gives its first
//!   argument's type). A package's value may (`number[] & { tag:
//!   string }` held at `{ tag: string }`), and so may an array narrowed
//!   by `in` after `Object.assign` and a class over `Array`: those forms
//!   are the row's text only, not read here, and an element of a
//!   function type, which holds no array, is a site (test-support, the
//!   operator, 2026-11-18).
//!
//! The detector fires unless it reads the call as none of these: a
//! receiver or an element whose type it does not read (a type
//! parameter's, an interface over an array) is a site.

use rustc_hash::FxHashSet;
use submilli_front_end::compiler_error::CompilerFailure;

use super::{Cause, Scan};
use crate::prelude::{
    LiteralValue, Node, SymbolFlags, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId,
    get_source_file_of_node,
};
use crate::sources::text_of;

/// The deepest level of `FlatArray`'s table of depths.
const TABLE: u8 = 20;

/// The levels a depth of type `number` is typed by: every one of the
/// table, after the array's own.
const EVERY_LEVEL: u8 = 22;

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

impl Scan<'_, '_> {
    /// `flat-static-type` (`Proposed`): a call of a method `flat` that
    /// the global scope declares with an array's and a depth's type
    /// parameter (a script's own method of that name is its own), read by
    /// the type arguments the call resolved to (see the module).
    pub(super) fn flat_static_type(&mut self) -> Result<(), CompilerFailure> {
        for call in self.of_kind(SyntaxKind::CallExpression) {
            if !self.names_flat(call.expression(self.ast)) {
                continue;
            }
            let Some(signature) = self.facts(call).and_then(|facts| facts.signature) else {
                continue;
            };
            let declaration = self.checker.sig(signature).declaration;
            if declaration.is_nil() || get_source_file_of_node(self.ast, declaration) == self.root {
                continue;
            }
            let arguments = self.checker.resolved_type_arguments(signature);
            let Some((array, depth)) = arguments.and_then(|arguments| {
                let mut arguments = arguments.iter().copied();
                Some((arguments.next()?, arguments.next()?))
            }) else {
                continue;
            };
            let absent = self.may_have_no_depth(call);
            let why = match self.flattened_levels(depth, absent) {
                Ok(levels) => self.unread_element(array, levels),
                Err(why) => Some(why),
            };
            if let Some(why) = why {
                self.found(Cause::FlatStaticType, call, why)?;
            }
        }
        Ok(())
    }

    /// Whether the call `call` of `flat` may run with no depth: it passes
    /// none, spreads its arguments (of which there may be none), or
    /// passes one whose type holds `undefined`.
    fn may_have_no_depth(&self, call: Node) -> bool {
        let Some(depth) = call.arguments(self.ast).iter().next() else {
            return true;
        };
        if depth.kind(self.ast) == SyntaxKind::SpreadElement {
            return true;
        }
        self.facts(depth).is_some_and(|facts| {
            self.constituents(facts.ty).into_iter().any(|member| {
                self.checker
                    .ty(member)
                    .flags
                    .intersects(TypeFlags::UNDEFINED)
            })
        })
    }

    /// The levels a call of `flat` typed by the depth `depth` may flatten
    /// (`absent`: whether it may run with no depth), where the type and
    /// the run agree on them; else why they may not.
    fn flattened_levels(&mut self, depth: TypeId, absent: bool) -> Result<u8, String> {
        let of_a_type_parameter = self.constituents(depth).into_iter().any(|member| {
            self.checker
                .ty(member)
                .flags
                .intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
        });
        // (A type parameter by the members of its bound.)
        let members: Vec<Depth> = self
            .constrained_constituents(depth)
            .into_iter()
            .map(|member| self.depth_member(member))
            .collect();
        let text = self.checker.type_to_string(depth);
        if members.contains(&Depth::Unlisted) {
            return Err(format!(
                "a depth of `{text}` may be no integer from 0 to {TABLE}, the levels the type knows (`-1` is typed the array itself)"
            ));
        }
        let any_number = members.contains(&Depth::Number);
        if of_a_type_parameter && any_number {
            return Err(format!(
                "a caller may give the depth's type parameter `{text}` a depth the type knows no level of"
            ));
        }
        // Whether a run of no depth, one level, is typed: by a type that
        // holds `1`; by a type parameter only where its bound is `1`.
        let one_level_is_typed = if of_a_type_parameter {
            members.iter().all(|member| *member == Depth::Level(1))
        } else {
            any_number || members.contains(&Depth::Level(1))
        };
        if absent && !one_level_is_typed {
            return Err(format!(
                "the call may run with no depth, which flattens one level, and is typed by a depth of `{text}`"
            ));
        }
        let deepest = members
            .iter()
            .map(|member| match member {
                Depth::Level(level) => *level,
                Depth::Number => EVERY_LEVEL,
                Depth::Unlisted => 0,
            })
            .max()
            .unwrap_or(0);
        // (A call that may run with no depth holds `1` or `number`.)
        Ok(deepest)
    }

    /// What the member `t` of a depth's type is to `FlatArray`: a literal
    /// by its value (through a brand's intersection), else `number`.
    fn depth_member(&self, t: TypeId) -> Depth {
        let parts = self.intersected(t);
        let literal = parts
            .iter()
            .find_map(|part| match &self.checker.ty(*part).data {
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
            .any(|part| self.checker.ty(*part).flags.intersects(TypeFlags::NUMBER));
        if number {
            Depth::Number
        } else {
            Depth::Unlisted
        }
    }

    /// Why the type of a `flat` of the array type `array` that may
    /// flatten `levels` levels may not be the run's, by an element the
    /// run may flatten whose type is not read as one the type flattens
    /// too, if there is one. A work list, each type once a level.
    fn unread_element(&mut self, array: TypeId, levels: u8) -> Option<String> {
        let array_members = self.array_member_names();
        let unread = TypeFlags::PRIMITIVE | TypeFlags::ANY_OR_UNKNOWN | TypeFlags::NEVER;
        let mut seen: FxHashSet<(TypeId, u8)> = FxHashSet::default();
        let mut pending = vec![(array, levels)];
        while let Some((array, levels)) = pending.pop() {
            let Some(below) = levels.checked_sub(1) else {
                continue;
            };
            if !seen.insert((array, levels)) {
                continue;
            }
            for member in self.constituents(array) {
                if !self.checker.is_array_or_tuple_type(member) {
                    let text = self.checker.type_to_string(member);
                    return Some(format!(
                        "the elements of `{text}`, no array type the type is read by, may be flattened"
                    ));
                }
                let elements = self.checker.get_type_arguments(member);
                for element in elements.iter().copied() {
                    for element in self.constituents(element) {
                        let flags = self.checker.ty(element).flags;
                        if self.checker.is_array_or_tuple_type(element) {
                            pending.push((element, below));
                        } else if flags.intersects(unread) {
                            // Neither the type nor the run flattens it
                            // (`unknown` and `any` hold what the run gives).
                        } else if flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE) {
                            let text = self.checker.type_to_string(element);
                            return Some(format!(
                                "a caller may give the element's type parameter `{text}` a type that holds arrays and is none"
                            ));
                        } else if !self.has_a_member_no_array_has(element, &array_members) {
                            let text = self.checker.type_to_string(element);
                            return Some(format!(
                                "an array may be a value of the element type `{text}`, no array type: the run flattens it and the type keeps it"
                            ));
                        }
                    }
                }
            }
        }
        None
    }

    /// The names of an array's members (`Array`'s, `length` among them).
    fn array_member_names(&mut self) -> FxHashSet<String> {
        let never = self.checker.never_type;
        let array = self.checker.create_array_type(never);
        let members = self.checker.get_properties_of_type(array);
        members
            .iter()
            .map(|member| self.member_name(*member))
            .collect()
    }

    /// Whether the object type `t` has a required member that no array
    /// and no tuple has: one named neither as a member of `Array` nor as
    /// an index.
    fn has_a_member_no_array_has(&mut self, t: TypeId, array_members: &FxHashSet<String>) -> bool {
        let members = self.checker.get_properties_of_type(t);
        members.iter().any(|member| {
            let name = self.member_name(*member);
            let index = !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit());
            let optional = self
                .checker
                .sym(*member)
                .flags
                .intersects(SymbolFlags::OPTIONAL);
            !optional && !index && !array_members.contains(&name)
        })
    }

    /// The name of the member `member`.
    fn member_name(&self, member: SymbolId) -> String {
        text_of(self.ast.names.text(&self.checker.sym(member).name))
    }

    /// Whether the callee `node` is a member named `flat`, through
    /// parentheses and `!`.
    fn names_flat(&self, node: Node) -> bool {
        let mut node = node;
        while matches!(
            node.kind(self.ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            node = node.expression(self.ast);
        }
        node.kind(self.ast) == SyntaxKind::PropertyAccessExpression
            && text_of(node.name(self.ast).text(self.ast)) == "flat"
    }
}
