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
//!   is where its value is kept (INT-054, D-353).

use submilli_front_end::typed_ast::{Intrinsic, TypedExprKind};
use submilli_front_end::{BinOp, ExprId, Ident, Type};

use super::dispatch::{Group, Reading, Site, Tag, Use};
use super::elements::Indexing;
use super::keyed::{is_number_key, is_string_key};
use super::patterns::{Declared, Held, PatternElement, Read};
use super::script::{Lowerer, Step};
use crate::prelude::{AccessFlags, Node, ObjectFlags, SyntaxKind, TypeData, TypeFlags, TypeId};

/// A key a pattern reads an element by, which `o[k]`'s route reads.
#[derive(Clone, Copy)]
enum PatternKey<'k> {
    /// A computed key, held, and its expression.
    Held(&'k Held, Node),
    /// A numeric name written as the key (`{ "1": c }`), and its number.
    Numeric(&'k str, f64),
}

/// How TypeScript reads a defaulted property of an object literal's value
/// (`literal_miss`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum LiteralMiss {
    /// By its type: a value that is no object literal's, or has it.
    Present,
    /// As `undefined`, which the value has too.
    Missing,
    /// As `undefined`, a name every object inherits.
    Inherited,
    /// As `undefined`, of a literal with a spread, whose value may hold it.
    Spread,
}

/// What a computed key gives its element.
pub(super) enum ComputedKey {
    /// The name of the property it reads, read as a key written so is.
    Named(String),
    /// The read of the element it names.
    Read(Read),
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
            let name = self.checker.get_property_name_from_type(key_type);
            if !super::elements::is_literal_key(ast, expression) {
                self.hold_key(key, expression, key_type, into)?;
            }
            return Ok(ComputedKey::Named(name));
        }
        // A key of another type names no property the tree's values hold by
        // a string or a number: a unique symbol's (none in Submilli's global
        // scope), or one the pin rejects (TS2464, TS2538), covered by its
        // error or, under a directive, refused.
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
        Ok(ComputedKey::Read(read))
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
        self.checker.begin_query();
        // TypeScript reads a defaulted element of an object literal's value
        // by a key no index signature reads as `undefined` (`AllowMissing`),
        // where JavaScript reads the property the key names, if the literal
        // has it: no tree is both (row `literal-computed-key`, `Proposed`,
        // rule 4; a refusal owned by the row, as D-271's).
        if defaulted && self.is_literal_key_type(key_type) {
            let names: Vec<TypeId> = match &self.checker.ty(key_type).data {
                TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
                _ => vec![key_type],
            };
            for literal in names {
                let name = self.checker.get_property_name_from_type(literal);
                let miss = self.literal_miss(held, &name);
                if matches!(miss, LiteralMiss::Inherited | LiteralMiss::Spread) {
                    return Err(self.refuse_literal_miss(at, held, &name, miss));
                }
            }
        }
        if defaulted
            && !self.is_literal_key_type(key_type)
            && !self.checker.is_generic_index_type(key_type)
            && self
                .checker
                .ty(held.checked)
                .object_flags
                .intersects(ObjectFlags::OBJECT_LITERAL)
            && self
                .checker
                .get_applicable_index_info(held.checked, key_type)
                .is_nil()
        {
            let (key_text, value_text) = (self.type_text(key_type), self.type_text(held.checked));
            return Err(self.refuse(
                at,
                &format!(
                    "a defaulted element by a key of the type `{key_text}` of the object literal `{value_text}`, which TypeScript reads as `undefined`"
                ),
            ));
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
        // The pin's error where no index signature reads the key (TS7053).
        if checked.is_nil() {
            return Err(self.refuse_kind(at));
        }
        let ty = self.lower_type_at(checked, at)?;
        let string = held.ty.is_string_shaped();
        // A type parameter's value whose bound reads no element by index,
        // by the key's name on the value as it is (`keyed`'s generic
        // element, tsc's `T[K]`).
        let generic = self.is_generic_element_type(held.checked);
        let indexing = if generic {
            Some(Indexing::ByName)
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
                // (Its test of presence would be inside each branch, and
                // `in` of a primitive throws: INT-061, D-383.)
                if defaulted && !ty.holds_undefined() {
                    return Err(self.refuse_default_by_key(at, key_type, held));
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
        // holds (D-234), has no test of its presence.)
        if may_miss
            && (string
                || self
                    .values_of(held.checked)
                    .iter()
                    .any(|(_, tag)| *tag != Tag::Object))
        {
            return Err(self.refuse_default_by_key(at, key_type, held));
        }
        let levels = if may_miss { 3 } else { 2 };
        let (receiver, index) = self.below(at, levels, |lowerer| {
            let receiver = lowerer.read_pattern_value(at, held)?;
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
            held: Some(held.clone()),
        };
        let (kind, ty) = self.below(at, 1, |lowerer| {
            lowerer.dispatch(&site, &groups, &mut |lowerer, group, viewed| {
                // A defence: a read's branch has its view, and an element's
                // group reads by the key.
                let (Some(receiver), Reading::Indexed(indexing)) = (viewed, group.reading) else {
                    return Err(lowerer.refuse_kind(at));
                };
                let index =
                    lowerer.below(at, 1, |lowerer| lowerer.computed_index(at, key, indexing))?;
                let group_ty = lowerer.checker.get_union_type(&group.types);
                let element_ty = lowerer.indexed_type(at, group_ty, key_type)?;
                Ok((TypedExprKind::IndexAccess { receiver, index }, element_ty))
            })
        })?;
        Ok(Read { kind, ty, checked })
    }

    /// The STC0025 error of a default of the element a key of the type
    /// `key_type` reads of `held` at `at`, where no test of its presence
    /// is made of a primitive (INT-061, D-383).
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

    /// Refuses the key `key` of an element read by index whose values may
    /// name a member, not only an element (`"length" | "0"`: JavaScript
    /// reads the member by its name), as the element access decides it
    /// (`keyed`'s `key_names_elements_only`, I-167, I-185): a read by such
    /// a key is INT-061's in a pattern (D-383).
    fn refuse_member_key_in_pattern(
        &mut self,
        at: Node,
        key: PatternKey<'_>,
        key_type: TypeId,
        held: &Held,
    ) -> Step<()> {
        let PatternKey::Held(_, expression) = key else {
            return Ok(());
        };
        if self.key_names_elements_only(expression) {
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
    fn is_literal_key_type(&self, key_type: TypeId) -> bool {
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
        if crate::prelude::is_numeric_literal_name(&name) && !self.reads_by_name(&held.ty) {
            return self.numeric_read(at, held, &name, defaulted);
        }
        let Some(groups) = groups else {
            return Err(self.refuse_unread(at, held, &name));
        };
        if groups
            .iter()
            .any(|group| matches!(group.reading, Reading::Method(_)))
        {
            return Err(self.refuse_kept_method(at, held, &name));
        }
        // A defaulted read through an index signature (no property
        // declares it) of a group of objects may find nothing, which only
        // `in` tests, and `in` of a primitive throws: `undefined` there
        // has no test beside the dispatch's.
        let checked = self.element_type_of(at, held, &name, defaulted)?;
        let ty = self.lower_type_at(checked, at)?;
        if defaulted && !ty.holds_undefined() && self.reads_through_index(&groups, &name) {
            let text = self.type_text(held.checked);
            return Err(self.refuse(
                at,
                &format!(
                    "a default of the read of `{name}` through an index signature in a pattern of a value of the type `{text}`"
                ),
            ));
        }
        let site = Site {
            node: at,
            left: at,
            arguments: Vec::new(),
            used: Use::Read,
            ty,
            callee: None,
            held: Some(held.clone()),
        };
        let (kind, ty) = self.below(at, 1, |lowerer| {
            lowerer.dispatch(&site, &groups, &mut |lowerer, group, receiver| {
                lowerer.member_branch(at, &ident, group, receiver)
            })
        })?;
        Ok(Read { kind, ty, checked })
    }

    /// The read of the numeric name `name` of `held`, a value that reads
    /// elements by index somewhere (see [`Self::decided_read`]): one that
    /// is no array index reads no element of an array, a tuple or a
    /// string ([`Self::unindexed_read`]); any other, the element access by
    /// its number, `keyed`'s groups over the held value where its values
    /// read elements in more than one way or through a bound, a default
    /// there INT-061's (D-383).
    fn numeric_read(&mut self, at: Node, held: &Held, name: &str, defaulted: bool) -> Step<Read> {
        let index = super::elements::array_index(name);
        let plain = super::patterns::is_read_by_element(&held.ty) || held.ty.is_string_shaped();
        if plain && index.is_none() {
            return self.unindexed_read(at, held, name, defaulted);
        }
        let values = self.values_of(held.checked);
        let Some(groups) = self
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
        let checked = self.element_type_of(at, held, name, defaulted)?;
        let ty = self.lower_type_at(checked, at)?;
        let key_type = self.checker.get_string_literal_type(name);
        if defaulted && !ty.holds_undefined() {
            return Err(self.refuse_default_by_key(at, key_type, held));
        }
        let number = submilli_tsc_core::jsnum::from_string(name).0;
        let key = PatternKey::Numeric(name, number);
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
        let index = self.checker.get_string_literal_type(name);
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
                    .get_property_of_type_exported(apparent, name)
                    .is_nil()
            })
    }

    /// How TypeScript reads the defaulted property `name` of `held`: as
    /// `undefined` where every value of the held type is of an object
    /// literal's type (the literal as written, which its widened type is
    /// not) that has no such property (`getPropertyTypeForIndexType` with
    /// `AllowMissing`), which the value has not either ([`LiteralMiss::Missing`])
    /// but where the literal has a spread, whose value may hold it, or the
    /// name is one every object inherits ([`LiteralMiss::Spread`],
    /// [`LiteralMiss::Inherited`]).
    fn literal_miss(&mut self, held: &Held, name: &str) -> LiteralMiss {
        let parts: Vec<TypeId> = match &self.checker.ty(held.checked).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![held.checked],
        };
        let mut spread = false;
        for part in parts {
            let flags = self.checker.ty(part).object_flags;
            if !flags.intersects(ObjectFlags::OBJECT_LITERAL)
                || !self
                    .checker
                    .get_property_of_type_exported(part, name)
                    .is_nil()
                || !self
                    .checker
                    .get_applicable_index_info_for_name(part, name)
                    .is_nil()
            {
                return LiteralMiss::Present;
            }
            spread |= flags.intersects(ObjectFlags::CONTAINS_SPREAD);
        }
        if spread {
            LiteralMiss::Spread
        } else if OBJECT_PROTOTYPE_NAMES.contains(&name) {
            LiteralMiss::Inherited
        } else {
            LiteralMiss::Missing
        }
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

    /// The STC0025 error of a read of `name` in a pattern of `held` that
    /// a value reads in no way the lowering knows (as its plain read is
    /// refused: objects that read it as a method and as a field, a
    /// required brand, INT-024, PRF-005).
    fn refuse_unread(&mut self, at: Node, held: &Held, name: &str) -> super::script::Stop {
        let text = self.type_text(held.checked);
        self.refuse(
            at,
            &format!("the read of `{name}` in a pattern, of a value of the type `{text}`"),
        )
    }

    /// The STC0025 error of the method `name` read off the prototype of
    /// `held`'s value by a pattern, whose binding keeps JavaScript's
    /// unbound method (INT-054, D-353), with the repair.
    fn refuse_kept_method(&mut self, at: Node, held: &Held, name: &str) -> super::script::Stop {
        let text = self.type_text(held.checked);
        let construct =
            format!("the method `{name}` of a value of the type `{text}` read as a value");
        let note = format!(
            "JavaScript's pattern takes `{name}` off its value unbound: a call of it runs the built-in on the receiver the call gives (with none, on `undefined`, where most built-ins throw `TypeError`), which the runtime's typed AST has no form for yet (INT-054); call the method on the value where it is used"
        );
        self.refuse_with_note(at, &construct, note)
    }
}

/// The names every JavaScript object inherits from `Object.prototype`
/// (ECMA-262 §20.1.3 and Annex B.2.2), which a value read by name may hold
/// whatever its type declares.
const OBJECT_PROTOTYPE_NAMES: [&str; 12] = [
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

/// Whether `ty` is a type parameter's value or a form over one, whose
/// elements `keyed` reads by the key's name through the erased slot.
fn is_generic(ty: &Type) -> bool {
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
