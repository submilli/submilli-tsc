//! A pattern's keys and the reads its value decides (INT-060, D-377,
//! D-382), in binding and assignment patterns alike (`patterns`,
//! `assignment_patterns`).
//!
//! - **A computed key** (`{ [k]: v }`) is evaluated first, as JavaScript
//!   evaluates a property's name before it reads it. A key of one string
//!   or number literal type names its property, read as a key written so
//!   is (its expression held for its effect, a literal not); any other is
//!   held and reads the element it names of the held value as `o[k]`
//!   reads it, of TypeScript's type of the element (`getIndexedAccessType`
//!   of the key's type): by its name of an object (a number by
//!   ToPropertyKey), by its index of an array or a tuple (a string by the
//!   number whose canonical name it is, `keyed`), and, with a default
//!   where the element's type has no `undefined`, `ToString(#key) in #p ?
//!   #p[#key] : undefined`, as JavaScript finds no property there.
//! - **A read the value decides** (`dispatch`'s groups other than the one
//!   plain read: a union with primitives, objects of two readings, a type
//!   parameter's or a generic intersection's value) is `dispatch`'s chain
//!   over the held value, each group reading its view of it as its
//!   values read the property, of TypeScript's type of the element.
//! - **A numeric name that is no array index** (`"-1"`, `"1.5"`) of an
//!   array or a tuple, which TypeScript reads through the number index
//!   signature, names no element (an element is written only at an array
//!   index, row `array-out-of-range`): with a default, the default; else
//!   the element at that number, as `xs["-1"]` reads it (row
//!   `missing-value`).
//! - **A defaulted property an object literal lacks** (`const { b = 2 } =
//!   {}`), which TypeScript reads as `undefined` of a value of the
//!   literal's own type (`getPropertyTypeForIndexType` with
//!   `AllowMissing`), reads `undefined`: the default.
//! - **A method read off a value's prototype** (`const { includes } =
//!   xs`) keeps JavaScript's unbound method, refused as its plain read
//!   is where its value is kept (D-353; owner EXT-001, CD-020 (a) rejected
//!   for now, D-358).
//! - **A defaulted read by index of a value that may be a primitive**
//!   (`in` of a primitive throws) or whose values read elements in more
//!   than one way or through a bound (INT-061, D-390) is tested as each
//!   value reads it: a string's, an array's or a tuple's element only at
//!   an array index, `Number.isInteger(i) && 0 <= i ? v.at(i) :
//!   undefined`; an object's by `in` of the held value in the objects'
//!   branch; and so a read through an index signature that the value
//!   decides.
//! - **A key that may name a member** of a value read by index
//!   (`"length" | "0"`, INT-061, D-391) picks the read by its value, as
//!   `xs[k]` reads it (`keyed`, D-270): `patterns`' `literal_chain`.

use submilli_front_end::typed_ast::{Intrinsic, TypedExprKind, TypeofTagKind};
use submilli_front_end::{BinOp, ExprId, Ident, ObjectField, Type};

use super::dispatch::{Group, Reading, Site, Tag, Use};
use super::elements::Indexing;
use super::keyed::{is_number_key, is_string_key};
use super::patterns::{Declared, Held, PatternElement, Read};
use super::script::{Lowerer, Step};
use crate::absent_member_rules::LiteralMiss;
use crate::prelude::{
    AccessFlags, Node, ObjectFlags, SymbolId, SyntaxKind, TypeData, TypeFlags, TypeId,
};

/// The members that JavaScript's functions, strings, byte arrays and arrays
/// (a regular expression's match) have and the prelude does not declare.
const UNDECLARED_MEMBERS: &[(ValueShape, &[&str])] = &[
    (
        ValueShape::Function,
        &[
            "name",
            "length",
            "prototype",
            "arguments",
            "caller",
            "apply",
            "bind",
            "call",
        ],
    ),
    (
        ValueShape::String,
        &[
            "anchor",
            "big",
            "blink",
            "bold",
            "fixed",
            "fontcolor",
            "fontsize",
            "italics",
            "link",
            "small",
            "strike",
            "sub",
            "sup",
            "toLocaleLowerCase",
            "toLocaleUpperCase",
        ],
    ),
    (ValueShape::Bytes, &["buffer", "byteOffset"]),
    (ValueShape::Array, &["index", "input", "groups", "indices"]),
];

/// The members that JavaScript's errors, regular expressions and iterators
/// have and the prelude does not declare: objects, whose other members the
/// prelude's class declares.
const UNDECLARED_OBJECT_MEMBERS: &[(ObjectShape, &[&str])] = &[
    (ObjectShape::Error, &["stack"]),
    (
        ObjectShape::RegExp,
        &["hasIndices", "unicodeSets", "compile"],
    ),
    (ObjectShape::Iterator, &["drop", "take", "toArray"]),
];

/// An object with a member the prelude does not declare
/// ([`UNDECLARED_OBJECT_MEMBERS`]).
#[derive(Clone, Copy)]
enum ObjectShape {
    Error,
    RegExp,
    /// What has a `next`: no class of the prelude's is every iterator's.
    Iterator,
}

/// What a value of an object type may be but a plain object or a class's
/// instance, each with members no such type names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ValueShape {
    Array,
    Bytes,
    Function,
    String,
    /// A number, a boolean or a bigint.
    Scalar,
}

/// What a value of a [`ValueShape`] gives a name that TypeScript's type of
/// it does not show.
#[derive(Clone, Copy, PartialEq)]
enum HiddenMember {
    /// It has no member of the name.
    None,
    /// Its `length`, a number, where the name it binds holds one.
    Length,
    /// The element at the index, where it has one, at a type that nothing
    /// proves the name's.
    Element(f64),
    /// A member at a type that is not the name's (a method, a function's
    /// `name`, which the prelude does not declare).
    Mistyped,
}

/// A key a pattern reads an element by, which `o[k]`'s route reads.
#[derive(Clone, Copy)]
enum PatternKey<'k> {
    /// A computed key, held, and its expression.
    Held(&'k Held, Node),
    /// A numeric name written as the key (`{ "1": c }`), and its number.
    Numeric(&'k str, f64),
}

/// What a computed key gives its element.
pub(super) enum ComputedKey {
    /// The name of the property it reads, read as a key written so is.
    Named(String),
    /// The read of the element it names, and the key held.
    Read { read: Read, key: Held },
}

impl<'l> Lowerer<'l, '_> {
    /// The computed key `key` (`[k]`) of the object pattern's element
    /// `element` of `held` (see the module documentation), its expression
    /// held in `into` where it is no literal.
    pub(super) fn computed_key(
        &mut self,
        element: &PatternElement,
        key: Node,
        held: &Held,
        into: &mut Declared<'_>,
    ) -> Step<ComputedKey> {
        let ast = self.ast;
        let expression = key.expression(ast);
        self.checker.begin_query();
        let key_type = self.checker.get_literal_type_from_property_name(key);
        let literal = self
            .checker
            .ty(key_type)
            .flags
            .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL);
        if literal && self.checker.is_type_usable_as_property_name(key_type) {
            let named = self.checker.get_property_name_from_type(key_type);
            let name = crate::sources::literal_text(&named);
            // (A name joined of two lone halves of a pair, `${"\ud83d"}${
            // "\ude00"}`, is one the checker keeps apart: no lookup by the
            // joined name finds it. Its value is read by the held key, I-709.)
            if crate::sources::port_text(&name) != named {
                let held_key = self.hold_key(key, expression, key_type, into)?;
                let by = PatternKey::Held(&held_key, expression);
                let defaulted = element.default.is_some();
                let read = self.keyed_element_read(key, held, by, key_type, defaulted)?;
                return Ok(ComputedKey::Read {
                    read,
                    key: held_key,
                });
            }
            if !crate::element_keys::is_literal_key(ast, expression) {
                self.hold_key(key, expression, key_type, into)?;
            }
            return Ok(ComputedKey::Named(name));
        }
        // A key of another type names no property the tree's values hold by
        // a string or a number: a unique symbol's (none in Submilli's global
        // scope), or one the pin rejects (TS2464, TS2538), covered by its
        // error.
        if !self.is_string_or_number_key(key_type) {
            let text = self.type_text(key_type);
            return Err(self.refuse(
                key,
                &format!("a computed key of the type `{text}` in a pattern"),
            ));
        }
        let held_key = self.hold_key(key, expression, key_type, into)?;
        let defaulted = element.default.is_some();
        let key_node = key;
        let key = PatternKey::Held(&held_key, expression);
        let read = self.computed_read(key_node, held, key, key_type, defaulted)?;
        Ok(ComputedKey::Read {
            read,
            key: held_key,
        })
    }

    /// Whether a value of the key type `key_type` is a string or a number:
    /// each member of a union is (`string | number`, `0 | "1"`), by
    /// TypeScript's own test (`isTypeAssignableToKind`: a branded string
    /// is a string's). A generic key (a type parameter's, a `keyof`'s) is
    /// read by its name as `t[k]` reads it (`keyed`).
    pub(super) fn is_string_or_number_key(&mut self, key_type: TypeId) -> bool {
        let keys = TypeFlags::STRING_LIKE | TypeFlags::NUMBER_LIKE;
        if self.checker.is_generic_index_type(key_type) {
            return true;
        }
        let members: Vec<TypeId> = match &self.checker.ty(key_type).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![key_type],
        };
        members
            .into_iter()
            .all(|member| self.checker.is_type_assignable_to_kind(member, keys))
    }

    /// Holds the key `expression` of the computed key `key`, of the
    /// checker's type `key_type`, in `into`: a value the checker rejected
    /// is a placeholder (INT-026).
    fn hold_key(
        &mut self,
        key: Node,
        expression: Node,
        key_type: TypeId,
        into: &mut Declared<'_>,
    ) -> Step<Held> {
        let rejected = self.is_rejected_value(key, expression)?;
        // (At the statement's level, as a declaration's initializer is:
        // the expression enters its own node.)
        let (value, ty) = if rejected {
            self.rejected_placeholder(expression)?
        } else if self.may_hold_no_string(expression) {
            // (A string to TypeScript: converted, as `t[k]` converts it.)
            (self.lower_property_key(expression)?, Type::String)
        } else {
            self.lower_expression(expression)?
        };
        self.hold(key, value, ty, key_type, into)
    }

    /// The read of the element the held key `key` (of the checker's type
    /// `key_type`, no literal's) names of `held`, for the computed key
    /// `at`, its parts below the current level (see the module
    /// documentation).
    fn computed_read(
        &mut self,
        at: Node,
        held: &Held,
        key: PatternKey<'_>,
        key_type: TypeId,
        defaulted: bool,
    ) -> Step<Read> {
        // A key the checker typed by its error recovery (an undeclared name,
        // TS2304): its error covers the read (INT-026).
        if self.checker.is_error_type(key_type) && self.covering().has_errors() {
            return Err(super::script::Stop::Covered);
        }
        self.checker.begin_query();
        // TypeScript reads a defaulted element of an object literal's value
        // by a key no index signature reads as `undefined` (`AllowMissing`),
        // where JavaScript reads the property the key names, if the literal
        // has it: no tree is both (row `literal-computed-key`, `Proposed`,
        // rule 4; a refusal owned by the row, as D-271's).
        // The rest of a union of keys is read by the literal's index signature
        // (`"a" | number` of `{ a: 1, [n]: 5 }`, I-931), or by none, which
        // TypeScript reads as `undefined` too.
        if defaulted && !self.checker.is_generic_index_type(key_type) {
            let members: Vec<TypeId> = match &self.checker.ty(key_type).data {
                TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
                _ => vec![key_type],
            };
            for member in members {
                if self.is_literal_key_type(member) {
                    let name = crate::sources::literal_text(
                        &self.checker.get_property_name_from_type(member),
                    );
                    let miss = self.literal_miss(held, &name);
                    if matches!(miss, LiteralMiss::Inherited | LiteralMiss::Spread) {
                        return Err(self.refuse_literal_miss(at, held, &name, miss));
                    }
                } else if self
                    .checker
                    .ty(held.checked)
                    .object_flags
                    .intersects(ObjectFlags::OBJECT_LITERAL)
                    && self
                        .checker
                        .get_applicable_index_info(held.checked, member)
                        .is_nil()
                {
                    let (key_text, value_text) =
                        (self.type_text(key_type), self.type_text(held.checked));
                    return Err(self.refuse(
                        at,
                        &format!(
                            "a defaulted element by a key of the type `{key_text}` of the object literal `{value_text}`, which TypeScript reads as `undefined`"
                        ),
                    ));
                }
            }
        }
        // (A class's `this`, which the tree holds as the class's instance,
        // and a `this` held at an intersection, `this & D` of a subclass's
        // narrowing or TypeScript's `this & Other & …` of an unreached one,
        // whose members are read by name off the instance or through the
        // part that declares each, `dispatch`, I-473, I-476: by the chain
        // of their names too.)
        // (So is a union with a type parameter, `T | I`, whose values the
        // tree reads by a key in no one way, I-601.)
        // (So is a generic intersection with a class's instance, which the
        // tree holds as the class's instance, `T & Set<number>`, as its
        // element `m[k]` is: the validator reads a class's instance by name
        // only at a generic element, `validate::element_indexing`.)
        if (!self.is_generic_element_type(held.checked)
            || self.class_this_types.contains_key(&held.checked)
            || self.holds_class_this_type(held.checked)
            || matches!(held.ty.peel(), Type::ClassRef { .. })
            || self.is_type_parameter_union(held.checked))
            && let Some(read) = self.member_key_read(at, held, key, key_type, defaulted)?
        {
            return Ok(read);
        }
        self.keyed_element_read(at, held, key, key_type, defaulted)
    }

    /// The read of the element the held key `key` (of the checker's type
    /// `key_type`, no literal's, or literals that name elements only)
    /// names of `held`, for the computed key `at`, its parts below the
    /// current level (see the module documentation).
    fn keyed_element_read(
        &mut self,
        at: Node,
        held: &Held,
        key: PatternKey<'_>,
        key_type: TypeId,
        defaulted: bool,
    ) -> Step<Read> {
        let flags = if defaulted {
            AccessFlags::EXPRESSION_POSITION | AccessFlags::ALLOW_MISSING
        } else {
            AccessFlags::EXPRESSION_POSITION
        };
        let checked = self.checker.get_indexed_access_type_or_undefined(
            held.checked,
            key_type,
            flags,
            at,
            None,
        );
        // The pin's error where no index signature reads the key (TS7053).
        if checked.is_nil() {
            return Err(self.refuse_kind(at));
        }
        let ty = self.lower_type_at(checked, at)?;
        // A value read by index with a part that reads the property of any
        // name through its index signature (`number[] & { [k: string]:
        // number }` by a `string`): by the key's name on the value at that
        // part (`keyed`, I-185).
        if let PatternKey::Held(name, _) = key
            && !is_number_key(&name.ty)
            && let Some(view) = self.named_view_of(held.checked)
        {
            return self.named_element_read(at, held, key, view, (ty, checked), defaulted);
        }
        let string = held.ty.is_string_shaped();
        // A type parameter's value whose bound reads no element by index,
        // by the key's name on the value as it is (`keyed`'s generic
        // element, tsc's `T[K]`).
        let generic = self.is_generic_element_type(held.checked);
        if generic {
            // (Row `missing-value`: its missing key is decided by
            // TypeScript's base constraint of the read, as the plain
            // read's is; the read is at the element the key names.)
            self.note_generic_read_of(at.parent(self.ast), checked)?;
        }
        let indexing = if generic {
            // (Refused below where the tree reads no element of the value, as
            // `keyed`'s generic receiver is.)
            Some(Indexing::ByName)
                .filter(|_| super::validate::element_indexing(&held.ty, &ty).is_some())
        } else {
            super::elements::indexing(&held.ty)
                .filter(|_| !held.ty.lowers_to_erased_slot() && !is_generic(&held.ty))
        };
        // A union whose values read elements in more than one way, decided
        // by the value (`keyed`'s groups, `dispatch`'s chain over the held
        // value).
        if indexing.is_none() && !generic {
            let values = self.values_of(held.checked);
            if let Some(groups) = self.element_groups_of(at, values)?
                && !groups.is_empty()
            {
                // (Its test of presence is inside each branch: `in` of a
                // primitive throws, D-390.)
                if defaulted
                    && (!ty.holds_undefined() || self.may_miss_an_element(&groups, key_type))
                {
                    return self.guarded_read_by_index(
                        at,
                        held,
                        key,
                        key_type,
                        Some(groups),
                        checked,
                    );
                }
                return self.computed_read_by_value(at, held, key, key_type, groups, (ty, checked));
            }
        }
        let indexing = match indexing {
            Some(Indexing::ByName) if !string => Indexing::ByName,
            Some(Indexing::ByElement) => Indexing::ByElement,
            _ => {
                let (key_text, value_text) =
                    (self.type_text(key_type), self.type_text(held.checked));
                return Err(self.refuse(
                    at,
                    &format!(
                        "a computed key of the type `{key_text}` in a pattern of a value of the type `{value_text}`"
                    ),
                ));
            }
        };
        if indexing == Indexing::ByElement {
            self.refuse_member_key_in_pattern(at, key, key_type, held)?;
        }
        let may_miss = defaulted && !ty.holds_undefined();
        // (`in` of a primitive throws: an element by a key with a default of
        // a value that may be a primitive, a string or one an object type
        // holds (D-234), is tested as its values read it, D-390.)
        // (A `Uint8Array`'s element too: its `in` is row `in-typed-array`,
        // and `at` finds its element as JavaScript does.)
        if may_miss && (string || matches!(held.ty.peel(), Type::Uint8Array)) {
            return self.guarded_read_by_index(at, held, key, key_type, None, checked);
        }
        if may_miss {
            let values = self.values_of(held.checked);
            if values.iter().any(|(_, tag)| *tag != Tag::Object) {
                let Some(groups) = self
                    .element_groups_of(at, values)?
                    .filter(|groups| !groups.is_empty())
                else {
                    return Err(self.refuse_default_by_key(at, key_type, held));
                };
                return self.guarded_read_by_index(at, held, key, key_type, Some(groups), checked);
            }
        }
        let levels = if may_miss { 3 } else { 2 };
        let (receiver, index) = self.below(at, levels, |lowerer| {
            let receiver = lowerer.read_element_holder(at, held)?;
            let index = lowerer.computed_index(at, key, indexing)?;
            Ok((receiver, index))
        })?;
        let access = TypedExprKind::IndexAccess { receiver, index };
        if !may_miss {
            return Ok(Read {
                kind: access,
                ty,
                checked,
            });
        }
        self.guarded_by_in(
            at,
            held,
            &mut |lowerer| lowerer.key_name(at, key),
            access,
            (ty, checked),
        )
    }

    /// The read of `held` whose element a computed key of the pattern reads,
    /// at the current level: viewed as what reads it by name where its type
    /// alone does not (`keyed`'s `reads_objects_by_name`, I-613).
    fn read_element_holder(&mut self, at: Node, held: &Held) -> Step<ExprId> {
        // (An array's intersection with a mapped type, `Partial<T> &
        // string[]`, reads its element by the key's name as it is.)
        if !super::keyed::reads_objects_by_name(&held.ty) {
            return self.read_pattern_value(at, held);
        }
        let viewed = self.refinement(at, held.ty.clone(), Type::any_object())?;
        let value = self.below(at, 1, |lowerer| lowerer.read_pattern_value(at, held))?;
        let span = self.span(at)?;
        self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: viewed.clone(),
                check: None,
            },
            span,
            viewed,
        )
    }

    /// The read of the property the held key `key` names of `held`, viewed
    /// as `view` (`keyed`'s `named_view_of`), for the computed key `at`, of
    /// TypeScript's type `ty` (`checked`), its parts below the current
    /// level: only where the value has the property, of a `defaulted` one.
    fn named_element_read(
        &mut self,
        at: Node,
        held: &Held,
        key: PatternKey<'_>,
        view: TypeId,
        (ty, checked): (Type, TypeId),
        defaulted: bool,
    ) -> Step<Read> {
        let viewed = Held {
            ty: self.lower_type_at(view, at)?,
            checked: view,
            ..held.clone()
        };
        let may_miss = defaulted && !ty.holds_undefined();
        let levels = if may_miss { 3 } else { 2 };
        let (receiver, index) = self.below(at, levels, |lowerer| {
            let receiver = lowerer.read_pattern_value(at, &viewed)?;
            Ok((receiver, lowerer.key_name(at, key)?))
        })?;
        let kind = TypedExprKind::IndexAccess { receiver, index };
        if !may_miss {
            return Ok(Read { kind, ty, checked });
        }
        self.guarded_by_in(
            at,
            held,
            &mut |lowerer| lowerer.key_name(at, key),
            kind,
            (ty, checked),
        )
    }

    /// The read of the element the held key `key` names of `held`, whose
    /// values read elements in the ways of `groups`, for the computed key
    /// `at`: `dispatch`'s chain over the held value, each branch reading
    /// its view by the key as its group reads (of the checker's type of
    /// the element at the group's values, `keyed`), of TypeScript's type
    /// `ty` (`checked`).
    fn computed_read_by_value(
        &mut self,
        at: Node,
        held: &Held,
        key: PatternKey<'_>,
        key_type: TypeId,
        groups: Vec<Group<'l>>,
        (ty, checked): (Type, TypeId),
    ) -> Step<Read> {
        if groups
            .iter()
            .any(|group| matches!(group.reading, Reading::Indexed(Indexing::ByElement)))
        {
            self.refuse_member_key_in_pattern(at, key, key_type, held)?;
        }
        let site = Site {
            node: at,
            left: at,
            arguments: Vec::new(),
            used: Use::Read,
            ty,
            callee: None,
            held: Some((held.clone(), None)),
            optional: false,
        };
        let (kind, ty) = self.below(at, 1, |lowerer| {
            lowerer.dispatch(&site, &groups, &mut |lowerer, group, viewed| {
                if matches!(group.reading, Reading::Unreached) {
                    return lowerer.unreached_read(at);
                }
                if matches!(group.reading, Reading::Absent) {
                    return Ok((TypedExprKind::Undefined, Type::Undefined));
                }
                // A defence: a read's branch has its view, and an element's
                // group reads by the key.
                let (Some(receiver), Reading::Indexed(indexing)) = (viewed, group.reading) else {
                    return Err(lowerer.refuse_kind(at));
                };
                let index =
                    lowerer.below(at, 1, |lowerer| lowerer.computed_index(at, key, indexing))?;
                let group_ty = lowerer.element_group_type(group);
                let element_ty = lowerer.indexed_type(at, group_ty, key_type)?;
                Ok((TypedExprKind::IndexAccess { receiver, index }, element_ty))
            })
        })?;
        Ok(Read { kind, ty, checked })
    }

    /// Whether a group of `groups` reads the element the key of the type
    /// `key_type` names by index at a type with no `undefined`, which a
    /// missing element would not be of: beside a value whose element's type
    /// holds it (`string | { [n: number]: unknown }`), the read's own type
    /// does not tell.
    fn may_miss_an_element(&mut self, groups: &[Group<'l>], key_type: TypeId) -> bool {
        groups.iter().any(|group| {
            matches!(group.reading, Reading::Indexed(Indexing::ByElement)) && {
                let values = self.element_group_type(group);
                let flags = AccessFlags::EXPRESSION_POSITION | AccessFlags::ALLOW_MISSING;
                self.indexed_checker_type(values, key_type, flags)
                    .is_some_and(|element| !self.admits_undefined(element))
            }
        })
    }

    /// The defaulted element the key `key` (of the type `key_type`) names
    /// of `held`, whose read TypeScript types `checked` (no `undefined`),
    /// for the key `at`, read where it is present and else `undefined`,
    /// as JavaScript reads it, its parts below the current level (D-390):
    /// of a string (`groups` `None`), or in each branch of `dispatch`'s
    /// chain over the values' `groups`: of a value read by index (a
    /// string, an array, a tuple), the element at an array index, `at` of
    /// it ([`Self::element_at`]); of objects, `ToString(k) in #p ? v[…] :
    /// undefined`, the test of the held value, an object there.
    fn guarded_read_by_index(
        &mut self,
        at: Node,
        held: &Held,
        key: PatternKey<'_>,
        key_type: TypeId,
        groups: Option<Vec<Group<'l>>>,
        checked: TypeId,
    ) -> Step<Read> {
        let undefined = self.checker.undefined_type;
        let checked = self.checker.get_union_type(&[checked, undefined]);
        let ty = self.lower_type_at(checked, at)?;
        let Some(groups) = groups else {
            // (The read's node is a level below, its parts below it.)
            let kind = self.below(at, 1, |lowerer| {
                let mut receiver = |lowerer: &mut Self| lowerer.read_pattern_value(at, held);
                lowerer.element_at(at, &held.ty, &mut receiver, key, ty.clone())
            })?;
            return Ok(Read { kind, ty, checked });
        };
        let site = Site {
            node: at,
            left: at,
            arguments: Vec::new(),
            used: Use::Read,
            ty: ty.clone(),
            callee: None,
            held: Some((held.clone(), None)),
            optional: false,
        };
        let (kind, ty) = self.below(at, 1, |lowerer| {
            lowerer.dispatch(&site, &groups, &mut |lowerer, group, viewed| {
                if matches!(group.reading, Reading::Unreached) {
                    return lowerer.unreached_read(at);
                }
                if matches!(group.reading, Reading::Absent) {
                    return Ok((TypedExprKind::Undefined, Type::Undefined));
                }
                // A defence: a read's branch has its view, and an element's
                // group reads by the key.
                let (Some(viewed), Reading::Indexed(indexing)) = (viewed, group.reading) else {
                    return Err(lowerer.refuse_kind(at));
                };
                let group_ty = lowerer.element_group_type(group);
                let element = lowerer.checker.get_indexed_access_type_or_undefined(
                    group_ty,
                    key_type,
                    AccessFlags::EXPRESSION_POSITION | AccessFlags::ALLOW_MISSING,
                    Node::NIL,
                    None,
                );
                if element.is_nil() {
                    return Err(lowerer.refuse_kind(at));
                }
                let element = lowerer.checker.get_union_type(&[element, undefined]);
                let element_ty = lowerer.lower_type_at(element, at)?;
                // (The view sits a level deeper than the branch's own read
                // would put it: under the test's `Ternary`.)
                lowerer.sink(at, 2, 1)?;
                let kind = match indexing {
                    Indexing::ByElement => {
                        let viewed_ty = lowerer.expression_type(viewed)?;
                        let mut once = Some(viewed);
                        let mut receiver =
                            |lowerer: &mut Self| once.take().ok_or_else(|| lowerer.refuse_kind(at));
                        lowerer.element_at(
                            at,
                            &viewed_ty,
                            &mut receiver,
                            key,
                            element_ty.clone(),
                        )?
                    }
                    Indexing::ByName => {
                        let index = lowerer
                            .below(at, 1, |lowerer| lowerer.computed_index(at, key, indexing))?;
                        let access = TypedExprKind::IndexAccess {
                            receiver: viewed,
                            index,
                        };
                        lowerer
                            .guarded_by_in(
                                at,
                                held,
                                &mut |lowerer| lowerer.key_name(at, key),
                                access,
                                (element_ty.clone(), element),
                            )?
                            .kind
                    }
                };
                Ok((kind, element_ty))
            })
        })?;
        Ok(Read { kind, ty, checked })
    }

    /// The element the key `key` names of a value read by index (a string,
    /// an array, a tuple) of the contract type `value_ty`, whose read
    /// `receiver` pushes a level below the current one, unpushed, of the
    /// type `ty` (with `undefined`): JavaScript finds an element only at an
    /// array index below the length, which `at(i)` reads there and is
    /// `undefined` past the end: a numeric name of an array index, `v.at(n)`;
    /// any other numeric name, no element; a held key, `Number.isInteger(i)
    /// && 0 <= i ? v.at(i) : undefined` (`at` counts a negative index from
    /// the end, and truncates a fraction).
    fn element_at(
        &mut self,
        at: Node,
        value_ty: &Type,
        receiver: &mut dyn FnMut(&mut Self) -> Step<ExprId>,
        key: PatternKey<'_>,
        ty: Type,
    ) -> Step<TypedExprKind> {
        let span = self.span(at)?;
        let owner = if value_ty.is_string_shaped() {
            "String"
        } else if matches!(value_ty.peel(), Type::Uint8Array) {
            "Uint8Array"
        } else {
            "Array"
        };
        let method = self.prelude_method(at, owner, "at", "a pattern's defaulted read by index")?;
        if let PatternKey::Numeric(name, number) = key {
            if crate::element_keys::array_index(name).is_none() {
                return Ok(TypedExprKind::Undefined);
            }
            let (receiver, index) = self.below(at, 1, |lowerer| {
                let receiver = receiver(lowerer)?;
                let index = lowerer.push_expr(TypedExprKind::Number(number), span, Type::Number)?;
                Ok((receiver, index))
            })?;
            return self.call_at(at, &method, receiver, index, ty);
        }
        let cond = self.below(at, 1, |lowerer| {
            let (integer, non_negative) = lowerer.below(at, 1, |lowerer| {
                let integer = lowerer.is_integer_call(at, key)?;
                let integer = lowerer.push_expr(integer, span, Type::Boolean)?;
                let (zero, index) = lowerer.below(at, 1, |lowerer| {
                    let zero = lowerer.push_expr(TypedExprKind::Number(0.0), span, Type::Number)?;
                    let index = lowerer.computed_index(at, key, Indexing::ByElement)?;
                    Ok((zero, index))
                })?;
                let non_negative = lowerer.push_expr(
                    TypedExprKind::Binary {
                        op: BinOp::Le,
                        lhs: zero,
                        rhs: index,
                    },
                    span,
                    Type::Boolean,
                )?;
                Ok((integer, non_negative))
            })?;
            lowerer.push_expr(
                TypedExprKind::Binary {
                    op: BinOp::And,
                    lhs: integer,
                    rhs: non_negative,
                },
                span,
                Type::Boolean,
            )
        })?;
        let (then_, else_) = self.below(at, 1, |lowerer| {
            let (receiver, index) = lowerer.below(at, 1, |lowerer| {
                let receiver = receiver(lowerer)?;
                let index = lowerer.computed_index(at, key, Indexing::ByElement)?;
                Ok((receiver, index))
            })?;
            let call = lowerer.call_at(at, &method, receiver, index, ty.clone())?;
            let then_ = lowerer.push_expr(call, span, ty.clone())?;
            let else_ = lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
            Ok((then_, else_))
        })?;
        Ok(TypedExprKind::Ternary { cond, then_, else_ })
    }

    /// `receiver.at(index)` of the prelude's `method`, unpushed, of the
    /// type `ty`.
    fn call_at(
        &mut self,
        at: Node,
        method: &super::calls::Method<'l>,
        receiver: ExprId,
        index: ExprId,
        ty: Type,
    ) -> Step<TypedExprKind> {
        let facts = self.parameter_facts(&method.sig.params);
        self.method_call(
            at,
            method,
            None,
            receiver,
            vec![index],
            &facts,
            (Vec::new(), ty),
        )
    }

    /// `Number.isInteger(i)` of the key `key`'s index, unpushed, its parts
    /// a level below the current one: the prelude's `NumberConstructor`'s,
    /// called on the global scope's `Number`.
    fn is_integer_call(&mut self, at: Node, key: PatternKey<'_>) -> Step<TypedExprKind> {
        let span = self.span(at)?;
        let method = self.prelude_method(
            at,
            "NumberConstructor",
            "isInteger",
            "a pattern's defaulted read by index",
        )?;
        let Some(number) = self.library.prelude_value("Number") else {
            return Err(self.refuse_syntax(
                at,
                "a pattern's defaulted read by index with no `Number` in the global scope",
            ));
        };
        let submilli_front_end::ValueKind::Const { ty: number_ty, .. } = &number.kind else {
            return Err(self.refuse_kind(at));
        };
        let (receiver, index) = self.below(at, 1, |lowerer| {
            let receiver = lowerer.push_expr(
                TypedExprKind::GlobalRef {
                    mangled: number.mangled_name.clone(),
                    name: Ident {
                        name: "Number".into(),
                        span,
                    },
                },
                span,
                number_ty.clone(),
            )?;
            let index = lowerer.computed_index(at, key, Indexing::ByElement)?;
            Ok((receiver, index))
        })?;
        self.externals.values.insert(number.mangled_name.clone());
        let facts = self.parameter_facts(&method.sig.params);
        self.method_call(
            at,
            &method,
            None,
            receiver,
            vec![index],
            &facts,
            (Vec::new(), Type::Boolean),
        )
    }

    /// The STC0025 error of a default of the element a key of the type
    /// `key_type` reads of `held` at `at`, where no group of its values
    /// reads elements in a way the lowering knows (a defence: a value that
    /// may be a primitive reads them through `keyed`'s groups, D-390).
    fn refuse_default_by_key(
        &mut self,
        at: Node,
        key_type: TypeId,
        held: &Held,
    ) -> super::script::Stop {
        let (key_text, value_text) = (self.type_text(key_type), self.type_text(held.checked));
        self.refuse(
            at,
            &format!(
                "a default of an element read by a key of the type `{key_text}` in a pattern of a value of the type `{value_text}`"
            ),
        )
    }

    /// The read by the key `key` (of the checker's type `key_type`) whose
    /// values may name a member, not only an element, of a value read by
    /// index (`"length" | "0"`, `"length" | number` of a `string[]`;
    /// INT-061, D-391): JavaScript reads the property of the key's name,
    /// so the key's value picks the read (`patterns`' `literal_chain`),
    /// as `xs[k]` reads it (`keyed`, D-270): each literal that names a
    /// member, the read of a key written so ([`Self::named_read`], at the
    /// element `at` names); the values that name elements, the element
    /// read by the key of their type ([`Self::keyed_element_read`]).
    /// `None` where the key names elements only, or the value reads none
    /// by index, but for a union with a type parameter that holds no element
    /// by index, whose numbers are members' names (I-3147).
    fn member_key_read(
        &mut self,
        at: Node,
        held: &Held,
        key: PatternKey<'_>,
        key_type: TypeId,
        defaulted: bool,
    ) -> Step<Option<Read>> {
        let PatternKey::Held(held_key, _) = key else {
            return Ok(None);
        };
        // (Numbers alone name members too of a union with a type parameter that
        // holds no element by index, `m[k]` of `k: 0 | 1`, I-3147.)
        let elements_only = self.key_type_names_elements_only(key_type);
        if elements_only && !self.is_type_parameter_union(held.checked) {
            return Ok(None);
        }
        let by_index =
            super::patterns::is_read_by_element(&held.ty) || held.ty.is_string_shaped() || {
                let values = self.values_of(held.checked);
                self.element_groups_of(at, values)?.is_some_and(|groups| {
                    groups
                        .iter()
                        .any(|group| matches!(group.reading, Reading::Indexed(Indexing::ByElement)))
                })
            };
        if elements_only && by_index {
            return Ok(None);
        }
        // A class's instance (or a union of them), whose members a key of
        // several names names (`class_keys`), read by the chain of their
        // names too.
        let class_instance =
            is_class_instance(&held.ty) || self.holds_class_this_type(held.checked);
        if !by_index && !class_instance && !self.is_type_parameter_union(held.checked) {
            return Ok(None);
        }
        // The key's values: the literals that name a member, and the rest
        // (a type parameter's by its constraint, as `xs[k]` reads them).
        let key_type = if self
            .checker
            .ty(key_type)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            let constraint = self.checker.get_base_constraint_of_type(key_type);
            if constraint.is_nil() {
                return Ok(None);
            }
            constraint
        } else {
            key_type
        };
        let members: Vec<TypeId> = match &self.checker.ty(key_type).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![key_type],
        };
        let literal = TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL;
        // (A number of a class's instance, which holds no element by
        // index, names its member, `[0]`: by its name.)
        let (naming, elements): (Vec<TypeId>, Vec<TypeId>) =
            members.into_iter().partition(|member| {
                self.checker.ty(*member).flags.intersects(literal)
                    && (!by_index || !self.names_element(*member))
            });
        // (A defence: a key that may name a member has a literal that does.)
        // A class's instance holds no elements by index: a key of a number
        // is its route's to refuse.
        if naming.is_empty() || (!by_index && !elements.is_empty()) {
            return Ok(None);
        }
        let flags = if defaulted {
            AccessFlags::EXPRESSION_POSITION | AccessFlags::ALLOW_MISSING
        } else {
            AccessFlags::EXPRESSION_POSITION
        };
        let checked = self.checker.get_indexed_access_type_or_undefined(
            held.checked,
            key_type,
            flags,
            at,
            None,
        );
        if checked.is_nil() {
            return Err(self.refuse_kind(at));
        }
        // (A defaulted branch reads `undefined` where it finds nothing.)
        let checked = if defaulted {
            let undefined = self.checker.undefined_type;
            self.checker.get_union_type(&[checked, undefined])
        } else {
            checked
        };
        let ty = self.lower_type_at(checked, at)?;
        let element = at.parent(self.ast);
        // Only the literals that name a member are tested, one by one (the
        // chain as tall as the member names); the rest is the element read
        // by the key of the elements' type, or, of no element, the last
        // member's read.
        let naming_type = self.checker.get_union_type(&naming);
        let literals = self.key_literals(naming_type);
        let kind = if elements.is_empty() {
            let Some((last, tested)) = literals.split_last() else {
                return Err(self.refuse_kind(at));
            };
            self.literal_chain(at, held_key, tested, &ty, &mut |lowerer, name| {
                lowerer.named_read(element, held, name.unwrap_or(&last.name), defaulted)
            })?
        } else {
            let elements_type = self.checker.get_union_type(&elements);
            self.literal_chain(
                at,
                held_key,
                &literals,
                &ty,
                &mut |lowerer, name| match name {
                    Some(name) => lowerer.named_read(element, held, name, defaulted),
                    None => lowerer.keyed_element_read(at, held, key, elements_type, defaulted),
                },
            )?
        };
        Ok(Some(Read { kind, ty, checked }))
    }

    /// Refuses the key `key` of an element read by index whose values may
    /// name a member, not only an element (`"length" | "0"`: JavaScript
    /// reads the member by its name), as the element access decides it
    /// (`keyed`'s `key_names_elements_only`, I-167, I-185): a key of a
    /// member's literal reads by its value ([`Self::member_key_read`],
    /// D-391), so this is a defence: TypeScript rejects a key of no
    /// literal that may name a member of an array or a string (TS7015).
    fn refuse_member_key_in_pattern(
        &mut self,
        at: Node,
        key: PatternKey<'_>,
        key_type: TypeId,
        held: &Held,
    ) -> Step<()> {
        if matches!(key, PatternKey::Numeric(..)) || self.key_type_names_elements_only(key_type) {
            return Ok(());
        }
        let (key_text, value_text) = (self.type_text(key_type), self.type_text(held.checked));
        Err(self.refuse(
            at,
            &format!(
                "a computed key of the type `{key_text}` that may name a member of a value of the type `{value_text}` in a pattern"
            ),
        ))
    }

    /// Whether every value of the key type `key_type` is a string or a
    /// number literal (a union's members each), which TypeScript reads by
    /// its property.
    pub(super) fn is_literal_key_type(&self, key_type: TypeId) -> bool {
        let literal = TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL;
        let data = self.checker.ty(key_type);
        if data.flags.intersects(literal) {
            return true;
        }
        data.flags.intersects(TypeFlags::UNION)
            && data
                .types()
                .iter()
                .all(|member| self.checker.ty(*member).flags.intersects(literal))
    }

    /// The index the key `key` gives an element access at the current
    /// level, as a value of `indexing` reads it: by index, a number as it
    /// is and a string by the number whose canonical name it is (`keyed`);
    /// by name, the key's name ([`Self::key_name`]).
    fn computed_index(
        &mut self,
        at: Node,
        key: PatternKey<'_>,
        indexing: Indexing,
    ) -> Step<ExprId> {
        match (indexing, key) {
            (Indexing::ByName, _) => self.key_name(at, key),
            (Indexing::ByElement, PatternKey::Numeric(_, number)) => {
                let span = self.span(at)?;
                self.push_expr(TypedExprKind::Number(number), span, Type::Number)
            }
            (Indexing::ByElement, PatternKey::Held(held, _)) if is_number_key(&held.ty) => {
                self.read_pattern_value(at, held)
            }
            (Indexing::ByElement, PatternKey::Held(held, _)) => self.pattern_key_index(at, held),
        }
    }

    /// The key `key` as the name of the property it names, at the current
    /// level: a string as it is, a number by JavaScript's ToString, which
    /// is its ToPropertyKey (its read a level below); a numeric name as
    /// written.
    fn key_name(&mut self, at: Node, key: PatternKey<'_>) -> Step<ExprId> {
        let span = self.span(at)?;
        let held = match key {
            PatternKey::Numeric(name, _) => {
                return self.push_expr(TypedExprKind::String(name.to_string()), span, Type::String);
            }
            PatternKey::Held(held, _) => held,
        };
        if is_string_key(&held.ty) {
            return self.read_pattern_value(at, held);
        }
        let read = self.below(at, 1, |lowerer| lowerer.read_pattern_value(at, held))?;
        self.push_expr(
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::ToString,
                args: vec![read],
            },
            span,
            Type::String,
        )
    }

    /// The name the held key `key` has at run time, at the current level
    /// (a string as it is, a number by `ToString`).
    pub(super) fn held_key_name(&mut self, at: Node, key: &Held) -> Step<ExprId> {
        self.key_name(at, PatternKey::Held(key, Node::NIL))
    }

    /// The read of the property `name` of `held` at `at` that is not the
    /// one plain read of it (`patterns`' `property_read`), its parts below
    /// the current level, of the values' `groups` (`None`: a value reads
    /// it in no way the lowering knows), refused as its plain read is
    /// where its value is kept or no way is known (see the module
    /// documentation).
    pub(super) fn decided_read(
        &mut self,
        at: Node,
        held: &Held,
        ident: Ident,
        groups: Option<Vec<Group<'l>>>,
        defaulted: bool,
    ) -> Step<Read> {
        let name = ident.name.clone();
        if matches!(held.ty.peel(), Type::Never) && self.takes_apart_nothing(at) {
            let never = self.checker.never_type;
            let message = "no element of an empty array has a member".to_string();
            let (kind, ty) = self.below(at, 1, |lowerer| {
                lowerer.thrown_value(at, message, Type::Never)
            })?;
            return Ok(Read {
                kind,
                ty,
                checked: never,
            });
        }
        let miss = if defaulted {
            self.literal_miss(held, &name)
        } else {
            LiteralMiss::Present
        };
        if matches!(miss, LiteralMiss::Inherited | LiteralMiss::Spread) {
            return Err(self.refuse_literal_miss(at, held, &name, miss));
        }
        if miss == LiteralMiss::Missing {
            let undefined = self.checker.undefined_type;
            return Ok(Read {
                kind: TypedExprKind::Undefined,
                ty: Type::Undefined,
                checked: undefined,
            });
        }
        // A numeric name of a value read by index (an array's, a tuple's, a
        // string's, a union's or a bound's with them) is read as the
        // element access by its number reads it (`keyed`), not as a
        // property of an index signature.
        // (A class's instance holds no element: a numeric name is its
        // member's, `[0]`; beside other values, `A | number[]`, each
        // group reads it as the plain read does, the class's member and
        // the array's element by index, `dispatch`' `Reading::Element`,
        // I-479. So does the value of a type parameter whose bound is the
        // class's instance, `T | number[]`, which the groups tell, I-512.)
        let read_by_class =
            |groups: &Vec<Group<'l>>| groups.iter().any(|group| group.class().is_some());
        if crate::prelude::is_numeric_literal_name(&name)
            && !self.reads_by_name(&held.ty)
            && !holds_class_instance(&held.ty)
            && !groups.as_ref().is_some_and(read_by_class)
        {
            return self.numeric_read(at, held, &name, defaulted);
        }
        let Some(groups) = groups else {
            if defaulted && let Some(read) = self.unknown_property_read(at, held, &ident)? {
                return Ok(read);
            }
            return Err(self.refuse_unread(at, held, &name));
        };
        let groups = self.methods_by_name(groups, &name);
        // (A class's method too, of a union of instances: `const { has } = m`
        // of a `Map<K, V> | Set<K>`; and one of a `this` that `in` narrowed,
        // `this & Record<"k", unknown>`, as `this.m` of it is, but not one
        // that no value reaches.)
        let of_this = self.holds_class_this(held.checked)
            && !self.holds_unreached_class_this(held.checked)
            && self.is_method_of_class(held.checked, &name);
        if of_this
            || groups.iter().any(|group| match group.reading {
                Reading::Method(_) => true,
                Reading::Class(member) => {
                    matches!(member.kind, super::classes::ClassMemberKind::Method(..))
                }
                _ => false,
            })
        {
            return Err(self.refuse_kept_method(at, held, &name));
        }
        // A defaulted read through an index signature (no property
        // declares it) of a group of objects may find nothing, which only
        // `in` tests, and `in` of a primitive throws: the test is inside
        // the objects' branch, `"k" in #p ? v.k : undefined`, of the held
        // value, an object there (D-390).
        let checked = self.element_type_of(at, held, &name, defaulted)?;
        let ty = self.lower_type_at(checked, at)?;
        // A string's group reads the element of a numeric name, which may
        // be past its end: `at` of it (`element_at`), as JavaScript finds
        // no element there.
        let guarded = defaulted
            && !ty.holds_undefined()
            && (self.reads_through_index(&groups, &name)
                || groups
                    .iter()
                    .any(|group| matches!(group.reading, Reading::Element { .. })));
        let (checked, ty) = if guarded {
            let undefined = self.checker.undefined_type;
            let checked = self.checker.get_union_type(&[checked, undefined]);
            (checked, self.lower_type_at(checked, at)?)
        } else {
            (checked, ty)
        };
        // (One group's getter, whose read is the dispatch's value, of its
        // declared type where the checker's is generic, as the plain read
        // is: `members`' `declared_where_generic`, I-503.)
        let ty = match groups.as_slice() {
            [
                Group {
                    reading: Reading::Interface(found) | Reading::Part { member: found, .. },
                    ..
                },
            ] => super::members::declared_where_generic(found.owner, &name, ty),
            _ => ty,
        };
        let site = Site {
            node: at,
            left: at,
            arguments: Vec::new(),
            used: Use::Read,
            ty,
            callee: None,
            held: Some((held.clone(), Some(name.clone()))),
            optional: false,
        };
        let mut branch = |lowerer: &mut Self, group: &Group<'l>, receiver: Option<ExprId>| {
            if guarded
                && let (Reading::Element { index: number, .. }, Some(viewed)) =
                    (group.reading, receiver)
            {
                let member = lowerer.group_member_checker_type(at, &group.types, &name)?;
                let undefined = lowerer.checker.undefined_type;
                let member = lowerer.checker.get_union_type(&[member, undefined]);
                let element_ty = lowerer.lower_type_at(member, at)?;
                let viewed_ty = lowerer.expression_type(viewed)?;
                let mut once = Some(viewed);
                let mut view =
                    |lowerer: &mut Self| once.take().ok_or_else(|| lowerer.refuse_kind(at));
                let key = PatternKey::Numeric(&name, number);
                let kind =
                    lowerer.element_at(at, &viewed_ty, &mut view, key, element_ty.clone())?;
                // (A numeric name that is no array index names no
                // element: `undefined`, of its own type, I-479.)
                let ty = if matches!(kind, TypedExprKind::Undefined) {
                    Type::Undefined
                } else {
                    element_ty
                };
                return Ok((kind, ty));
            }
            let through_index =
                guarded && lowerer.reads_through_index(std::slice::from_ref(group), &name);
            if !through_index {
                return lowerer.member_branch(at, &ident, group, receiver);
            }
            // (The view sits a level deeper than the branch's own read
            // would put it: under the test's `Ternary`.)
            lowerer.sink(at, 2, 1)?;
            let (kind, branch_ty) = lowerer.member_branch(at, &ident, group, receiver)?;
            let member = lowerer.group_member_checker_type(at, &group.types, &name)?;
            let span = lowerer.span(at)?;
            let read = lowerer.guarded_by_in(
                at,
                held,
                &mut |lowerer| {
                    lowerer.push_expr(TypedExprKind::String(name.clone()), span, Type::String)
                },
                kind,
                (branch_ty, member),
            )?;
            Ok((read.kind, read.ty))
        };
        let (kind, ty) = self.below(at, 1, |lowerer| {
            lowerer.with_own_name(&name, |lowerer| {
                lowerer.dispatch(&site, &groups, &mut branch)
            })
        })?;
        Ok(Read { kind, ty, checked })
    }

    /// Whether the pattern of the element `at` is what a `for…of` over an
    /// array literal of no element (`for (const { a } of [])`) takes apart: it
    /// takes none, so TypeScript's `never` is no value that its flow lost.
    fn takes_apart_nothing(&self, at: Node) -> bool {
        let ast = self.ast;
        let mut head = at.parent(ast);
        while matches!(
            head.kind(ast),
            SyntaxKind::ObjectBindingPattern
                | SyntaxKind::ArrayBindingPattern
                | SyntaxKind::BindingElement
                | SyntaxKind::VariableDeclaration
                | SyntaxKind::VariableDeclarationList
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::BinaryExpression
                | SyntaxKind::ParenthesizedExpression
        ) {
            head = head.parent(ast);
        }
        if head.kind(ast) != SyntaxKind::ForOfStatement {
            return false;
        }
        let iterated = super::expressions::skip_parentheses(ast, head.expression(ast));
        iterated.kind(ast) == SyntaxKind::ArrayLiteralExpression
            && iterated.elements(ast).is_empty()
    }

    /// The read of the numeric name `name` of `held`, a value that reads
    /// elements by index somewhere (see [`Self::decided_read`]): one that
    /// is no array index reads no element of an array, a tuple or a
    /// string ([`Self::unindexed_read`]); any other, the element access by
    /// its number, `keyed`'s groups over the held value where its values
    /// read elements in more than one way or through a bound, a default
    /// there tested as each group reads it ([`Self::guarded_read_by_index`],
    /// D-390).
    fn numeric_read(&mut self, at: Node, held: &Held, name: &str, defaulted: bool) -> Step<Read> {
        let index = crate::element_keys::array_index(name);
        let plain = super::patterns::is_read_by_element(&held.ty) || held.ty.is_string_shaped();
        if plain && index.is_none() {
            return self.unindexed_read(at, held, name, defaulted);
        }
        let values = self.values_of(held.checked);
        let Some(mut groups) = self
            .element_groups_of(at, values)?
            .filter(|groups| !groups.is_empty())
        else {
            return Err(self.refuse_unread(at, held, name));
        };
        let by_index = groups
            .iter()
            .all(|group| matches!(group.reading, Reading::Indexed(Indexing::ByElement)));
        // No value of an array, a tuple or a string has the element of a
        // name that is no array index.
        if index.is_none() && by_index && defaulted {
            let undefined = self.checker.undefined_type;
            return Ok(Read {
                kind: TypedExprKind::Undefined,
                ty: Type::Undefined,
                checked: undefined,
            });
        }
        // An object literal of no such member beside the values read by
        // index (`const { 0: a } = t || {}`), which TypeScript normalizes:
        // `undefined` (`keyed`'s `read_absent_elements`, I-561).
        for group in &mut groups {
            if group.tag == Tag::Object
                && matches!(group.reading, Reading::Indexed(Indexing::ByName))
                && group
                    .types
                    .iter()
                    .all(|value| self.is_literal_absent_member(*value, name))
            {
                group.reading = Reading::Absent;
            }
        }
        let checked = self.element_type_of(at, held, name, defaulted)?;
        let ty = self.lower_type_at(checked, at)?;
        let key_type = self
            .checker
            .get_string_literal_type(&crate::sources::port_text(name));
        let number = submilli_tsc_core::jsnum::from_string(name).0;
        let key = PatternKey::Numeric(name, number);
        if defaulted && (!ty.holds_undefined() || self.may_miss_an_element(&groups, key_type)) {
            return self.guarded_read_by_index(at, held, key, key_type, Some(groups), checked);
        }
        self.computed_read_by_value(at, held, key, key_type, groups, (ty, checked))
    }

    /// TypeScript's type of the element `name` of `held`: the indexed
    /// access of the held value's type by the name's literal type
    /// (`getIndexedAccessType`, as `getBindingElementTypeFromParentType`
    /// and `checkObjectLiteralDestructuringPropertyAssignment` read it).
    fn element_type_of(
        &mut self,
        at: Node,
        held: &Held,
        name: &str,
        defaulted: bool,
    ) -> Step<TypeId> {
        self.checker.begin_query();
        let index = self
            .checker
            .get_string_literal_type(&crate::sources::port_text(name));
        let flags = if defaulted {
            AccessFlags::EXPRESSION_POSITION | AccessFlags::ALLOW_MISSING
        } else {
            AccessFlags::EXPRESSION_POSITION
        };
        // (Of the element's node, as TypeScript's access of a pattern's
        // name: a type parameter's value is read through its constraint,
        // not deferred as `T["a"]`.)
        let ast = self.ast;
        let access = if at.kind(ast) == SyntaxKind::BindingElement {
            at.property_name_or_name(ast)
        } else {
            at.name(ast)
        };
        let checked = self.checker.get_indexed_access_type_or_undefined(
            held.checked,
            index,
            flags,
            access,
            None,
        );
        // The pin's error where the value has no such property (TS2339).
        if checked.is_nil() {
            return Err(self.refuse_kind(at));
        }
        Ok(checked)
    }

    /// Whether a group of objects of `groups` reads `name` through an
    /// index signature: a value of it has no property of the name.
    fn reads_through_index(&mut self, groups: &[Group<'l>], name: &str) -> bool {
        groups
            .iter()
            .filter(|group| group.tag == Tag::Object)
            .flat_map(|group| group.types.clone())
            .any(|ty| {
                let apparent = self.checker.get_apparent_type_exported(ty);
                self.checker
                    .get_property_of_type_exported(apparent, &crate::sources::port_text(name))
                    .is_nil()
            })
    }

    /// The read of the defaulted property `ident` that the type of `held`, an
    /// object, does not have, for the element `at` of a parameter's nested
    /// pattern, which TypeScript accepts where the parameter's own default
    /// has no such property (`{ q: { u, t = 0 } } = { q: { u: 2 } }`, I-2786):
    /// JavaScript reads the property of the value all the same, so the value
    /// is read at the type of the name it binds, or finds nothing.
    ///
    /// A primitive, an array, a function or a byte array may be the value too
    /// (a `string` is of `{}`, an array of `{ length: number }`), which gives
    /// the members of its own ([`Self::hidden_member`]): its `length`, a
    /// number, is read where the name holds one; any other member throws a
    /// `TypeError`, as the object's property at another type does (row
    /// `default-lacks-property`, D-1848). A function that `Object.assign` gave
    /// a property has it.
    /// `None` for a value of another type than an object's.
    fn unknown_property_read(
        &mut self,
        at: Node,
        held: &Held,
        ident: &Ident,
    ) -> Step<Option<Read>> {
        let ast = self.ast;
        let Type::Object {
            fields,
            index: None,
            more_indexes,
        } = held.ty.peel()
        else {
            return Ok(None);
        };
        if at.kind(ast) != SyntaxKind::BindingElement || !more_indexes.is_empty() {
            return Ok(None);
        }
        // (A name's own type, its default's: the property has none. A
        // pattern there takes apart its default's, or a value of its type.)
        self.checker.begin_query();
        let element = if at.name(ast).kind(ast) == SyntaxKind::Identifier {
            let symbol = self.checker.get_symbol_of_declaration(at);
            self.checker.get_type_of_symbol(symbol)
        } else {
            let Some(default) = self.expression_facts(at.initializer(ast)) else {
                return Ok(None);
            };
            self.checker.get_widened_type(default.ty)
        };
        let undefined = self.checker.undefined_type;
        let checked = self.checker.get_union_type(&[element, undefined]);
        let ty = self.lower_type_at(checked, at)?;
        // (An error's type, TypeScript's TS2339 of an arrow function: the
        // error covers the read.)
        if !ty.holds_undefined() {
            return Ok(None);
        }
        let mut fields = fields.clone();
        fields.insert(
            ident.name.clone(),
            ObjectField {
                ty: ty.clone(),
                optional: true,
                readonly: false,
                method: false,
            },
        );
        let view = Type::Object {
            fields,
            index: None,
            more_indexes: Vec::new(),
        };
        self.externals.fields.insert(ident.name.clone());
        let kind = self.read_by_shape(at, held, &ident.name, &ty, |lowerer| {
            let span = lowerer.span(at)?;
            let value = lowerer.below(at, 2, |lowerer| lowerer.read_pattern_value(at, held))?;
            let receiver = lowerer.below(at, 1, |lowerer| {
                lowerer.push_expr(
                    TypedExprKind::Cast {
                        value,
                        target_ty: view.clone(),
                        check: None,
                    },
                    span,
                    view.clone(),
                )
            })?;
            Ok(TypedExprKind::FieldAccess {
                private_name: None,
                receiver,
                name: ident.clone(),
            })
        })?;
        Ok(Some(Read { kind, ty, checked }))
    }

    /// What a value of the shape `shape` gives the name `name`, which binds a
    /// value of the type `ty`.
    fn hidden_member(&mut self, shape: ValueShape, name: &str, ty: &Type) -> HiddenMember {
        if crate::prelude::is_numeric_literal_name(name) {
            return match crate::element_keys::array_index(name) {
                Some(index) if !matches!(shape, ValueShape::Function | ValueShape::Scalar) => {
                    HiddenMember::Element(index)
                }
                _ => HiddenMember::None,
            };
        }
        let types = match shape {
            ValueShape::Array => vec![self.checker.global_array_type],
            ValueShape::Bytes => self.byte_array_type().into_iter().collect(),
            ValueShape::Function => vec![self.checker.global_function_type],
            ValueShape::String => vec![self.checker.string_type],
            ValueShape::Scalar => vec![
                self.checker.number_type,
                self.checker.boolean_type,
                self.checker.bigint_type,
            ],
        };
        if name == "length" && shape != ValueShape::Scalar && holds_number(ty) {
            return HiddenMember::Length;
        }
        let key = crate::sources::port_text(name);
        let has_member = types.into_iter().any(|ty| {
            let apparent = self.checker.get_apparent_type_exported(ty);
            self.checker
                .get_property_of_type_exported(apparent, &key)
                .is_some()
        });
        let is_undeclared = UNDECLARED_MEMBERS
            .iter()
            .any(|(of, names)| *of == shape && names.contains(&name));
        if has_member || is_undeclared {
            HiddenMember::Mistyped
        } else {
            HiddenMember::None
        }
    }

    /// The value, at the current level, of the name `name` of `held`, which
    /// the tests around it proved of the shape `shape`
    /// ([`Self::hidden_member`]), its parts below.
    fn hidden_read(
        &mut self,
        at: Node,
        held: &Held,
        (shape, name): (ValueShape, &str),
        ty: &Type,
    ) -> Step<ExprId> {
        let span = self.span(at)?;
        let thrown = |lowerer: &mut Self| {
            let message = format!("the value's own `{name}` is not of the pattern's type");
            let (kind, ty) = lowerer.thrown_value(at, message, ty.clone())?;
            lowerer.push_expr(kind, span, ty)
        };
        match self.hidden_member(shape, name, ty) {
            HiddenMember::None => self.push_expr(TypedExprKind::Undefined, span, Type::Undefined),
            HiddenMember::Length => self.hidden_length(at, held, shape),
            HiddenMember::Mistyped => thrown(self),
            HiddenMember::Element(index) => {
                let (cond, then_, else_) = self.below(at, 1, |lowerer| {
                    let index = lowerer.below(at, 1, |lowerer| {
                        let index = TypedExprKind::Number(index);
                        lowerer.push_expr(index, span, Type::Number)
                    })?;
                    let length =
                        lowerer.below(at, 1, |lowerer| lowerer.hidden_length(at, held, shape))?;
                    let within = TypedExprKind::Binary {
                        op: BinOp::Lt,
                        lhs: index,
                        rhs: length,
                    };
                    let within = lowerer.push_expr(within, span, Type::Boolean)?;
                    let then_ = thrown(lowerer)?;
                    let else_ =
                        lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
                    Ok((within, then_, else_))
                })?;
                let read = TypedExprKind::Ternary { cond, then_, else_ };
                self.push_expr(read, span, ty.clone())
            }
        }
    }

    /// The `length` of `held`, which the tests around it proved of the shape
    /// `shape`, at the current level: read as the shape's own type reads it,
    /// off the value viewed at that type, a level below.
    fn hidden_length(&mut self, at: Node, held: &Held, shape: ValueShape) -> Step<ExprId> {
        let span = self.span(at)?;
        let (of, view) = match shape {
            ValueShape::Array => (
                Some(self.checker.global_array_type),
                Some(Type::Array(Box::new(Type::Unknown))),
            ),
            ValueShape::Bytes => (self.byte_array_type(), Some(Type::Uint8Array)),
            ValueShape::String => (Some(self.checker.string_type), Some(Type::String)),
            // (As it is: a view as a function type holds the arity.)
            ValueShape::Function => (Some(self.checker.global_function_type), None),
            ValueShape::Scalar => (None, None),
        };
        let Some(of) = of else {
            return Err(self.refuse_kind(at));
        };
        let apparent = self.checker.get_apparent_type_exported(of);
        let length = self
            .checker
            .get_property_of_type_exported(apparent, "length");
        // A defence: the prelude declares each one's `length`.
        let Some(owner) = self.interface_member(length).map(|member| member.owner) else {
            return Err(self.refuse_kind(at));
        };
        let receiver = self.below(at, 1, |lowerer| {
            let Some(view) = view else {
                return lowerer.read_pattern_value(at, held);
            };
            let value = lowerer.below(at, 1, |lowerer| lowerer.read_pattern_value(at, held))?;
            let cast = TypedExprKind::Cast {
                value,
                target_ty: view.clone(),
                check: None,
            };
            let cast = lowerer.push_expr(cast, span, view)?;
            lowerer.externals.kind_views.insert(cast);
            Ok(cast)
        })?;
        let name = Ident {
            name: "length".to_string(),
            span,
        };
        let Some(read) = self.interface_property_of(receiver, owner, name) else {
            return Err(self.refuse_kind(at));
        };
        self.push_expr(read, span, Type::Number)
    }

    /// What `read` gives of the object `held`, no array of either kind, of the
    /// type `ty`, pushed at the current level. Where `name` is one that an
    /// object of a kind has in JavaScript and not in the prelude
    /// ([`UNDECLARED_OBJECT_MEMBERS`]), `"<name>" in v ? <read> : <v is of the
    /// kind> ? <throw> : undefined`: the default would be wrong in silence
    /// (D-1848).
    fn read_of_plain_object(
        &mut self,
        at: Node,
        held: &Held,
        name: &str,
        ty: &Type,
        read: &impl Fn(&mut Self) -> Step<TypedExprKind>,
    ) -> Step<ExprId> {
        let span = self.span(at)?;
        let shape = UNDECLARED_OBJECT_MEMBERS
            .iter()
            .find(|(_, names)| names.contains(&name))
            .map(|(shape, _)| *shape);
        let Some(shape) = shape else {
            let read = read(self)?;
            return self.push_expr(read, span, ty.clone());
        };
        let of_kind = self.below(at, 1, |lowerer| {
            let cond = lowerer.below(at, 1, |lowerer| lowerer.is_of_shape(at, held, shape))?;
            let (then_, else_) = lowerer.below(at, 1, |lowerer| {
                let message = format!("the value's own `{name}` is not of the pattern's type");
                let (kind, thrown) = lowerer.thrown_value(at, message, ty.clone())?;
                let then_ = lowerer.push_expr(kind, span, thrown)?;
                let else_ = lowerer.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
                Ok((then_, else_))
            })?;
            let of_kind = TypedExprKind::Ternary { cond, then_, else_ };
            lowerer.push_expr(of_kind, span, ty.clone())
        })?;
        let (cond, then_) = self.below(at, 1, |lowerer| {
            let cond = lowerer.value_has_name(at, held, name)?;
            let read = read(lowerer)?;
            Ok((cond, lowerer.push_expr(read, span, ty.clone())?))
        })?;
        let read = TypedExprKind::Ternary {
            cond,
            then_,
            else_: of_kind,
        };
        self.push_expr(read, span, ty.clone())
    }

    /// Whether the object `held` is of the shape `shape`, at the current level.
    fn is_of_shape(&mut self, at: Node, held: &Held, shape: ObjectShape) -> Step<ExprId> {
        let class = match shape {
            ObjectShape::Error => "Error",
            ObjectShape::RegExp => "RegExp",
            ObjectShape::Iterator => return self.value_has_name(at, held, "next"),
        };
        let span = self.span(at)?;
        let symbol = self.checker.get_global_symbol(
            class,
            crate::prelude::SymbolFlags::CLASS | crate::prelude::SymbolFlags::INTERFACE,
            None,
        );
        if symbol.is_nil() {
            return Err(self.refuse_kind(at));
        }
        let class = self.checker.get_declared_type_of_symbol(symbol);
        self.note_global_class_of(class);
        let class = self.lower_type_at(class, at)?.peel().clone();
        let value = self.below(at, 1, |lowerer| lowerer.read_pattern_value(at, held))?;
        self.push_expr(
            TypedExprKind::InstanceOf { value, class },
            span,
            Type::Boolean,
        )
    }

    /// `"<name>" in v` of the object `held`, at the current level.
    fn value_has_name(&mut self, at: Node, held: &Held, name: &str) -> Step<ExprId> {
        let span = self.span(at)?;
        let (lhs, rhs) = self.below(at, 1, |lowerer| {
            let key = TypedExprKind::String(name.to_string());
            let key = lowerer.push_expr(key, span, Type::String)?;
            Ok((key, lowerer.read_pattern_value(at, held)?))
        })?;
        let test = TypedExprKind::Binary {
            op: BinOp::In,
            lhs,
            rhs,
        };
        self.push_expr(test, span, Type::Boolean)
    }

    /// The property `name` of the value `held`, of the type `ty`: what `read`
    /// gives where it is an object but an array or a byte array, or a function
    /// with a property `name`; any other value's own member
    /// ([`Self::hidden_read`]): `typeof v === "object" ? Array.isArray(v) ?
    /// <its own> : v instanceof Uint8Array ? <its own> : <read> : typeof v ===
    /// "function" ? "<name>" in v ? <read> : <its own> : typeof v === "string"
    /// ? <its own> : <its own>`, unpushed, its parts below the current level,
    /// the read's node three. (A function's `length` is its own: `in` finds
    /// it.)
    fn read_by_shape(
        &mut self,
        at: Node,
        held: &Held,
        name: &str,
        ty: &Type,
        read: impl Fn(&mut Self) -> Step<TypedExprKind>,
    ) -> Step<TypedExprKind> {
        let span = self.span(at)?;
        let own = |lowerer: &mut Self, shape| lowerer.hidden_read(at, held, (shape, name), ty);
        let of_object = self.below(at, 3, |lowerer| {
            let value = lowerer.below(at, 1, |lowerer| lowerer.read_pattern_value(at, held))?;
            let test = TypedExprKind::InstanceOf {
                value,
                class: Type::Uint8Array,
            };
            let cond = lowerer.push_expr(test, span, Type::Boolean)?;
            let then_ = own(lowerer, ValueShape::Bytes)?;
            let else_ = lowerer.read_of_plain_object(at, held, name, ty, &read)?;
            Ok(TypedExprKind::Ternary { cond, then_, else_ })
        })?;
        let of_no_array = self.below(at, 2, |lowerer| {
            let (call, value) = lowerer.below(at, 1, |lowerer| {
                let call = lowerer.is_array_call(at, span)?;
                Ok((call, lowerer.read_pattern_value(at, held)?))
            })?;
            let cond = lowerer.push_expr(call.of(value, span), span, Type::Boolean)?;
            let then_ = own(lowerer, ValueShape::Array)?;
            let else_ = lowerer.push_expr(of_object, span, ty.clone())?;
            Ok(TypedExprKind::Ternary { cond, then_, else_ })
        })?;
        let hidden = self.hidden_member(ValueShape::Function, name, ty);
        let of_function = self.below(at, 3, |lowerer| {
            if hidden == HiddenMember::Length {
                return own(lowerer, ValueShape::Function);
            }
            let cond = lowerer.value_has_name(at, held, name)?;
            let read = read(lowerer)?;
            let then_ = lowerer.push_expr(read, span, ty.clone())?;
            let else_ = own(lowerer, ValueShape::Function)?;
            lowerer.push_expr(
                TypedExprKind::Ternary { cond, then_, else_ },
                span,
                ty.clone(),
            )
        })?;
        let is_kind = |lowerer: &mut Self, tag| {
            let value = lowerer.below(at, 1, |lowerer| lowerer.read_pattern_value(at, held))?;
            lowerer.push_expr(TypedExprKind::TypeofTag { value, tag }, span, Type::Boolean)
        };
        let of_primitive = self.below(at, 3, |lowerer| {
            let cond = is_kind(lowerer, TypeofTagKind::String)?;
            let then_ = own(lowerer, ValueShape::String)?;
            let else_ = own(lowerer, ValueShape::Scalar)?;
            lowerer.push_expr(
                TypedExprKind::Ternary { cond, then_, else_ },
                span,
                ty.clone(),
            )
        })?;
        let of_no_object = self.below(at, 2, |lowerer| {
            let cond = is_kind(lowerer, TypeofTagKind::Function)?;
            Ok(TypedExprKind::Ternary {
                cond,
                then_: of_function,
                else_: of_primitive,
            })
        })?;
        self.below(at, 1, |lowerer| {
            let cond = is_kind(lowerer, TypeofTagKind::Object)?;
            let then_ = lowerer.push_expr(of_no_array, span, ty.clone())?;
            let else_ = lowerer.push_expr(of_no_object, span, ty.clone())?;
            Ok(TypedExprKind::Ternary { cond, then_, else_ })
        })
    }

    /// How TypeScript reads the defaulted property `name` of `held`: as
    /// `undefined` where every value of the held type is of an object
    /// literal's type (the literal as written, which its widened type is
    /// not) that has no such property (`getPropertyTypeForIndexType` with
    /// `AllowMissing`), which the value has not either ([`LiteralMiss::Missing`])
    /// but where the literal spreads a value that may hold it, or the
    /// name is one every object inherits ([`LiteralMiss::Spread`],
    /// [`LiteralMiss::Inherited`]).
    fn literal_miss(&mut self, held: &Held, name: &str) -> LiteralMiss {
        crate::absent_member_rules::literal_miss(
            self.checker,
            self.ast,
            &mut self.spread_names,
            held.checked,
            name,
        )
    }

    /// The STC0025 error of a defaulted property `name` of the object
    /// literal `held` that TypeScript reads as `undefined` and JavaScript
    /// may find: an inherited member (row `literal-inherited-member`) or a
    /// spread's (row `literal-spread-member`), each `Proposed` (rule 4,
    /// D-384, D-385), refused as D-271 refuses a required brand.
    fn refuse_literal_miss(
        &mut self,
        at: Node,
        held: &Held,
        name: &str,
        miss: LiteralMiss,
    ) -> super::script::Stop {
        let text = self.type_text(held.checked);
        let found = if miss == LiteralMiss::Spread {
            "its spread may hold"
        } else {
            "JavaScript reads from `Object.prototype`"
        };
        self.refuse(
            at,
            &format!(
                "a defaulted `{name}` of the object literal `{text}`, which TypeScript reads as `undefined` and {found}"
            ),
        )
    }

    /// The read of `name`, a numeric name that is no array index, of
    /// `held`, an array or a tuple (see the module documentation).
    fn unindexed_read(&mut self, at: Node, held: &Held, name: &str, defaulted: bool) -> Step<Read> {
        if defaulted {
            let undefined = self.checker.undefined_type;
            return Ok(Read {
                kind: TypedExprKind::Undefined,
                ty: Type::Undefined,
                checked: undefined,
            });
        }
        let checked = self.element_type_of(at, held, name, false)?;
        let ty = self.lower_type_at(checked, at)?;
        let number = submilli_tsc_core::jsnum::from_string(name).0;
        let span = self.span(at)?;
        let (receiver, index) = self.below(at, 2, |lowerer| {
            let receiver = lowerer.read_pattern_value(at, held)?;
            let index = lowerer.push_expr(TypedExprKind::Number(number), span, Type::Number)?;
            Ok((receiver, index))
        })?;
        Ok(Read {
            kind: TypedExprKind::IndexAccess { receiver, index },
            ty,
            checked,
        })
    }

    /// Whether the property `name` of a value of `ty` is a method of a class
    /// the script declares (`const { m } = c`), off its value a function of
    /// any `this` (row `class-values`).
    fn is_method_of_class(&mut self, ty: TypeId, name: &str) -> bool {
        self.property_named(ty, name)
            .and_then(|property| self.class_member(property))
            .is_some_and(|member| {
                matches!(member.kind, super::classes::ClassMemberKind::Method(..))
            })
    }

    /// The checker's property `name` of a value of `ty`.
    fn property_named(&mut self, ty: TypeId, name: &str) -> Option<SymbolId> {
        let apparent = self.checker.get_apparent_type_exported(ty);
        let property = self
            .checker
            .get_property_of_type_exported(apparent, &crate::sources::port_text(name));
        (!property.is_nil()).then_some(property)
    }

    /// The STC0025 error of a read of `name` in a pattern of `held` that
    /// a value reads in no way the lowering knows (as its plain read is
    /// refused: a required brand, PRF-027).
    /// Of a held `this` narrowed to a class (TypeScript's `this & Other &
    /// …`) whose parts declare the name as methods only, the method read
    /// as a value ([`Self::refuse_kept_method`], I-476).
    pub(super) fn refuse_unread(
        &mut self,
        at: Node,
        held: &Held,
        name: &str,
    ) -> super::script::Stop {
        // (As `o.x` of such a value is.)
        if matches!(held.ty.peel(), Type::Never) {
            return self.refuse_of_never(at, at, "a member");
        }
        let part = self.class_this_part(held.checked, name, false);
        if matches!(part, Some(super::receivers::ClassThisPart::Method(_)))
            || self.is_method_of_class(held.checked, name)
        {
            return self.refuse_kept_method(at, held, name);
        }
        // (A member of a class refused at its declaration: that error's.)
        let property = self.property_named(held.checked, name);
        if property.is_some_and(|property| self.is_member_of_refused_class(property)) {
            return self.refused_elsewhere();
        }
        let text = self.type_text(held.checked);
        self.refuse(
            at,
            &format!("the read of `{name}` in a pattern, of a value of the type `{text}`"),
        )
    }

    /// The STC0025 error of the method `name` read off the prototype of
    /// `held`'s value by a pattern, whose binding keeps JavaScript's
    /// unbound method (D-353; CD-020 (a), rejected for now, D-358: owner
    /// EXT-001), with the repair.
    fn refuse_kept_method(&mut self, at: Node, held: &Held, name: &str) -> super::script::Stop {
        let text = self.type_text(held.checked);
        let construct =
            format!("the method `{name}` of a value of the type `{text}` read as a value");
        let note = format!(
            "JavaScript's pattern takes `{name}` off its value unbound: a call of it runs the built-in on the receiver the call gives (with none, on `undefined`, where most built-ins throw `TypeError`), which the runtime's typed AST has no form for yet (the operator's decision on CD-020, owner EXT-001); call the method on the value where it is used"
        );
        self.refuse_with_note(at, &construct, note)
    }
}

/// Whether `ty` is a class's instance, or a union of them.
fn is_class_instance(ty: &Type) -> bool {
    match ty.peel() {
        Type::ClassRef { .. } => true,
        Type::Union(members) => members
            .iter()
            .all(|member| matches!(member.peel(), Type::ClassRef { .. })),
        _ => false,
    }
}

/// Whether a value of `ty` may be a class's instance: of a class, or a
/// union with one.
fn holds_class_instance(ty: &Type) -> bool {
    match ty.peel() {
        Type::ClassRef { .. } => true,
        Type::Union(members) => members
            .iter()
            .any(|member| matches!(member.peel(), Type::ClassRef { .. })),
        _ => false,
    }
}

/// Whether `ty` is a type parameter's value or a form over one, whose
/// elements `keyed` reads by the key's name through the erased slot.
pub(super) fn is_generic(ty: &Type) -> bool {
    match ty.peel() {
        Type::TypeVar(_)
        | Type::GenericParam { .. }
        | Type::IndexedAccess { .. }
        | Type::Conditional { .. }
        | Type::Mapped { .. } => true,
        Type::Intersection(parts) | Type::Union(parts) => parts.iter().any(is_generic),
        _ => false,
    }
}

/// Whether `ty`, or a member of it, is `number`.
fn holds_number(ty: &Type) -> bool {
    match ty {
        Type::Number => true,
        Type::Union(members) => members.contains(&Type::Number),
        _ => false,
    }
}
