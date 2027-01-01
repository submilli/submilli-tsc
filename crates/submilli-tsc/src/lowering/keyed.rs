//! Elements read by keys and receivers that only the run time decides
//! (INT-031, D-262).
//!
//! - **A key of a string type** of an array, a tuple or a string (`"0" |
//!   "1"`, `` `${number}` ``): JavaScript reads the property of the key's
//!   name, which is the element at the number whose canonical name it is
//!   (`"1"`; `"1.5"`, as `xs[1.5]` reads `"1.5"`), and no element for a
//!   name no number has as its canonical name (`"01"`, `"-0"`), which
//!   `NaN` names none of either: the index is `{ const #key_n =
//!   ToString(k); ToString(+#key_n) === #key_n ? +#key_n : NaN }`, the key
//!   held once by its name. A read that finds no element is row
//!   `missing-value`'s, a write row `array-out-of-range`'s, as of any
//!   index.
//! - **A receiver of a union of types** read by an element (`x[i]` of a
//!   `number[] | string[]`, `(string | string[])[0]`): its values grouped
//!   by `typeof` (`dispatch`'s tags), each group reading its elements one
//!   way ([`Indexing`]: by index, an array's, a tuple's, a string's; by
//!   name, an object's). One group reads them on the receiver as it is
//!   (upstream's own form for a union of arrays and tuples, and for one
//!   of object types); several are `dispatch`'s chain over the receiver
//!   held, with the key held after it (JavaScript reads the receiver,
//!   then the key), each branch reading its view of the receiver by the
//!   key as its group reads. Objects that read elements in two ways
//!   (`number[] | Uint8Array`, which `typeof` does not tell apart) are
//!   told apart by the run-time tests of built-in values, `instanceof
//!   Uint8Array` and `Array.isArray` (`dispatch`'s `Test`, INT-120,
//!   D-668), and written the same way; a string beside objects read by
//!   index, which a write to throws in strict mode, is written as that
//!   `TypeError`. A group that holds an intersection reads them through
//!   its view as the part that reads them ([`indexed_view`], INT-033).
//! - **A key whose values may name a member** as well as an element of a
//!   value read by index (`xs[k]`, `k: "length" | 0`, INT-033, D-270):
//!   JavaScript reads the property of the key's name, so the receiver is
//!   held, then the key by its name, and the name tested: `Sequence {
//!   const #member_n = xs; const #key_n = ToString(k); } #key_n ===
//!   "length" ? <xs.length> : <xs[i]>`, each read as the receiver's values
//!   read it (`dispatch`'s groups and views on the held receiver). A
//!   number of the key names the member of its canonical text where the
//!   values are read by class and none reads elements by index (`u[k]` of
//!   an `A | B`, `k: 0 | "x"`, I-445); a key of a type parameter of one name
//!   on values read through their interfaces is read at the access's base
//!   constraint (`t[k]` of a `Map`, `K extends "size"`, I-442).

use submilli_front_end::typed_ast::{Intrinsic, TypedExprKind, TypedStmtKind};
use submilli_front_end::{BinOp, ExprId, Ident, Span, StmtId, Type, UnOp};

use super::dispatch::{Group, HeldReceiver, Proof, Reading, Site, Temporary, Test, Use};
use super::elements::unlabeled;
use super::elements::{Indexing, WriteRoute, Written};
use super::patterns::Held;
use super::script::{Lowerer, Step, Stop};
use super::types::TypeLimit;
use crate::prelude::{Node, TypeData, TypeFlags, TypeId};

/// Where the name of a key comes from.
#[derive(Clone, Copy)]
enum KeyName<'t> {
    /// The key as written, lowered there.
    Written(Node),
    /// The key, held in a temporary before.
    Held(&'t Temporary),
    /// The computed key of a pattern's element, held before by the pattern
    /// (`pattern_reads`).
    Pattern(&'t Held),
}

impl<'l> Lowerer<'l, '_> {
    /// The index of the element of an array, a tuple or a string that the
    /// key `key`, of `key_ty`, a type that is no number's, names (see the
    /// module documentation), at the key's level.
    pub(super) fn lower_key_index(&mut self, key: Node, key_ty: &Type) -> Step<ExprId> {
        self.key_index(key, KeyName::Written(key), key_ty)
    }

    /// [`Self::lower_key_index`] of the computed key a pattern holds in
    /// `key`, at the current level, at `at`'s span.
    pub(super) fn pattern_key_index(&mut self, at: Node, key: &Held) -> Step<ExprId> {
        let key_ty = key.ty.clone();
        self.key_index(at, KeyName::Pattern(key), &key_ty)
    }

    /// [`Self::lower_key_index`] of the key held in `held`, at the current
    /// level, at `node`'s span.
    fn held_key_index(&mut self, node: Node, held: &Temporary) -> Step<ExprId> {
        let key_ty = held.ty.clone();
        self.key_index(node, KeyName::Held(held), &key_ty)
    }

    /// `{ const #key_n = ToString(k); ToString(+#key_n) === #key_n ?
    /// +#key_n : NaN }` of the key named by `name`, at `node`: the
    /// sequence at the current level, its statement and index a level
    /// below, their parts below them.
    fn key_index(&mut self, node: Node, name: KeyName<'_>, key_ty: &Type) -> Step<ExprId> {
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.enter(node).and_then(|()| {
            let built = self.key_index_parts(node, name, key_ty, span);
            self.leave();
            built
        });
        self.leave();
        let (stmts, result) = built?;
        self.push_expr(
            TypedExprKind::Sequence { stmts, result },
            span,
            Type::Number,
        )
    }

    /// The declaration of the key's name and the index of
    /// [`Self::key_index`], built at their level.
    fn key_index_parts(
        &mut self,
        node: Node,
        name: KeyName<'_>,
        key_ty: &Type,
        span: Span,
    ) -> Step<(Vec<StmtId>, ExprId)> {
        let value = if is_string_key(key_ty) {
            self.key_value(node, name, span)?
        } else {
            self.enter(node)?;
            let converted = self.key_value(node, name, span).and_then(|value| {
                self.push_expr(
                    TypedExprKind::IntrinsicCall {
                        kind: Intrinsic::ToString,
                        args: vec![value],
                    },
                    span,
                    Type::String,
                )
            });
            self.leave();
            converted?
        };
        let temporary = Temporary {
            name: self.key_temporary(span),
            ty: Type::String,
        };
        let held = self.push_stmt(
            TypedStmtKind::Const {
                name: temporary.name.clone(),
                ty: Type::String,
                value,
                doc: None,
            },
            span,
        )?;
        self.enter(node)?;
        let parts = self
            .canonical_test(node, span, &temporary)
            .and_then(|test| {
                let number = self.key_number(node, span, &temporary)?;
                let not_a_number =
                    self.push_expr(TypedExprKind::Number(f64::NAN), span, Type::Number)?;
                Ok((test, number, not_a_number))
            });
        self.leave();
        let (cond, then_, else_) = parts?;
        let index = self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            Type::Number,
        )?;
        Ok((vec![held], index))
    }

    /// The key named by `name`, a level below the current one.
    fn key_value(&mut self, node: Node, name: KeyName<'_>, span: Span) -> Step<ExprId> {
        match name {
            KeyName::Written(key) => Ok(self.lower_expression(key)?.0),
            KeyName::Held(held) => {
                self.enter(node)?;
                let read = self.read_temporary(span, held);
                self.leave();
                read
            }
            KeyName::Pattern(held) => {
                self.below(node, 1, |lowerer| lowerer.read_pattern_value(node, held))
            }
        }
    }

    /// `ToString(+#key_n) === #key_n`, at the current level, its parts
    /// below it: whether the held key's name is its number's canonical
    /// name.
    fn canonical_test(&mut self, node: Node, span: Span, temporary: &Temporary) -> Step<ExprId> {
        self.enter(node)?;
        let operands = self
            .enter(node)
            .and_then(|()| {
                let number = self.key_number(node, span, temporary);
                self.leave();
                number
            })
            .and_then(|number| {
                let name = self.push_expr(
                    TypedExprKind::IntrinsicCall {
                        kind: Intrinsic::ToString,
                        args: vec![number],
                    },
                    span,
                    Type::String,
                )?;
                Ok((name, self.read_temporary(span, temporary)?))
            });
        self.leave();
        let (lhs, rhs) = operands?;
        self.push_expr(
            TypedExprKind::Binary {
                op: BinOp::Eq,
                lhs,
                rhs,
            },
            span,
            Type::Boolean,
        )
    }

    /// `+#key_n`, at the current level: the held key's number.
    fn key_number(&mut self, node: Node, span: Span, temporary: &Temporary) -> Step<ExprId> {
        self.enter(node)?;
        let name = self.read_temporary(span, temporary);
        self.leave();
        self.push_expr(
            TypedExprKind::Unary {
                op: UnOp::Pos,
                operand: name?,
            },
            span,
            Type::Number,
        )
    }

    /// The groups of the values of the receiver `left` by the way each
    /// reads an element (see the module documentation), in the order of
    /// their tests; `None` where a value reads none the lowering knows.
    /// A type of a value past the type limits is that limit's failure.
    fn element_groups(&mut self, left: Node) -> Step<Option<Vec<Group<'l>>>> {
        let Some(values) = self.receiver_values(left) else {
            return Ok(None);
        };
        self.element_groups_of(left, values)
    }

    /// [`Self::element_groups`] of the values `values` of a receiver (a
    /// value a pattern takes apart, `pattern_reads`), a limit's failure
    /// at `left`.
    ///
    /// The values of one tag that read elements one way are one group.
    /// The objects of one tag that read them in several ways are told
    /// apart by a run-time test of the value (INT-120): byte arrays by
    /// `instanceof Uint8Array`, arrays (a regex match array too) by
    /// `Array.isArray`, before the objects read by name, the last, untested
    /// (`Test`). A value of an object type read by name that TypeScript
    /// lets an array or a byte array be (`{ [n: number]: string }`, which
    /// `string[]` is assignable to: I-299) is in that group too, where a
    /// group of another tag or way is beside it, whose view of the value
    /// as the object type would not hold an array.
    pub(super) fn element_groups_of(
        &mut self,
        left: Node,
        values: Vec<(TypeId, super::dispatch::Tag)>,
    ) -> Step<Option<Vec<Group<'l>>>> {
        // Each group and its values' family.
        let mut groups: Vec<(Group<'l>, Family)> = Vec::new();
        for (value, tag) in values {
            // An array that is a primitive's too (I-848): a string's element
            // is the string's own character, whatever the array's part says of
            // it (`x[0]` of a `string & ["Id"]`), and any other primitive reads
            // none.
            let brand =
                tag != super::dispatch::Tag::Object && self.array_of_no_primitive(value).is_some();
            let value = if brand && tag == super::dispatch::Tag::String {
                self.primitive_part(value).unwrap_or(value)
            } else {
                value
            };
            if brand && tag != super::dispatch::Tag::String {
                match groups.iter_mut().find(|(group, _)| group.tag == tag) {
                    Some((group, _)) => group.types.push(value),
                    None => groups.push((
                        Group {
                            tag,
                            test: super::dispatch::Test::Tag,
                            types: vec![value],
                            reading: Reading::Unreached,
                            admits: false,
                        },
                        Family::Named,
                    )),
                }
                continue;
            }
            let kind = match self.element_kind(value) {
                Ok(Some(kind)) => kind,
                // An intersection with a part that reads elements by index
                // (`number[] & { extra?: number }`) reads them so, through
                // its view as that part in its group (I-169).
                Ok(None)
                    if let Some(part) = {
                        let holder = self.element_holder(value);
                        self.indexed_part_of(holder)
                    } =>
                {
                    match self.element_kind(part) {
                        Ok(Some(kind)) => kind,
                        Ok(None) => return Ok(None),
                        Err(limit) => {
                            let span = self.span(left)?;
                            return Err(Stop::Failed(limit.into_failure(Some(span))));
                        }
                    }
                }
                Ok(None) => return Ok(None),
                Err(limit) => {
                    let span = self.span(left)?;
                    return Err(Stop::Failed(limit.into_failure(Some(span))));
                }
            };
            let family = kind.family();
            match groups
                .iter_mut()
                .find(|(group, of_group)| group.tag == tag && *of_group == family)
            {
                None => groups.push((
                    Group {
                        tag,
                        test: family.test(),
                        types: vec![value],
                        reading: Reading::Indexed(kind.indexing()),
                        admits: false,
                    },
                    family,
                )),
                Some((group, ..)) => group.types.push(value),
            }
        }
        if groups.len() > 1 && !self.join_built_in_values(&mut groups) {
            return Ok(None);
        }
        self.note_unheld_arrays(&mut groups);
        // (Objects are the last tag, so a group's test is made only where
        // another group of objects follows it: `dispatch`'s `chain`.)
        groups.sort_by_key(|(group, family)| (group.tag, *family));
        Ok(Some(groups.into_iter().map(|(group, ..)| group).collect()))
    }

    /// Marks the arrays' group of `groups` that no view as one of its own
    /// arrays holds ([`Group::admits`]: viewed as `unknown[]`, `dispatch`'s
    /// `built_in_view`): one with a regex match array, whose elements are
    /// strings, beside an array of other elements (TypeScript's
    /// assignability of their number-indexed types), or, where the match
    /// arrays are exec arrays alone, whose view the run time tests by its
    /// `index` and `input`, beside any other array (I-563).
    fn note_unheld_arrays(&mut self, groups: &mut [(Group<'l>, Family)]) {
        for (group, family) in groups {
            if matches!(family, Family::Arrays) && !self.match_array_holds_all(&group.types) {
                group.admits = true;
            }
        }
    }

    /// Whether the view as the regex match array among the arrays `types`
    /// holds each of them ([`Self::note_unheld_arrays`]); true where none of
    /// them is one. Another array is no view of a match array that
    /// `instanceof` narrowed (`RegExpMatchArray & Uint8Array`). One look a
    /// type.
    fn match_array_holds_all(&mut self, types: &[TypeId]) -> bool {
        let number = self.checker.number_type;
        let flags = crate::prelude::AccessFlags::EXPRESSION_POSITION;
        let mut match_element = None;
        let mut holds_match_array = false;
        let mut others = Vec::new();
        for value in types {
            let holder = self.lowered_element_holder(*value).ok().flatten();
            if let Some(holder) = holder.filter(Type::is_regexp_match_array) {
                holds_match_array |= is_prelude_interface(&holder, "RegExpMatchArray");
                match_element =
                    match_element.or_else(|| self.indexed_checker_type(*value, number, flags));
            } else {
                let is_narrowed = types.len() > 1
                    && matches!(self.lower_type(*value), Ok(Some(lowered))
                        if matches!(lowered.peel(), Type::Intersection(parts)
                            if parts.iter().any(Type::is_regexp_match_array)));
                if is_narrowed {
                    return false;
                }
                others.push(*value);
            }
        }
        let Some(match_element) = match_element else {
            return true;
        };
        if !holds_match_array && !others.is_empty() {
            return false;
        }
        others.into_iter().all(|value| {
            let Some(element) = self.indexed_checker_type(value, number, flags) else {
                return false;
            };
            self.checker.begin_query();
            self.checker.is_type_assignable_to(element, match_element)
        })
    }

    /// Adds each value of an object type read by name that TypeScript lets
    /// an array or a byte array be (TypeScript's assignability of
    /// `any[]`, of `Uint8Array`) to the group of arrays or of byte arrays
    /// of `groups` (a new one where there is none), as well: such a value
    /// that is an array at run time reads its element by index (I-299).
    /// False where an object type names an element past the tuples
    /// [`Self::tuple_probe`] asks of beside arrays or byte arrays, whose
    /// values the groups may miss: the element stays refused, as at the
    /// base. Beside no other kind of object (`string | { 64: string }`)
    /// nothing is joined, and every type is read by name, as at the base
    /// (the behavior fix check, round 2; the rust review, round 3: a
    /// later type's arrays' group would read such a type's tuples at its
    /// own element).
    fn join_built_in_values(&mut self, groups: &mut Vec<(Group<'l>, Family)>) -> bool {
        let named: Vec<TypeId> = groups
            .iter()
            .filter(|(group, family)| {
                *family == Family::Named && group.tag == super::dispatch::Tag::Object
            })
            .flat_map(|(group, ..)| group.types.iter().copied())
            .collect();
        if named.is_empty() {
            return true;
        }
        let beside_kinds = groups.iter().any(|(group, family)| {
            *family != Family::Named && group.tag == super::dispatch::Tag::Object
        });
        let any_array = self.checker.any_array_type;
        let bytes = self.byte_array_type();
        for (family, source) in [(Family::Arrays, Some(any_array)), (Family::Bytes, bytes)] {
            let Some(source) = source.filter(|source| !source.is_nil()) else {
                continue;
            };
            let mut admitted = Vec::new();
            for ty in named.iter().copied() {
                self.checker.begin_query();
                let mut is_admitted = self.checker.is_type_assignable_to(source, ty);
                // A tuple is a value of an object type of elements' names
                // that no `any[]` is (`{ 0: number }`, review round 2): a
                // tuple of `any` as long as its last element's name says.
                if !is_admitted && family == Family::Arrays {
                    match self.tuple_probe(ty) {
                        TupleProbe::NoElement => {}
                        TupleProbe::Tuple(tuple) => {
                            self.checker.begin_query();
                            is_admitted = self.checker.is_type_assignable_to(tuple, ty);
                        }
                        // (Met while the arrays are asked of, before any
                        // group is joined: beside no other kind of object,
                        // the groups are left as they are, the base's
                        // reading by name.)
                        TupleProbe::TooLong => return !beside_kinds,
                    }
                }
                if is_admitted {
                    admitted.push(ty);
                }
            }
            if admitted.is_empty() {
                continue;
            }
            match groups.iter_mut().find(|(group, of_group)| {
                group.tag == super::dispatch::Tag::Object && *of_group == family
            }) {
                Some((group, ..)) => group.types.extend(admitted),
                None => groups.push((
                    Group {
                        tag: super::dispatch::Tag::Object,
                        test: family.test(),
                        types: admitted,
                        reading: Reading::Indexed(Indexing::ByElement),
                        admits: false,
                    },
                    family,
                )),
            }
        }
        true
    }

    /// A tuple of `any` elements as long as the greatest element's name
    /// among the properties of `ty` says (`[any]` of a `{ 0: number }`),
    /// TypeScript's own tuple type, which [`Self::join_built_in_values`]
    /// asks TypeScript's assignability of. One pass over the type's
    /// properties; the tuple no longer than [`TUPLE_PROBE_LIMIT`], so the
    /// tuples asked of a program are a few short ones.
    fn tuple_probe(&mut self, ty: TypeId) -> TupleProbe {
        let properties = self.checker.get_properties_of_type(ty).to_vec();
        let mut length: Option<usize> = None;
        for property in properties {
            let name =
                crate::sources::literal_text(self.ast.names.text(&self.checker.sym(property).name));
            if crate::element_keys::array_index(&name).is_some() {
                let next = name
                    .parse::<usize>()
                    .ok()
                    .and_then(|index| index.checked_add(1))
                    .filter(|next| *next <= TUPLE_PROBE_LIMIT);
                let Some(next) = next else {
                    return TupleProbe::TooLong;
                };
                length = Some(length.map_or(next, |length| length.max(next)));
            }
        }
        let Some(length) = length else {
            return TupleProbe::NoElement;
        };
        let any = self.checker.any_type;
        TupleProbe::Tuple(self.checker.create_tuple_type(&vec![any; length]))
    }

    /// How a value of `ty` (of a type parameter, its bound's) reads an
    /// element, if the lowering reads one of it: an interface of the
    /// global scope, whose values may be the host's, is read by its
    /// members, not by a key (but a regex match array, an array).
    fn element_kind(&mut self, ty: TypeId) -> Result<Option<ElementKind>, TypeLimit> {
        let Some(lowered) = self.lowered_element_holder(ty)? else {
            return Ok(None);
        };
        if lowered.is_regexp_match_array() {
            return Ok(Some(ElementKind::MatchArray));
        }
        Ok(Some(match lowered.peel() {
            Type::Array(_) | Type::Tuple(_) => ElementKind::Array,
            Type::Uint8Array => ElementKind::Bytes,
            // A defence: no interface of the global scope at the pin has an
            // index signature but a match array's (above), `String`'s and
            // `Uint8Array`'s, which the tree holds as their kinds; a host's
            // value is read by its members, not by a key.
            Type::InterfaceRef { .. } if !self.is_object_interface(&lowered) => return Ok(None),
            Type::Object { .. } | Type::InterfaceRef { .. } => ElementKind::Named,
            _ if lowered.is_string_shaped() => ElementKind::String,
            _ => return Ok(None),
        }))
    }

    /// The lowered type whose elements a value of `ty` reads (of a type
    /// parameter, its bound's), if any ([`Self::element_kind`]).
    fn lowered_element_holder(&mut self, ty: TypeId) -> Result<Option<Type>, TypeLimit> {
        let holder = if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            self.checker.get_base_constraint_of_type(ty)
        } else {
            self.element_holder(ty)
        };
        if holder.is_nil() {
            return Ok(None);
        }
        self.lower_type_of_members(holder)
    }

    /// The part of the intersection of the receiver `left` (of no
    /// primitive) that reads its elements by index (`number[]` of a
    /// `number[] & { extra: number }`): an element the checker read
    /// through no property is the part's, read through its view.
    pub(super) fn indexed_part(&mut self, left: Node) -> Option<TypeId> {
        let receiver = super::expressions::skip_parentheses(self.ast, left);
        let ty = self.expression_facts(receiver)?.ty;
        self.indexed_part_of(ty)
    }

    /// The type whose values a value of `ty` reads its elements as: a
    /// generic intersection's base constraint (`number[] & { e?: number }`
    /// of a `T & { e?: number }`, `T extends number[]`, as a type
    /// parameter's are its bound's; INT-033's review, round 2), else `ty`.
    pub(super) fn element_holder(&mut self, ty: TypeId) -> TypeId {
        if self.is_generic_intersection(ty)
            && let Some(constraint) = self.generic_constraint(ty)
        {
            return constraint;
        }
        ty
    }

    /// The part of the intersection `ty` (of no primitive, and no generic
    /// one) that reads its elements by index ([`Self::indexed_part`]).
    pub(super) fn indexed_part_of(&mut self, ty: TypeId) -> Option<TypeId> {
        if self.array_of_no_primitive(ty).is_some() {
            return None;
        }
        let apparent = self.checker.get_apparent_type_exported(ty);
        // The value's own intersection, which the view refines: a generic
        // one's elements are the generic route's, by the key's name (`o[k]`,
        // which takes such a receiver first: a defence there); but one
        // generic through its variadic tuple alone, which reads by index
        // (`[number, ...U] & { tag?: string }`, INT-091).
        if self.checker.is_generic_object_type(ty) && !self.generic_only_through_tuples(ty) {
            return None;
        }
        let TypeData::Intersection(intersection) = &self.checker.ty(apparent).data else {
            return None;
        };
        // A primitive part (a branded primitive's) is no indexed part. A
        // part past the type limits is the receiver's: its lowering meets
        // the limit (`lower_part_view`).
        let parts = intersection.union_or_intersection.types.to_vec();
        parts.into_iter().find(|part| {
            matches!(
                self.element_kind(*part),
                Ok(Some(
                    ElementKind::Array | ElementKind::MatchArray | ElementKind::Bytes
                ))
            )
        })
    }

    /// The element access `node` of a value of an intersection, through
    /// the view of its part `part` that reads elements by index; by a key
    /// that may name another part's property, through that part's view, by
    /// name ([`Self::named_elements_view`]).
    pub(super) fn lower_part_element(
        &mut self,
        node: Node,
        part: TypeId,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = node.expression(ast);
        if let Some(view) = self.named_elements_view(node)? {
            return self.lower_named_element(node, view, ty);
        }
        self.view_as_part(left, part);
        let (receiver, _) = self.lower_receiver(left)?;
        let index = self.written_index(node.argument_expression(ast), Indexing::ByElement)?;
        let ty = self.access_type(node, ty)?;
        Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
    }

    /// The write `node` of an element of a value of an intersection,
    /// through the view of its part `part` that reads elements by index, or
    /// by name ([`Self::lower_part_element`]).
    pub(super) fn lower_written_part_element(&mut self, node: Node, part: TypeId) -> Step<Written> {
        let ast = self.ast;
        let left = node.expression(ast);
        let (receiver, index) = match self.named_elements_view(node)? {
            Some(view) => self.lower_named_element_parts(node, view)?,
            None => {
                self.view_as_part(left, part);
                let (receiver, _) = self.lower_receiver(left)?;
                let key = node.argument_expression(ast);
                (receiver, self.written_index(key, Indexing::ByElement)?)
            }
        };
        let elem_ty = self.written_type(node)?;
        Ok(Written::Index {
            receiver,
            index,
            elem_ty,
        })
    }

    /// The type a value of the receiver of the element access `node` is
    /// viewed as where its key is no number and every value reads the
    /// property of any name through an index signature, one of them beside
    /// a part that reads elements by index (`x[k]` of a `number[] & { [k:
    /// string]: number }` and a `k: string`, `` `${number}` ``, `` `le${string}` ``,
    /// I-185): the union of the parts that declare the signatures. The back
    /// end reads a property by its name off whatever object the value is,
    /// an array's element and `length` too, as JavaScript does. `None` for
    /// any other access. One look a value and a part.
    fn named_elements_view(&mut self, node: Node) -> Step<Option<TypeId>> {
        let ast = self.ast;
        let receiver = super::expressions::skip_parentheses(ast, node.expression(ast));
        // (The receiver first: a key's type may be of many names.)
        let Some(view) = self
            .expression_facts(receiver)
            .map(|facts| facts.ty)
            .and_then(|ty| self.named_view_of(ty))
        else {
            return Ok(None);
        };
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        Ok((!is_number_key(&self.recorded_type(key)?)).then_some(view))
    }

    /// [`Self::named_elements_view`] of a value of the checker's type `ty`,
    /// whose key is no number.
    pub(super) fn named_view_of(&mut self, ty: TypeId) -> Option<TypeId> {
        // (A generic value's parts are its constraint's.)
        let holder = self.generic_constraint(ty).unwrap_or(ty);
        let string = self.checker.string_type;
        let mut views = Vec::new();
        let mut beside_elements = false;
        for (value, tag) in self.values_of(holder) {
            let part = match self.indexed_part_of(value) {
                None => Some(value),
                Some(elements) => {
                    beside_elements = true;
                    let apparent = self.checker.get_apparent_type_exported(value);
                    let TypeData::Intersection(parts) = &self.checker.ty(apparent).data else {
                        return None;
                    };
                    let parts = parts.union_or_intersection.types.to_vec();
                    parts.into_iter().find(|part| {
                        *part != elements
                            && !self
                                .checker
                                .get_applicable_index_info(*part, string)
                                .is_nil()
                    })
                }
            };
            let Some(part) = part.filter(|_| tag == super::dispatch::Tag::Object) else {
                return None;
            };
            if self
                .checker
                .get_applicable_index_info(part, string)
                .is_nil()
            {
                return None;
            }
            views.push(part);
        }
        beside_elements.then(|| self.checker.get_union_type(&views))
    }

    /// The element access `node` by its key's name, of its receiver viewed
    /// as `view` ([`Self::named_elements_view`]).
    fn lower_named_element(
        &mut self,
        node: Node,
        view: TypeId,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let (receiver, index) = self.lower_named_element_parts(node, view)?;
        let ty = self.access_type(node, ty)?;
        Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
    }

    /// The receiver and the key of [`Self::lower_named_element`]: the
    /// receiver's value refined by `view` with no check, a level above it.
    fn lower_named_element_parts(&mut self, node: Node, view: TypeId) -> Step<(ExprId, ExprId)> {
        let ast = self.ast;
        let left = super::expressions::skip_parentheses(ast, node.expression(ast));
        self.enter(left)?;
        let viewed = self.lower_view_through(left, view);
        self.leave();
        let (receiver, _) = viewed?;
        let index = self.lower_property_key(node.argument_expression(ast))?;
        Ok((receiver, index))
    }

    /// Whether the receiver `left` of an element access is a value of a
    /// type parameter (or of a form over one, `T[K]`, `Column<T>`) whose
    /// bound is no value read by index (an array, a tuple, a string, a
    /// primitive): tsc's `T[K]`, read and written by the key's name on the
    /// value as it is, upstream's own form (`is_generic_index_receiver`,
    /// the erased slot of `indexes_by_name`, D-246). A bound read by index
    /// is read through its view, as a member is.
    pub(super) fn is_generic_element_receiver(&mut self, left: Node) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, left);
        let Some(ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
            return false;
        };
        self.is_generic_element_type(ty)
    }

    /// Whether `ty` is a union each of whose generic members is a type
    /// parameter bounded by one class's instance (`bound_instance`), and
    /// has one.
    fn generic_only_through_class_bounds(&mut self, ty: TypeId) -> bool {
        let TypeData::Union(union) = &self.checker.ty(ty).data else {
            return false;
        };
        let members = union.union_or_intersection.types.to_vec();
        let mut generic = false;
        for member in members {
            if !self.checker.is_generic_object_type(member) {
                continue;
            }
            if self.bound_instance(member).is_none() {
                return false;
            }
            generic = true;
        }
        generic
    }

    /// Whether `ty` is an intersection or a union each of whose generic
    /// parts or members (TypeScript's `isGenericObjectType`) is a tuple,
    /// and has one.
    pub(super) fn generic_only_through_tuples(&mut self, ty: TypeId) -> bool {
        let constituents = match &self.checker.ty(ty).data {
            TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => return false,
        };
        let mut generic = false;
        for constituent in constituents {
            if !self.checker.is_generic_object_type(constituent) {
                continue;
            }
            if !self.checker.is_tuple_type(constituent) {
                return false;
            }
            generic = true;
        }
        generic
    }

    /// [`Self::is_generic_element_receiver`] of a value of the checker's
    /// type `ty`.
    pub(super) fn is_generic_element_type(&mut self, ty: TypeId) -> bool {
        // TypeScript's `isGenericObjectType`: a type parameter, an indexed
        // access over one, or a form over one (an intersection with one, a
        // generic conditional or mapped type), which the tree erases.
        if !self.checker.is_generic_object_type(ty) {
            return false;
        }
        // A tuple of a variadic element (`[number, ...U]`) is generic and
        // reads its elements by index, as every tuple does (INT-091); so
        // does an intersection or a union whose generic parts or members
        // are such tuples (`[number, ...U] & { tag?: string }`, viewed as
        // its tuple, `indexed_view`; `[number, ...U] | [string, ...V]`).
        if self.checker.is_tuple_type(ty) || self.generic_only_through_tuples(ty) {
            return false;
        }
        // So does a union whose generic members are each a type parameter
        // bounded by a class's instance (`T | Set<string>` of a `T extends
        // Set<number>`): its values are the classes' instances, read by the
        // key's names, each dispatched by its class (`bound_instance`).
        if self.generic_only_through_class_bounds(ty) {
            return false;
        }
        // (A utility type over a type parameter, or an intersection with
        // one, is bound by its view, `utility_view`: I-393, I-429; but one
        // whose view tells a primitive from an object, `Partial<T>` of a `T
        // extends string`, is read by the key's name as it is, whichever it
        // is, I-518.)
        let bound = match self.utility_bound(ty) {
            Some(bound) if !self.is_viewed_by_name_only(ty) => bound,
            _ => self.checker.get_base_constraint_of_type(ty),
        };
        if bound.is_nil()
            || self
                .checker
                .ty(bound)
                .flags
                .intersects(TypeFlags::PRIMITIVE)
        {
            return bound.is_nil();
        }
        let apparent = self.checker.get_apparent_type_exported(bound);
        // A bound past the type limits is the read's: the view through
        // the bound meets the limit (`refined_by_bound`).
        let by_index = |lowerer: &mut Self, part: TypeId| {
            matches!(
                lowerer.element_kind(part),
                Ok(Some(
                    ElementKind::Array
                        | ElementKind::MatchArray
                        | ElementKind::Bytes
                        | ElementKind::String
                ))
            )
        };
        let members = match &self.checker.ty(apparent).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![apparent],
        };
        !members.into_iter().any(|member| by_index(self, member))
    }

    /// The element access `node` (`o[k]`) of a value of a type parameter
    /// ([`Self::is_generic_element_receiver`]): the value as it is, by the
    /// key's name, of the checker's type of the read (`O[K]`).
    pub(super) fn lower_generic_element(
        &mut self,
        node: Node,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let (receiver, receiver_ty) = self.lower_generic_receiver(node)?;
        let index = self.lower_property_key(node.argument_expression(ast))?;
        let ty = self.access_type(node, ty)?;
        self.refuse_unread_generic_receiver(node, &receiver_ty, &ty)?;
        self.note_generic_read(node)?;
        Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
    }

    /// The receiver `left` of a type parameter's element, as it is (a union
    /// that holds an intersection with a generic mapped type through its
    /// view, [`reads_objects_by_name`]); one
    /// the checker typed through its error recovery (a placeholder) has no
    /// value to read by name: its error covers the element (INT-026).
    fn lower_generic_receiver(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let left = node.expression(self.ast);
        let ((receiver, receiver_ty), reached) =
            self.reach(|lowerer| lowerer.lower_expression(left))?;
        if receiver_ty == Type::Error {
            return Err(Stop::Covered);
        }
        if !reads_objects_by_name(&receiver_ty) {
            return Ok((receiver, receiver_ty));
        }
        self.view_indexed(left, receiver, receiver_ty, reached)
    }

    /// Refuses the element `node` of type `element` of a generic receiver
    /// of the lowered type `receiver` where the tree reads it in no way
    /// (`validate::element_indexing`): a union of a type parameter's value
    /// and a class's instance (`T | Set<string>` of a `T extends { size:
    /// number }`), and a class's instance at an element no type parameter's
    /// (`T & Set<number>` by `"size" | "has"`), which the validator's
    /// `indexed` reads by name only at a generic element. Refused, as an
    /// element of a union whose values read elements in two ways.
    fn refuse_unread_generic_receiver(
        &mut self,
        node: Node,
        receiver: &Type,
        element: &Type,
    ) -> Step<()> {
        if super::validate::element_indexing(receiver, element).is_none() {
            return Err(self.refuse_union_element(node));
        }
        Ok(())
    }

    /// The write `node` (`o[k] = v`) of an element of a value of a type
    /// parameter, by the key's name, of the checker's type of the target
    /// (TypeScript's write type, `O[K]`).
    pub(super) fn lower_written_generic_element(&mut self, node: Node) -> Step<Written> {
        let ast = self.ast;
        let (receiver, receiver_ty) = self.lower_generic_receiver(node)?;
        let index = self.lower_property_key(node.argument_expression(ast))?;
        let elem_ty = self.written_type(node)?;
        self.refuse_unread_generic_receiver(node, &receiver_ty, &elem_ty)?;
        Ok(Written::Index {
            receiver,
            index,
            elem_ty,
        })
    }

    /// Whether the checker's apparent type of the receiver of the element
    /// access `node` is a union, whose elements `keyed` reads and writes.
    pub(super) fn reads_union_elements(&mut self, node: Node) -> bool {
        let left = node.expression(self.ast);
        let Some(ty) = self
            .expression_facts(super::expressions::skip_parentheses(self.ast, left))
            .map(|facts| facts.ty)
        else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        self.checker.ty(apparent).flags.intersects(TypeFlags::UNION)
    }

    /// The view of the receiver of the element access `node`, of a utility
    /// type over a type parameter (`utility_view`); `None` for another
    /// receiver.
    pub(super) fn receiver_view(&mut self, node: Node) -> Option<TypeId> {
        let left = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        let ty = self.expression_facts(left)?.ty;
        self.utility_view(ty)
    }

    /// Whether the element access `node` reads a union's elements: of a
    /// utility type over a type parameter, by its view (the utility at the
    /// parameter's bound, a union where the bound is one); of any other
    /// value, by the checker's apparent type ([`Self::reads_union_elements`]).
    pub(super) fn reads_viewed_union_elements(&mut self, node: Node) -> bool {
        match self.receiver_view(node) {
            Some(view) => self.checker.ty(view).flags.intersects(TypeFlags::UNION),
            None => self.reads_union_elements(node) || self.reads_no_element(node),
        }
    }

    /// Whether the receiver of the element access `node` is of an array's
    /// type that is a primitive's too (`number & string[]`), which no value
    /// is (`dispatch`'s `array_of_no_primitive`, I-848).
    fn reads_no_element(&mut self, node: Node) -> bool {
        let left = super::expressions::skip_parentheses(self.ast, node.expression(self.ast));
        self.expression_facts(left)
            .map(|facts| facts.ty)
            .is_some_and(|ty| self.array_of_no_primitive(ty).is_some())
    }

    /// Whether the element access `node`, written, writes a union's
    /// elements by value: by the checker's apparent type, of a value no
    /// utility's view reads (one that does is written through its view,
    /// `elements`' `lower_element_receiver`, I-507).
    pub(super) fn writes_union_elements(&mut self, node: Node) -> bool {
        self.receiver_view(node).is_none() && self.reads_union_elements(node)
    }

    /// The element access `node` (`x[k]`) of a value of a union of types
    /// (see the module documentation), of the type `ty` (`None`: the
    /// checker's).
    pub(super) fn lower_element_by_value(
        &mut self,
        node: Node,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = node.expression(ast);
        let key = node.argument_expression(ast);
        let Some(mut groups) = self.element_groups(left)? else {
            return Err(self.refuse_union_element(node));
        };
        // A key that may name a member of a value read by index: one of
        // literals is `lower_member_or_element`'s, taken before (I-167);
        // one beside an index signature is by its name (I-185), and any
        // other is refused.
        if groups
            .iter()
            .any(|group| matches!(group.reading, Reading::Indexed(Indexing::ByElement)))
        {
            if let Some(view) = self.named_elements_view(node)? {
                return self.lower_named_element(node, view, ty);
            }
            self.refuse_member_key(key)?;
        }
        self.read_absent_elements(node, &mut groups)?;
        let ty = self.access_type(node, ty)?;
        if let [group] = groups.as_slice()
            && matches!(group.reading, Reading::Indexed(_))
            && !self.needs_built_in_view(node, group)?
            && self.generic_elements_view(group).is_none()
        {
            let Reading::Indexed(indexing) = group.reading else {
                return Err(self.refuse_kind(node));
            };
            let receiver = self.lower_indexed_receiver(left)?;
            let index = self.written_index(key, indexing)?;
            return Ok((TypedExprKind::IndexAccess { receiver, index }, ty));
        }
        let key_id = self
            .expression_facts(super::expressions::skip_parentheses(ast, key))
            .map(|facts| facts.ty);
        let Some(key_id) = key_id else {
            return Err(self.refuse_kind(node));
        };
        let site = Site {
            node,
            left,
            arguments: vec![super::templates::Argument::Written(key)],
            used: Use::Read,
            ty,
            callee: None,
            held: None,
            optional: false,
        };
        self.dispatch(&site, &groups, &mut |lowerer, group, viewed| {
            // Object literals of no such element (`read_absent_elements`).
            if matches!(group.reading, Reading::Absent) {
                return Ok((TypedExprKind::Undefined, Type::Undefined));
            }
            if matches!(group.reading, Reading::Unreached) {
                return lowerer.unreached_read(node);
            }
            // A defence: a read's branch has its view, and an element's
            // group reads by the key.
            let (Some(receiver), Reading::Indexed(indexing)) = (viewed, group.reading) else {
                return Err(lowerer.refuse_kind(node));
            };
            let Some(held) = lowerer.dispatch_state.held.first().cloned() else {
                return Err(lowerer.refuse_kind(node));
            };
            let index = lowerer.held_index(node, &held, indexing);
            let group_ty = lowerer.element_group_type(group);
            // As the checker types the read: a type parameter's value is
            // indexed through its constraint (an element of a `T extends
            // Uint8Array` is a `number`, not `T[number]`, INT-033).
            let element_ty = lowerer.indexed_type(node, group_ty, key_id)?;
            Ok((
                TypedExprKind::IndexAccess {
                    receiver,
                    index: index?,
                },
                element_ty,
            ))
        })
    }

    /// The type through whose elements the values of `group` read theirs,
    /// where it holds several and one is a value of a type parameter or of a
    /// generic intersection (`U | [number, string]` of a `U extends
    /// string[]`, I-583; `number[] | (T & { e?: number })`, I-187): the union
    /// of each value's own, of a generic one its base constraint, of an
    /// intersection its part that reads elements by index. `None` where the
    /// group holds one value or none that is generic: its type as it is.
    /// One look a value.
    pub(super) fn generic_elements_view(&mut self, group: &Group<'l>) -> Option<TypeId> {
        if group.types.len() < 2 {
            return None;
        }
        let mut generic = false;
        let mut parts = Vec::with_capacity(group.types.len());
        for ty in &group.types {
            let holder = match self.generic_constraint(*ty) {
                Some(constraint) => {
                    generic = true;
                    constraint
                }
                None => *ty,
            };
            parts.push(self.indexed_part_of(holder).unwrap_or(holder));
        }
        generic.then(|| self.checker.get_union_type(&parts))
    }

    /// The checker's type whose elements the branch of `group` reads: of
    /// byte arrays, the prelude's `Uint8Array`, which is what the branch's
    /// view holds (a value of an object type that a byte array is, I-299,
    /// has a byte, a number, there); of any other group, the union of its
    /// values.
    pub(super) fn element_group_type(&mut self, group: &Group<'l>) -> TypeId {
        if matches!(group.test, Test::Bytes)
            && let Some(bytes) = self.byte_array_type()
            && !bytes.is_nil()
        {
            return bytes;
        }
        self.checker.get_union_type(&group.types)
    }

    /// Marks the group of objects read by name of `groups`, the groups of
    /// the values of a union read by the element access `node`, as reading
    /// `undefined` where each of its values is an object literal's type of
    /// no property the key names (one literal type: `(t || {})[0]`, I-557)
    /// and no index signature for it: TypeScript normalizes the literal
    /// against the union's other members, the element's type holding
    /// `undefined` for it (`createUnionOrIntersectionProperty`, D-665 (2),
    /// `dispatch`'s `literal_member_reading`), and JavaScript reads no
    /// property of the literal there.
    fn read_absent_elements(&mut self, node: Node, groups: &mut [Group<'l>]) -> Step<()> {
        if groups
            .iter()
            .flat_map(|group| &group.types)
            .nth(1)
            .is_none()
        {
            return Ok(());
        }
        let key =
            super::expressions::skip_parentheses(self.ast, node.argument_expression(self.ast));
        let Some(key_ty) = self.expression_facts(key).map(|facts| facts.ty) else {
            return Ok(());
        };
        let by_name = |group: &Group<'l>| {
            group.tag == super::dispatch::Tag::Object
                && matches!(group.reading, Reading::Indexed(Indexing::ByName))
        };
        if !groups.iter().any(by_name) {
            return Ok(());
        }
        // The key's names: its literal's, or each of a union of literals
        // (`(t || {})[k]`, `k: 0 | 1`), by the checker's property name of
        // each (`getPropertyNameFromType`).
        let names = match self.member_key(node)? {
            Some((name, _)) => vec![name.name],
            None => {
                let values = match &self.checker.ty(key_ty).data {
                    TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
                    _ => return Ok(()),
                };
                let mut names = Vec::with_capacity(values.len());
                for value in values {
                    if !self.checker.is_type_usable_as_property_name_exported(value) {
                        return Ok(());
                    }
                    names.push(crate::sources::literal_text(
                        &self.checker.get_property_name_from_type_exported(value),
                    ));
                }
                names
            }
        };
        for group in groups.iter_mut() {
            if !by_name(group) {
                continue;
            }
            let mut absent = true;
            for value in &group.types {
                absent = absent
                    && self
                        .indexed_checker_type(
                            *value,
                            key_ty,
                            crate::prelude::AccessFlags::EXPRESSION_POSITION,
                        )
                        .is_none()
                    && names
                        .iter()
                        .all(|name| self.is_literal_absent_member(*value, name));
            }
            if absent {
                group.reading = Reading::Absent;
            }
        }
        Ok(())
    }

    /// Whether the values of the receiver `left` of the element access
    /// `node` write their elements by index one way, on the receiver as it
    /// is: one group of arrays and tuples that needs no view of what a
    /// test proves (a union of regex match arrays does,
    /// [`Self::needs_built_in_view`]).
    fn writes_elements_one_way(&mut self, node: Node, left: Node) -> Step<bool> {
        let groups = self.element_groups(left)?;
        Ok(match groups.as_deref() {
            Some(
                [
                    group @ Group {
                        reading: Reading::Indexed(Indexing::ByElement),
                        ..
                    },
                ],
            ) => !self.needs_built_in_view(node, group)?,
            _ => false,
        })
    }

    /// Whether the one group `group` of a receiver's values is read on the
    /// receiver viewed as what its test proves (`dispatch`'s
    /// `built_in_view`, through the dispatch's held receiver): arrays whose
    /// union the tree reads no element of as it is, a regex match array
    /// beside other arrays (`string[] | RegExpMatchArray`, INT-120). (A
    /// group joined by a value of an object type is beside the group of
    /// such objects, `join_built_in_values`: never one alone.)
    fn needs_built_in_view(&mut self, node: Node, group: &Group<'l>) -> Step<bool> {
        if !matches!(group.test, Test::Array) || group.types.len() < 2 {
            return Ok(false);
        }
        let union = self.checker.get_union_type(&group.types);
        let viewed = self.lower_type_at(union, node)?;
        Ok(match viewed.peel() {
            // (Of an array that `instanceof` narrowed too, its part: `RegExpMatchArray &
            // Uint8Array`.)
            Type::Union(members) => members.iter().any(|member| match member.peel() {
                Type::Intersection(parts) => parts.iter().any(Type::is_regexp_match_array),
                _ => member.is_regexp_match_array(),
            }),
            _ => false,
        })
    }

    /// The write `node` (`x[k] = v`) of an element of a value of a union
    /// of types: where its values read their elements one way (an array's
    /// and a tuple's by index, an object's by name) and the receiver as it
    /// is reads them, on it, the element of the checker's type of the
    /// target (TypeScript's write type); where they write them in more than
    /// one way (`number[] | Uint8Array`, which `typeof` does not tell
    /// apart; `string[] | { [k: number]: string }`, I-299), or arrays the
    /// tree reads through what their test proves (`string[] |
    /// RegExpMatchArray`) or through what they are assignable to (`(T & {
    /// e?: number }) | number[]`, [`Self::generic_elements_view`]), the
    /// groups of [`Self::write_by_element`]. A string's alone, which
    /// TypeScript does not let a program write, is refused; beside another
    /// kind (a string that a `{ [k: number]: string }` admits), its write
    /// throws, as JavaScript's in strict code does
    /// ([`Self::write_by_element`]).
    pub(super) fn lower_written_element_by_value(&mut self, node: Node) -> Step<WriteRoute<'l>> {
        let ast = self.ast;
        let left = node.expression(ast);
        let key = node.argument_expression(ast);
        let Some(groups) = self.element_groups(left)? else {
            return Err(self.refuse_union_element(node));
        };
        if let [group] = groups.as_slice()
            && !self.needs_built_in_view(node, group)?
            && self.generic_elements_view(group).is_none()
        {
            let Reading::Indexed(indexing) = group.reading else {
                return Err(self.refuse_union_element(node));
            };
            let receiver = self.lower_indexed_receiver(left)?;
            let index = self.written_index(key, indexing)?;
            let elem_ty = self.written_type(node)?;
            return Ok(WriteRoute::Store(Written::Index {
                receiver,
                index,
                elem_ty,
            }));
        }
        if groups
            .iter()
            .any(|group| !matches!(group.reading, Reading::Indexed(_)))
        {
            return Err(self.refuse_union_element(node));
        }
        Ok(WriteRoute::ByElement(groups))
    }

    /// The write of the value held in `assigned` to the element `target`
    /// whose groups are `groups` ([`WriteRoute::ByElement`]), its receiver
    /// and its key held by `member_writes`, after `stmts`, at the current
    /// level: the receiver held as a dispatch holds it (`#member_n`, a
    /// type parameter's value viewed through its bound), then the chain
    /// `if (<test of the first group>) { (#member_n as <its view>)[k] =
    /// #assigned_n } else { … }`, the last group's write untested (the
    /// tests and views a read of the element takes, `dispatch`'s `Test`
    /// and `built_in_view`).
    pub(super) fn write_by_element(
        &mut self,
        target: Node,
        groups: &[Group<'l>],
        assigned: &Temporary,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<()> {
        let elem_ty = self.written_type(target)?;
        let site = Site {
            node: target,
            left: target.expression(self.ast),
            arguments: Vec::new(),
            used: Use::Read,
            ty: elem_ty.clone(),
            callee: None,
            held: None,
            optional: false,
        };
        let (held, receiver) = self.hold_receiver(&site, span)?;
        stmts.extend(held);
        let write = ElementWrite {
            target,
            receiver: &receiver,
            assigned,
            elem_ty: &elem_ty,
            span,
        };
        let statement = self.element_write_chain(&write, groups)?;
        stmts.push(statement);
        Ok(())
    }

    /// The chain of the writes of `groups`, at the current level: the
    /// first group's write where its test holds, the rest's otherwise; the
    /// last group's untested.
    fn element_write_chain(
        &mut self,
        write: &ElementWrite<'_>,
        groups: &[Group<'l>],
    ) -> Step<StmtId> {
        let target = write.target;
        let Some((first, rest)) = groups.split_first() else {
            // A defence: an element's write has a group at least.
            return Err(self.refuse_kind(target));
        };
        if rest.is_empty() {
            return self.element_group_write(write, first, Proof::Types);
        }
        self.enter(target)?;
        let built = self
            .group_test(target, write.receiver.temporary(), first)
            .and_then(|condition| {
                let then_block = self.element_write_block(write, |lowerer| {
                    lowerer.element_group_write(write, first, Proof::Test)
                })?;
                let else_block = self.element_write_block(write, |lowerer| {
                    lowerer.element_write_chain(write, rest)
                })?;
                Ok((condition, then_block, else_block))
            });
        self.leave();
        let (condition, then_block, else_block) = built?;
        self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: Some(else_block),
            },
            write.span,
        )
    }

    /// The block of the one statement `build` builds, at the current
    /// level, the statement a level below it.
    fn element_write_block(
        &mut self,
        write: &ElementWrite<'_>,
        build: impl FnOnce(&mut Self) -> Step<StmtId>,
    ) -> Step<StmtId> {
        self.enter(write.target)?;
        let built = build(self);
        self.leave();
        self.push_stmt(TypedStmtKind::Block(vec![built?]), write.span)
    }

    /// The write of the held value to the element on the held receiver
    /// viewed as `group`'s values, as `proof` proves, at the current level:
    /// `AssignIndex`, its receiver's view, its index and its value a level
    /// below it.
    fn element_group_write(
        &mut self,
        write: &ElementWrite<'_>,
        group: &Group<'l>,
        proof: Proof,
    ) -> Step<StmtId> {
        let target = write.target;
        let span = write.span;
        // A defence: an element's groups read it by a key (`lower_written_element_by_value`).
        let Reading::Indexed(indexing) = group.reading else {
            return Err(self.refuse_kind(target));
        };
        // A string's element, which JavaScript's strict code does not let a
        // program write (a string's elements are read-only, and it takes no
        // property): a `TypeError`, after the value.
        if group.tag == super::dispatch::Tag::String {
            return self.throw_type_error(target, STRING_ELEMENT_WRITE.to_owned());
        }
        let receiver = self.group_receiver_view(target, span, write.receiver, (group, proof))?;
        // A byte array stores a number (JavaScript's ToNumber of the
        // value, then its byte): a value of a wider type that the byte
        // array's group admits (one held at `{ [k: number]: string |
        // number }`, I-299) is converted as `+` converts it.
        let bytes = matches!(group.test, Test::Bytes);
        let converted = bytes && !holds_numbers_alone(&write.assigned.ty);
        self.enter(target)?;
        let built = self
            .written_index(target.argument_expression(self.ast), indexing)
            .and_then(|index| {
                let read = self.read_temporary(span, write.assigned)?;
                let value = if converted {
                    self.push_expr(
                        TypedExprKind::Unary {
                            op: UnOp::Pos,
                            operand: read,
                        },
                        span,
                        Type::Number,
                    )?
                } else {
                    read
                };
                Ok((index, value))
            });
        self.leave();
        let (index, value) = built?;
        let elem_ty = if bytes {
            Type::Number
        } else {
            write.elem_ty.clone()
        };
        self.push_stmt(
            TypedStmtKind::AssignIndex {
                receiver,
                index,
                value,
                elem_ty,
            },
            span,
        )
    }

    /// The receiver `left` of an element read on it as it is, or, where
    /// its values hold an intersection, viewed as the parts that read
    /// elements ([`indexed_view`], a level above it: I-169); one the
    /// checker typed through its error recovery (a placeholder, INT-026)
    /// has no value to read an element of: its error covers the read.
    fn lower_indexed_receiver(&mut self, left: Node) -> Step<ExprId> {
        let ((receiver, receiver_ty), reached) =
            self.reach(|lowerer| lowerer.lower_receiver(left))?;
        if receiver_ty == Type::Error {
            return Err(Stop::Covered);
        }
        Ok(self.view_indexed(left, receiver, receiver_ty, reached)?.0)
    }

    /// The receiver `receiver` of an element read, `left` lowered at the
    /// current level to the type `ty` with `reached` levels below it, viewed
    /// as what its values read elements as ([`indexed_view`]), a level above
    /// it; as it is where its type reads them. Gives its type too.
    fn view_indexed(
        &mut self,
        left: Node,
        receiver: ExprId,
        ty: Type,
        reached: u32,
    ) -> Step<(ExprId, Type)> {
        let Some(view) = indexed_view(&ty) else {
            return Ok((receiver, ty));
        };
        self.sink(left, reached, 1)?;
        let viewed = self.refinement(left, ty, view)?;
        let span = self.span(left)?;
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value: receiver,
                target_ty: viewed.clone(),
                check: None,
            },
            span,
            viewed.clone(),
        )?;
        Ok((cast, viewed))
    }

    /// The index of an element read `indexing`'s way by the key `key` as
    /// written: by index, a number as it is and any other key by its name
    /// ([`Self::lower_key_index`]); by name, its property name.
    /// A key that may name a member is refused: a read's is taken before
    /// (`lower_member_or_element`, I-167), a write's is INT-034's (I-181, D-273).
    fn written_index(&mut self, key: Node, indexing: Indexing) -> Step<ExprId> {
        let written = super::expressions::skip_parentheses(self.ast, key);
        let key_ty = self.recorded_type(written)?;
        match indexing {
            Indexing::ByElement if is_number_key(&key_ty) => Ok(self.lower_expression(key)?.0),
            Indexing::ByElement => {
                self.refuse_member_key(key)?;
                self.lower_key_index(key, &key_ty)
            }
            Indexing::ByName => self.lower_property_key(key),
        }
    }

    /// The index of an element read `indexing`'s way by the key held in
    /// `held`, at the current level: by index, a number as it is and any
    /// other key by its name; by name, its name (a number's by
    /// JavaScript's ToString).
    /// The index is a child of the element read built at the current
    /// level: a level below it, as `key_index` measures its own sequence
    /// (round 7).
    fn held_index(&mut self, node: Node, held: &Temporary, indexing: Indexing) -> Step<ExprId> {
        let span = self.span(node)?;
        if indexing == Indexing::ByElement && !is_number_key(&held.ty) {
            return self.held_key_index(node, held);
        }
        self.enter(node)?;
        let index = match indexing {
            Indexing::ByElement => self.read_temporary(span, held),
            Indexing::ByName if is_string_key(&held.ty) => self.read_temporary(span, held),
            Indexing::ByName => self
                .enter(node)
                .and_then(|()| {
                    let read = self.read_temporary(span, held);
                    self.leave();
                    read
                })
                .and_then(|read| {
                    self.push_expr(
                        TypedExprKind::IntrinsicCall {
                            kind: Intrinsic::ToString,
                            args: vec![read],
                        },
                        span,
                        Type::String,
                    )
                }),
        };
        self.leave();
        index
    }

    /// Refuses the key `key` of an element read by index where its values
    /// may name a member, not only an element (`"length" | 0`: JavaScript
    /// reads the member by its name): a read by such a key of literals is
    /// `lower_member_or_element`'s, taken before (I-167); a write is
    /// INT-034's (I-181, D-273), and a key of no literals beside an index
    /// signature is read by its name before ([`Self::named_elements_view`],
    /// I-185).
    pub(super) fn refuse_member_key(&mut self, key: Node) -> Step<()> {
        let written = super::expressions::skip_parentheses(self.ast, key);
        // A number (a branded one too, `number & { __brand?: "idx" }`,
        // whose checker flags no number) indexes as it is.
        if is_number_key(&self.recorded_type(written)?) || self.key_names_elements_only(written) {
            return Ok(());
        }
        let text = self.recorded_text(written);
        Err(self.refuse(key, &format!("an element index of type `{text}`")))
    }

    /// Whether every value of the key `key` (by the checker's type of it, a
    /// type parameter's by its constraint) names an element, or no
    /// property, of an array, a tuple or a string ([`Self::names_element`]).
    pub(super) fn key_names_elements_only(&mut self, key: Node) -> bool {
        let Some(ty) = self.key_value_type(key) else {
            return false;
        };
        self.values_name_elements_only(ty)
    }

    /// Whether every value of the key type `key_type` (a type parameter's
    /// by its constraint) names an element, or no property, of an array,
    /// a tuple or a string ([`Self::key_names_elements_only`] of a type).
    pub(super) fn key_type_names_elements_only(&mut self, key_type: TypeId) -> bool {
        let ty = if self
            .checker
            .ty(key_type)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            let constraint = self.checker.get_base_constraint_of_type(key_type);
            if constraint.is_nil() {
                return false;
            }
            constraint
        } else {
            key_type
        };
        self.values_name_elements_only(ty)
    }

    /// Whether each member of `ty` names an element ([`Self::names_element`]).
    fn values_name_elements_only(&mut self, ty: TypeId) -> bool {
        let members = match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        members.into_iter().all(|member| self.names_element(member))
    }

    /// Whether the checker's type of the key `key` is a type parameter's.
    pub(super) fn is_type_parameter_key(&self, key: Node) -> bool {
        self.expression_facts(key).is_some_and(|facts| {
            self.checker
                .ty(facts.ty)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        })
    }

    /// The checker's type of the values of the key `key`: of a type
    /// parameter, its constraint's (`k: K`, `K extends "length" | 0`);
    /// `None` where the check recorded none, or the parameter has no
    /// constraint.
    fn key_value_type(&mut self, key: Node) -> Option<TypeId> {
        let ty = self.expression_facts(key)?.ty;
        if !self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return Some(ty);
        }
        let constraint = self.checker.get_base_constraint_of_type(ty);
        (!constraint.is_nil()).then_some(constraint)
    }

    /// Whether a key's value of the type `member` names an element, or no
    /// property, of an array, a tuple or a string: a number (or `never`),
    /// a string that is a number's canonical name (`"1"`, `"1.5"`, a string
    /// enum's member of such a value), or a number's template (`` `${number}`
    /// ``), whose other values (`"01"`) name no property of such a value;
    /// and the checker's error type, the placeholder of what an error
    /// covers (INT-026), as `is_number_key` takes it.
    pub(super) fn names_element(&mut self, member: TypeId) -> bool {
        if self.checker.is_error_type(member) {
            return true;
        }
        let data = self.checker.ty(member);
        if data
            .flags
            .intersects(TypeFlags::NUMBER_LIKE | TypeFlags::NEVER)
        {
            return true;
        }
        match &data.data {
            // `${number}` alone: another template's values may name a
            // member. A defence: the checker admits another template as an
            // element's key only where a part reads names through an index
            // signature (`le${string}` of a `number[] & { [k: string]:
            // number }`), which `refuse_named_by_other_part` refuses before.
            TypeData::TemplateLiteral(template) => {
                member == self.checker.numeric_string_type
                    || (template.texts.iter().all(String::is_empty)
                        && matches!(template.types.as_ref(), [only] if *only == self.checker.number_type))
            }
            TypeData::Literal(literal) => matches!(
                literal.value.as_ref(),
                Some(crate::prelude::LiteralValue::String(value))
                    if crate::prelude::is_numeric_literal_name(&crate::sources::literal_text(value))
            ),
            _ => false,
        }
    }

    /// The names a key of the element access `node` gives, where its values
    /// may name a member of a value read by index as well as an element
    /// (`xs[k]`, `k: "length" | 0`, a string enum of both, a `keyof` of
    /// such literals): the receiver's values read elements by index, and
    /// the key's type is a union of numbers, numbers' canonical names
    /// (`"0"`), `${number}` and strings that are no number's canonical
    /// name, one of them at least, each a member's name (`"length"`).
    /// `None` for any other key, which its route reads or refuses.
    pub(super) fn member_key_names(&mut self, node: Node) -> Step<Option<KeyNames>> {
        let ast = self.ast;
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        if let Some(names) = self.number_names_by_class(node.expression(ast), key)? {
            return Ok(Some(names));
        }
        let Some(names) = self.key_names(key) else {
            return Ok(None);
        };
        // (A key of a type parameter of one name, whose read TypeScript
        // types as the indexed access of the type parameter (`T[K]`), is
        // read by its name on values read by class alone, I-400, through
        // their interfaces, I-442, or on a primitive's brand or an
        // intersection with a value read by index, I-851.)
        if names.one_of_type_parameter {
            let left = node.expression(ast);
            if self.names_read_by_class(left, &names)
                || self.names_read_through_interfaces(left, &names)
            {
                return Ok(Some(names));
            }
            let by_index = self.reads_by_index(left)?;
            return Ok(self
                .names_read_beside_elements(left, &names, by_index)
                .then_some(names));
        }
        let by_index = self.reads_by_index(node.expression(ast))?;
        if by_index == Some(true) {
            return Ok(Some(names));
        }
        // Names of members alone, each read through the interface of the
        // global scope its values are of (a built-in's: `typeof m[k]` of a
        // `Map`, `k: "get" | "has"`, I-270), which no value reads by name.
        let left = node.expression(ast);
        if self.names_read_through_interfaces(left, &names) {
            return Ok(Some(names));
        }
        Ok((self.names_read_by_class(left, &names)
            || self.names_read_beside_elements(left, &names, by_index)
            || self.names_read_beside_type_parameter(left, &names))
        .then_some(names))
    }

    /// Whether the receiver `left` is of a union with a type parameter (`T |
    /// I`) or a type over one (`Readonly<T>`, `T["v"]`, I-3147), whose values
    /// the tree reads by a key in no one way: such a value may be any object,
    /// an array among them. (A generic tuple is read by index, and an
    /// intersection with a mapped type through a view, I-613.)
    pub(super) fn is_union_with_type_parameter(&mut self, left: Node) -> bool {
        let receiver = super::expressions::skip_parentheses(self.ast, left);
        let recorded = self.expression_facts(receiver).map(|facts| facts.ty);
        recorded.is_some_and(|ty| self.is_type_parameter_union(ty))
    }

    /// [`Self::is_union_with_type_parameter`] of a value of the checker's
    /// type `ty`.
    pub(super) fn is_type_parameter_union(&mut self, ty: TypeId) -> bool {
        let TypeData::Union(union) = &self.checker.ty(ty).data else {
            return false;
        };
        let members = union.union_or_intersection.types.to_vec();
        members.into_iter().any(|member| {
            !self.has_mapped_part(member)
                && self.checker.is_generic_object_type(member)
                && !self.checker.is_tuple_type(member)
        })
    }

    /// Whether the key's names `names` are names of members alone of a union
    /// with a type parameter (`m[k]` of an `m: T | I`, `k: "size" | "has"`,
    /// I-601; beside a built-in or a class, I-600, I-597), each read of it as
    /// its property access reads it (`m.size`). As many lookups as the names.
    fn names_read_beside_type_parameter(&mut self, left: Node, names: &KeyNames) -> bool {
        names.elements.is_empty()
            && self.is_union_with_type_parameter(left)
            && names.members.iter().all(|(name, _)| {
                self.member_groups(left, name, Use::Read)
                    .is_some_and(|groups| {
                        groups.iter().all(|group| {
                            matches!(
                                group.reading,
                                Reading::Class(_)
                                    | Reading::Field
                                    | Reading::Interface(_)
                                    | Reading::Part { .. }
                                    | Reading::Absent
                            )
                        })
                    })
            })
    }

    /// Whether some value of the receiver `left` reads its elements by
    /// index; `None` where the receiver has no element groups.
    fn reads_by_index(&mut self, left: Node) -> Step<Option<bool>> {
        Ok(self.element_groups(left)?.map(|groups| {
            groups
                .iter()
                .any(|group| matches!(group.reading, Reading::Indexed(Indexing::ByElement)))
        }))
    }

    /// Whether the key's names `names` of an access of the receiver `left`
    /// are one name of a type parameter's key (`K extends "size"`) that
    /// `left`'s values read through their interfaces, not by class: the
    /// read is at the access's base constraint (I-442), which the read's
    /// route and a chain that ends in it type it by.
    pub(super) fn is_read_at_constraint(&mut self, left: Node, names: &KeyNames) -> bool {
        names.one_of_type_parameter && !self.names_read_by_class(left, names)
    }

    /// Whether a write by the key of the element access `node`, of a type
    /// parameter's one name `names` read at the access's constraint
    /// ([`Self::is_read_at_constraint`]), writes that member as the store
    /// does (I-470): the receiver's values read elements by index one way
    /// (an array's, a tuple's: `write_by_key_name`'s), and the member is
    /// no read-only property (`isReadonlySymbol`: a `Uint8Array`'s
    /// `length`, a getter, which JavaScript does not write; TypeScript
    /// checks no read-only member written by such a key).
    /// As many lookups as the key's names (one).
    pub(super) fn writes_at_constraint(&mut self, node: Node, names: &KeyNames) -> Step<bool> {
        let left = node.expression(self.ast);
        if !self.writes_elements_one_way(node, left)? {
            return Ok(false);
        }
        let Some(receiver_ty) = self
            .expression_facts(super::expressions::skip_parentheses(self.ast, left))
            .map(|facts| facts.ty)
        else {
            return Ok(false);
        };
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        Ok(names.members.iter().all(|(name, _)| {
            let property = self
                .checker
                .get_property_of_type_exported(apparent, &crate::sources::port_text(name));
            !property.is_nil() && !self.checker.is_readonly_symbol_exported(property)
        }))
    }

    /// Whether the element access `node` that ends an optional chain
    /// (`t?.[k]`) is read at its base constraint
    /// ([`Self::is_read_at_constraint`]), as its route reads it once the
    /// chain's `?.` let its receiver's present values pass: a key of a type
    /// parameter of one name that those values read through their
    /// interfaces. As many lookups as the key's names (one).
    pub(super) fn chain_end_read_at_constraint(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != crate::prelude::SyntaxKind::ElementAccessExpression
            || self
                .expression_facts(node)
                .and_then(|facts| facts.symbol)
                .is_some()
        {
            return false;
        }
        let left = node.expression(ast);
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let Some(receiver_ty) = self
            .expression_facts(super::expressions::skip_parentheses(ast, left))
            .map(|facts| facts.ty)
        else {
            return false;
        };
        let present = self.checker.get_non_nullable_type(receiver_ty);
        let Some(names) = self.key_names(key) else {
            return false;
        };
        names.one_of_type_parameter
            && names.elements.is_empty()
            && names.members.iter().all(|(name, _)| {
                self.member_groups_of(present, name, Use::Read)
                    .is_some_and(|groups| {
                        groups.iter().all(|group| {
                            matches!(group.reading, Reading::Interface(_) | Reading::Method(_))
                        })
                    })
            })
    }

    /// Whether the key's names `names` are names of members alone, each
    /// read through the interface of the global scope the receiver
    /// `left`'s values are of (a built-in's: `typeof m[k]` of a `Map`, `k:
    /// "get" | "has"`, I-270; of a `K extends "get"`, I-442), which no
    /// value reads by name. As many lookups as the names.
    fn names_read_through_interfaces(&mut self, left: Node, names: &KeyNames) -> bool {
        names.elements.is_empty()
            && names.members.iter().all(|(name, _)| {
                self.member_groups(left, name, Use::Read)
                    .is_some_and(|groups| {
                        groups.iter().all(|group| {
                            matches!(group.reading, Reading::Interface(_) | Reading::Method(_))
                        })
                    })
            })
    }

    /// Whether the key's names `names` are names of members alone, each
    /// read in a way a dispatch knows, that the by-name element read of an
    /// object does not hold: of a branded primitive's brand (`x[k]` of a
    /// `string & { __brand: "id" }`, `K extends "__brand"`, I-851), alone or
    /// beside other values, of a value that reads elements by index
    /// (`string[] & { tag?: number }`), or of one that reads none (`x[k]` of
    /// a `NumberConstructor`, `k: "isInteger" | "isFinite"`, INT-131). Which
    /// of these a receiver holds no name decides, so the names of another
    /// are not looked up; of one of them, as many lookups as the names and
    /// its built-in constructors make pairs. `by_index` is
    /// [`Self::reads_by_index`]'s answer.
    fn names_read_beside_elements(
        &mut self,
        left: Node,
        names: &KeyNames,
        by_index: Option<bool>,
    ) -> bool {
        if !names.elements.is_empty() || self.is_generic_element_receiver(left) {
            return false;
        }
        let values = self.receiver_values(left).unwrap_or_default();
        let holds_primitive = values
            .iter()
            .any(|(_, tag)| *tag != super::dispatch::Tag::Object);
        let mut constructors = Vec::new();
        if by_index.is_none() {
            for (value, _) in values {
                if self.is_static_built_in(value) {
                    constructors.push(value);
                }
            }
        }
        if !holds_primitive && by_index != Some(true) && constructors.is_empty() {
            return false;
        }
        let mut beside = false;
        // Whether a value reads a built-in's function, which no by-name
        // element read finds.
        let mut own = false;
        for (name, _) in &names.members {
            let Some(groups) = self.member_groups(left, name, Use::Read) else {
                return false;
            };
            if !groups.iter().all(|group| {
                matches!(
                    group.reading,
                    Reading::Interface(_)
                        | Reading::Method(_)
                        | Reading::Field
                        | Reading::Part { .. }
                        | Reading::Own { .. }
                        | Reading::Absent
                        | Reading::Unreached
                )
            }) {
                return false;
            }
            beside |= groups
                .iter()
                .any(|group| group.tag != super::dispatch::Tag::Object);
            for value in &constructors {
                own |= self
                    .member_groups_of(*value, name, Use::Read)
                    .is_some_and(|groups| {
                        groups
                            .iter()
                            .any(|group| matches!(group.reading, Reading::Own { .. }))
                    });
            }
        }
        beside || by_index.unwrap_or(own)
    }

    /// Whether a value of the type `ty` may be a built-in of static dispatch
    /// (a `NumberConstructor`, `Console`), whose functions are no fields of
    /// an object: `ty` itself, a part of it, or a base of either. Each type
    /// is looked at once.
    fn is_static_built_in(&mut self, ty: TypeId) -> bool {
        let mut pending = vec![self.checker.get_apparent_type_exported(ty)];
        let mut seen: rustc_hash::FxHashSet<TypeId> = rustc_hash::FxHashSet::default();
        while let Some(t) = pending.pop() {
            if !seen.insert(t) {
                continue;
            }
            if let TypeData::Intersection(parts) = &self.checker.ty(t).data {
                pending.extend(parts.union_or_intersection.types.iter().copied());
            } else if let Some(entry) = self.interface_entry_of(t) {
                if super::members::PropertyRead::of(entry)
                    == Some(super::members::PropertyRead::Constant)
                {
                    return true;
                }
                pending.extend(self.checker.get_base_types(t));
            }
        }
        false
    }

    /// Whether the receiver `left`'s values read each of the key's names
    /// `names` by class (`u[k]` of an `A | B`, `k: "x" | "y"`, I-376; of a
    /// `K extends "x"`, I-400): each name's groups are the dispatch's, a
    /// class's instances told apart by `instanceof` (`Reading::Class`)
    /// among them, the others read as their property access reads them. A
    /// name some value reads in no way the dispatch knows, or as an
    /// element, is the routes' after. As many lookups as the names.
    fn names_read_by_class(&mut self, left: Node, names: &KeyNames) -> bool {
        // (A type parameter's value, `T extends A | B`, reads elements by
        // the key's name, `lower_generic_element`, as the read's route
        // takes it first: no dispatch over its bound's classes.)
        names.elements.is_empty()
            && !self.is_generic_element_receiver(left)
            && names.members.iter().all(|(name, _)| {
                self.member_groups(left, name, Use::Read)
                    .is_some_and(|groups| {
                        groups
                            .iter()
                            .any(|group| matches!(group.reading, Reading::Class(_)))
                            && groups.iter().all(|group| {
                                matches!(
                                    group.reading,
                                    Reading::Class(_)
                                        | Reading::Field
                                        | Reading::Interface(_)
                                        | Reading::Part { .. }
                                        | Reading::Absent
                                )
                            })
                    })
            })
    }

    /// The names of the key `key`'s values where a number among them names
    /// a member of the receiver `left`'s values, each read by class (`u[k]`
    /// of an `A | B` of a member `0`, `k: 0 | "x"`, or of a `K extends 0`,
    /// I-445): JavaScript reads the property of the number's name, its
    /// canonical text (`getPropertyNameFromType`), so each number is the
    /// member of that name, as each string is, a number's name (`"0"`) among
    /// them; `None` for a key of no number, or of another value (`number`,
    /// `${number}`), or a receiver some value of which reads elements by
    /// index (an array's numbers are its elements, the routes') or a name in
    /// another way ([`Self::names_read_by_class`],
    /// [`Self::names_read_beside_type_parameter`], I-3147). One lookup per
    /// name.
    pub(super) fn number_names_by_class(
        &mut self,
        left: Node,
        key: Node,
    ) -> Step<Option<KeyNames>> {
        let Some(ty) = self.key_value_type(key) else {
            return Ok(None);
        };
        let union = matches!(&self.checker.ty(ty).data, TypeData::Union(_));
        let values = match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            // (A key of one number literal's type is read by the property
            // the checker resolved, `members`: only a type parameter's.)
            TypeData::Literal(_) if self.is_type_parameter_key(key) => vec![ty],
            _ => return Ok(None),
        };
        let mut names = KeyNames {
            members: Vec::new(),
            elements: Vec::new(),
            one_of_type_parameter: !union,
        };
        let mut numbered = false;
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for value in values {
            let name = match &self.checker.ty(value).data {
                TypeData::Literal(literal) => match literal.value.as_ref() {
                    Some(crate::prelude::LiteralValue::String(text)) => {
                        let text = crate::sources::literal_text(text);
                        numbered |= crate::prelude::is_numeric_literal_name(&text);
                        text
                    }
                    Some(crate::prelude::LiteralValue::Number(_)) => {
                        numbered = true;
                        crate::sources::literal_text(
                            &self.checker.get_property_name_from_type_exported(value),
                        )
                    }
                    _ => return Ok(None),
                },
                _ => return Ok(None),
            };
            if seen.insert(name.clone()) {
                names.members.push((name, value));
            }
        }
        if !numbered {
            return Ok(None);
        }
        let Some(values) = self.receiver_values(left) else {
            return Ok(None);
        };
        for (value, _) in values {
            match self.element_kind(value) {
                Ok(Some(kind)) if matches!(kind.indexing(), Indexing::ByElement) => {
                    return Ok(None);
                }
                Ok(_) => {}
                Err(limit) => {
                    let span = self.span(left)?;
                    return Err(Stop::Failed(limit.into_failure(Some(span))));
                }
            }
        }
        Ok((self.names_read_by_class(left, &names)
            || self.names_read_beside_type_parameter(left, &names))
        .then_some(names))
    }

    /// The names of the values of the key `key` (by the checker's type of
    /// it), where it is a union of names of elements and of members, one
    /// member's at least ([`Self::member_key_names`]).
    pub(super) fn key_names(&mut self, key: Node) -> Option<KeyNames> {
        let ty = self.key_value_type(key)?;
        let members = match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            // A key of a type parameter whose bound is one string literal
            // (`k: K`, `K extends "m"`, I-400): every value of it is that
            // name, which no route of a key of one literal type reads (the
            // access has no property the checker resolved).
            TypeData::Literal(_) if self.is_type_parameter_key(key) => vec![ty],
            _ => return None,
        };
        let one_of_type_parameter = !matches!(&self.checker.ty(ty).data, TypeData::Union(_));
        let mut names = KeyNames {
            members: Vec::new(),
            elements: Vec::new(),
            one_of_type_parameter,
        };
        // The members' names seen, each looked up once: linear in the key's
        // values.
        let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for member in members {
            if self.names_element(member) {
                names.elements.push(member);
                continue;
            }
            let TypeData::Literal(literal) = &self.checker.ty(member).data else {
                return None;
            };
            let Some(crate::prelude::LiteralValue::String(value)) = literal.value.as_ref() else {
                return None;
            };
            let name = crate::sources::literal_text(value);
            if seen.insert(name.clone()) {
                names.members.push((name, member));
            }
        }
        (!names.members.is_empty()).then_some(names)
    }

    /// The read `node` (`xs[k]`) of a value read by index, by a key whose
    /// values may name a member as well as an element (`names`, I-167), of
    /// the type `ty` (`None`: the checker's): JavaScript reads the property
    /// of the key's name, so the key's name is tested and the member or
    /// the element read: `Sequence { const #member_n = xs; const #key_n =
    /// ToString(k); } #key_n === "length" ? <xs.length> : <xs[i]>`, where
    /// `i` is the number whose canonical name the key's name is (`NaN`
    /// for none, as `lower_key_index`'s), each read as the receiver's
    /// values read it (`dispatch`'s groups and views on the held receiver,
    /// a union's decided by its tag in the branch). Every member is decided
    /// before anything is lowered: one that is no read the lowering knows
    /// is refused, and a method read off a value where the read is more
    /// than tested (`function_values`, INT-052; INT-054).
    pub(super) fn lower_member_or_element(
        &mut self,
        node: Node,
        names: KeyNames,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = node.expression(ast);
        let key = node.argument_expression(ast);
        // (Names of members alone read no element, I-270.)
        let element_groups = if names.elements.is_empty() {
            Vec::new()
        } else {
            match self.element_groups(left)? {
                Some(groups) => groups,
                None => return Err(self.refuse_union_element(node)),
            }
        };
        let receiver_ty = self
            .expression_facts(super::expressions::skip_parentheses(ast, left))
            .map(|facts| facts.ty);
        let Some(receiver_ty) = receiver_ty else {
            return Err(self.refuse_kind(node));
        };
        let mut members = Vec::with_capacity(names.members.len());
        for (name, key_ty) in &names.members {
            let Some(groups) = self.member_groups(left, name, Use::Read) else {
                return Err(self.refuse_named_member(node, name));
            };
            let groups = if self.is_only_tested(node) {
                groups
            } else {
                self.methods_by_name(groups, name)
            };
            let read_ty = self.indexed_type(node, receiver_ty, *key_ty)?;
            members.push(KeyedMember {
                name: Ident {
                    name: name.clone(),
                    span: self.span(key)?,
                },
                key_ty: *key_ty,
                groups,
                ty: read_ty,
            });
        }
        // A method read as a value (`xs[k]`, `k: "length" | "push"`) is
        // lowered where the read is only tested (`function_values`,
        // INT-052).
        if members.iter().any(|member| {
            member
                .groups
                .iter()
                .any(|group| matches!(group.reading, Reading::Method(_)))
        }) && !self.is_only_tested(node)
        {
            return Err(self.refuse_method_value(node));
        }
        // A class's method read as a value: JavaScript's unbound method,
        // refused as its read by name is (`read_by_groups`, D-433).
        if let Some((owner, method)) = members.iter().find_map(|member| {
            member.groups.iter().find_map(|group| match &group.reading {
                // (A built-in's method only tested is its function that
                // throws: `is_tested_builtin_method`.)
                Reading::Class(
                    class_member @ super::classes::ClassMember {
                        owner,
                        kind: super::classes::ClassMemberKind::Method(method, _),
                        ..
                    },
                ) if !self.is_tested_builtin_method(node, class_member) => Some((*owner, *method)),
                _ => None,
            })
        }) {
            return Err(self.refuse_class_method_value(node, &owner.name, method));
        }
        let element = if names.elements.is_empty() {
            None
        } else {
            let key_ty = self.checker.get_union_type(&names.elements);
            Some((key_ty, self.indexed_type(node, receiver_ty, key_ty)?))
        };
        // A key of a type parameter of one name on values read through
        // their interfaces (`t[k]` of a `Map`, `xs[k]` of an array, `K
        // extends "size"`, I-442), which TypeScript types as the indexed
        // access of the type parameter (`Map<string, number>[K]`), gives
        // the member of that name: the read is of the type of that member
        // (the checker's indexed access by the name, the access's base
        // constraint), which a value of the access is read through, as
        // `class_keys` types a class's statics by such a key.
        let ty = match ty {
            // (The one name's member's own read: in an optional chain the
            // access's recorded type holds the chain's `undefined`, which
            // the chain's `Ternary` gives, not the read. So is that of a
            // read the flow walk narrows, a tuple's `length` of `1 | 2`,
            // I-516.)
            None | Some(Type::IndexedAccess { .. }) if self.is_read_at_constraint(left, &names) => {
                match members.as_slice() {
                    [member] => member.ty.clone(),
                    // A defence: a key of a type parameter of one name names
                    // one member.
                    _ => return Err(self.refuse_kind(node)),
                }
            }
            ty => self.access_type(node, ty)?,
        };
        let site = Site {
            node,
            left,
            arguments: Vec::new(),
            used: Use::Read,
            ty: ty.clone(),
            callee: None,
            held: None,
            optional: false,
        };
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.member_or_element_in(&site, key, span, &members, element, &element_groups);
        self.leave();
        let (stmts, result) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// TypeScript's type of the element access `node` of a value of `ty`
    /// by a key of `key_ty`, as the checker types the read
    /// (`getIndexedAccessTypeOrUndefined` in an expression's position, of
    /// the access: a type parameter's value is indexed through its
    /// constraint, `number` for an element of a `T extends Uint8Array`,
    /// not `T[0]`), lowered: a branch's type, as the whole read's is the
    /// checker's of it.
    pub(super) fn indexed_type(&mut self, node: Node, ty: TypeId, key_ty: TypeId) -> Step<Type> {
        self.indexed_type_by(
            node,
            ty,
            key_ty,
            crate::prelude::AccessFlags::EXPRESSION_POSITION,
        )
    }

    /// [`Self::indexed_type`] of an access of the flags `flags`: a read's
    /// in an expression's position, or a write's (`WRITING`, TypeScript's
    /// write type of the element, which a store is of).
    pub(super) fn indexed_type_by(
        &mut self,
        node: Node,
        ty: TypeId,
        key_ty: TypeId,
        flags: crate::prelude::AccessFlags,
    ) -> Step<Type> {
        let Some(element) = self.indexed_checker_type(ty, key_ty, flags) else {
            // A defence: the checker indexes each value by the key's names.
            return Err(self.refuse_kind(node));
        };
        self.lower_type_at(element, node)
    }

    /// The checker's type of [`Self::indexed_type_by`], not lowered;
    /// `None` where the checker indexes the values by no such key.
    pub(super) fn indexed_checker_type(
        &mut self,
        ty: TypeId,
        key_ty: TypeId,
        flags: crate::prelude::AccessFlags,
    ) -> Option<TypeId> {
        // The access node is not passed: the checker would record the
        // property it finds as the node's own (`CacheSymbol`), a fact the
        // lowering reads. An expression's position resolves a generic
        // object through its apparent type, which is asked here first
        // (TypeScript's `getReducedApparentType` of each member, as
        // `getIndexedAccessTypeOrUndefined` does for an access node).
        let members = match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        let mut apparent = Vec::with_capacity(members.len());
        for member in members {
            apparent.push(if self.checker.is_generic_object_type(member) {
                self.checker.get_apparent_type_exported(member)
            } else {
                member
            });
        }
        let object = self.checker.get_union_type(&apparent);
        self.checker.begin_query();
        let element = self.checker.get_indexed_access_type_or_undefined(
            object,
            key_ty,
            flags,
            Node::NIL,
            None,
        );
        (!element.is_nil()).then_some(element)
    }

    /// The held receiver, the key held by its name and the chain of
    /// [`Self::lower_member_or_element`], at its statements' level.
    fn member_or_element_in(
        &mut self,
        site: &Site,
        key: Node,
        span: Span,
        members: &[KeyedMember<'l>],
        element: Option<(TypeId, Type)>,
        element_groups: &[Group<'l>],
    ) -> Step<(Vec<StmtId>, ExprId)> {
        let (mut stmts, receiver) = self.hold_receiver(site, span)?;
        let (held, held_key) = self.hold_key_name(key, span)?;
        stmts.push(held);
        let keyed = Keyed {
            site,
            receiver: &receiver,
            key: &held_key,
            element,
            element_groups,
        };
        let chain = self.key_chain(&keyed, members)?;
        Ok((stmts, chain))
    }

    /// The key `key` held by its name (`const #key_n = ToString(k)`, the
    /// key itself where it is a string), at the current level, the key a
    /// level below its declaration: the declaration and the temporary.
    pub(super) fn hold_key_name(&mut self, key: Node, span: Span) -> Step<(StmtId, Temporary)> {
        let written = super::expressions::skip_parentheses(self.ast, key);
        let key_ty = self.recorded_type(written)?;
        let value = if is_string_key(&key_ty) {
            self.lower_expression(key)?.0
        } else {
            let key_span = self.span(key)?;
            self.enter(key)?;
            let converted = self.lower_expression(key).and_then(|(value, _)| {
                self.push_expr(
                    TypedExprKind::IntrinsicCall {
                        kind: Intrinsic::ToString,
                        args: vec![value],
                    },
                    key_span,
                    Type::String,
                )
            });
            self.leave();
            converted?
        };
        let held_key = Temporary {
            name: self.key_temporary(span),
            ty: Type::String,
        };
        let held = self.push_stmt(
            TypedStmtKind::Const {
                name: held_key.name.clone(),
                ty: Type::String,
                value,
                doc: None,
            },
            span,
        )?;
        Ok((held, held_key))
    }

    /// The chain of the tests of the held key's name, at the current
    /// level: `#key_n === "<member>" ? <member> : <the rest>`, its test and
    /// branches a level below it; the last member's read where no element
    /// is read, and the element's read after every member. One call a
    /// member, each a level of the tree deeper (`enter`).
    fn key_chain(&mut self, keyed: &Keyed<'_, 'l>, members: &[KeyedMember<'l>]) -> Step<ExprId> {
        let node = keyed.site.node;
        let Some((first, rest)) = members.split_first() else {
            return self.keyed_element(keyed);
        };
        if rest.is_empty() && keyed.element.is_none() {
            return self.keyed_member(keyed, first);
        }
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self
            .key_test(node, span, keyed.key, &first.name.name)
            .and_then(|test| {
                let then = self.keyed_member(keyed, first)?;
                let otherwise = self.key_chain(keyed, rest)?;
                Ok((test, then, otherwise))
            });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            keyed.site.ty.clone(),
        )
    }

    /// `#key_n === "<name>"`, at the current level, its operands a level
    /// below it.
    pub(super) fn key_test(
        &mut self,
        node: Node,
        span: Span,
        key: &Temporary,
        name: &str,
    ) -> Step<ExprId> {
        self.enter(node)?;
        let operands = self.read_temporary(span, key).and_then(|read| {
            let literal = self.push_expr(
                TypedExprKind::String(name.to_string()),
                span,
                Type::StringLiteral(name.to_string()),
            )?;
            Ok((read, literal))
        });
        self.leave();
        let (lhs, rhs) = operands?;
        self.push_expr(
            TypedExprKind::Binary {
                op: BinOp::Eq,
                lhs,
                rhs,
            },
            span,
            Type::Boolean,
        )
    }

    /// The read of the member `member` of the held receiver, at the current
    /// level: its one group's branch, or the chain of its groups' tags.
    fn keyed_member(&mut self, keyed: &Keyed<'_, 'l>, member: &KeyedMember<'l>) -> Step<ExprId> {
        let node = keyed.site.node;
        let site = Site {
            node,
            left: keyed.site.left,
            arguments: Vec::new(),
            used: Use::Read,
            ty: member.ty.clone(),
            callee: None,
            held: None,
            optional: false,
        };
        let name = member.name.clone();
        let mut branch = |lowerer: &mut Self, group: &Group<'l>, viewed: Option<ExprId>| {
            lowerer.member_branch(node, &name, group, viewed)
        };
        self.with_own_name(&member.name.name, |lowerer| {
            match member.groups.as_slice() {
                [group] => lowerer.branch(&site, keyed.receiver, group, &mut branch),
                groups => lowerer.chain(&site, keyed.receiver, groups, &mut branch),
            }
        })
    }

    /// The read of the element the held key's name names, at the current
    /// level: by index, at the number whose canonical name it is (`NaN`
    /// for none); by name, at the name; each group's on its view.
    fn keyed_element(&mut self, keyed: &Keyed<'_, 'l>) -> Step<ExprId> {
        let node = keyed.site.node;
        let Some((key_ty, element_ty)) = keyed.element.clone() else {
            // A defence: a chain with no element ends at its last member.
            return Err(self.refuse_kind(node));
        };
        let site = Site {
            node,
            left: keyed.site.left,
            arguments: Vec::new(),
            used: Use::Read,
            ty: element_ty,
            callee: None,
            held: None,
            optional: false,
        };
        let key = keyed.key.clone();
        let mut branch = |lowerer: &mut Self, group: &Group<'l>, viewed: Option<ExprId>| {
            if matches!(group.reading, Reading::Unreached) {
                return lowerer.unreached_read(node);
            }
            // A defence: a read's branch has its view, and an element's
            // group reads by the key.
            let (Some(receiver), Reading::Indexed(indexing)) = (viewed, group.reading) else {
                return Err(lowerer.refuse_kind(node));
            };
            let span = lowerer.span(node)?;
            lowerer.enter(node)?;
            let index = match indexing {
                Indexing::ByElement => lowerer.canonical_index(node, span, &key),
                Indexing::ByName => lowerer.read_temporary(span, &key),
            };
            lowerer.leave();
            let group_ty = lowerer.element_group_type(group);
            let element_ty = lowerer.indexed_type(node, group_ty, key_ty)?;
            Ok((
                TypedExprKind::IndexAccess {
                    receiver,
                    index: index?,
                },
                element_ty,
            ))
        };
        match keyed.element_groups {
            [group] => self.branch(&site, keyed.receiver, group, &mut branch),
            groups => self.chain(&site, keyed.receiver, groups, &mut branch),
        }
    }

    /// `ToString(+#key_n) === #key_n ? +#key_n : NaN`, at the current
    /// level, its parts a level below it: the index of the element the held
    /// key's name names (see the module documentation).
    fn canonical_index(&mut self, node: Node, span: Span, key: &Temporary) -> Step<ExprId> {
        self.enter(node)?;
        let parts = self.canonical_test(node, span, key).and_then(|test| {
            let number = self.key_number(node, span, key)?;
            let not_a_number =
                self.push_expr(TypedExprKind::Number(f64::NAN), span, Type::Number)?;
            Ok((test, number, not_a_number))
        });
        self.leave();
        let (cond, then_, else_) = parts?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            Type::Number,
        )
    }

    /// The write of the value held in `assigned` to the element access
    /// `node` by a key whose values may name a member as well as an element
    /// of a value read by index (`names`, I-181), after `stmts`, at the
    /// current level: `const #key_n = ToString(k);` (`k` held by
    /// `member_writes`) and `if (#key_n === "<member>") { <the member's
    /// write> } else { <the element's write> }`, JavaScript's write of the
    /// property of the key's name, as the read tests it
    /// ([`Self::lower_member_or_element`]): a member by its name on the
    /// receiver (an array's `length` through its setter), the element at
    /// the number whose canonical name the key's name is (`NaN` for none).
    /// Every write is decided before anything is lowered: a receiver whose
    /// values write elements in more than one way is refused, as a write
    /// by any key is (`lower_written_element_by_value`), and so is a name
    /// the receiver's apparent type has no property of, which the checker
    /// rejects (TS7053, which covers the refusal).
    pub(super) fn write_by_key_name(
        &mut self,
        node: Node,
        names: &KeyNames,
        assigned: &Temporary,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<()> {
        let ast = self.ast;
        let left = node.expression(ast);
        let key = node.argument_expression(ast);
        // Names of members a union's values write by class (`u[k] = v` of
        // an `A | B`, `k: "x" | "y"`; `member_key_names`' names read by
        // class): each name's write as by its name (`class_writes`).
        let by_class = if names.elements.is_empty() {
            self.class_key_writes(node, &names.members)?
        } else {
            None
        };
        // A defence where the program has no error: TypeScript lets no
        // program write such a key to values that write elements in two
        // ways (a `Uint8Array`'s `length`, a string's, is read-only).
        let one_way = self.writes_elements_one_way(node, left)?;
        // (Beside row `union-member-write`'s error, which covers nothing,
        // D-935: a member of every value of a `T | I`, by its name.)
        if !one_way && by_class.is_none() && !self.names_read_beside_type_parameter(left, names) {
            return Err(self.refuse_union_element(node));
        }
        let receiver_ty = self
            .expression_facts(super::expressions::skip_parentheses(ast, left))
            .map(|facts| facts.ty);
        let Some(receiver_ty) = receiver_ty else {
            return Err(self.refuse_kind(node));
        };
        let apparent = self.checker.get_apparent_type_exported(receiver_ty);
        for (name, _) in &names.members {
            let property = self
                .checker
                .get_property_of_type_exported(apparent, &crate::sources::port_text(name));
            if property.is_nil() {
                let construct = format!(
                    "the member `{name}` of `{}` written by a key",
                    self.source_text(left)
                );
                return Err(self.refuse(node, &construct));
            }
        }
        let element = if names.elements.is_empty() {
            None
        } else {
            let key_ty = self.checker.get_union_type(&names.elements);
            Some(self.indexed_type_by(
                node,
                receiver_ty,
                key_ty,
                crate::prelude::AccessFlags::WRITING,
            )?)
        };
        // A defence: `member_writes` holds a key that is no literal, and a
        // literal is of one name.
        let written = super::expressions::skip_parentheses(ast, key);
        if self.held_operand(written).is_none() {
            return Err(self.refuse_kind(node));
        }
        let key_ty = self.recorded_type(written)?;
        let value = if is_string_key(&key_ty) {
            self.lower_expression(key)?.0
        } else {
            let key_span = self.span(key)?;
            self.enter(key)?;
            let converted = self.lower_expression(key).and_then(|(value, _)| {
                self.push_expr(
                    TypedExprKind::IntrinsicCall {
                        kind: Intrinsic::ToString,
                        args: vec![value],
                    },
                    key_span,
                    Type::String,
                )
            });
            self.leave();
            converted?
        };
        let held_key = Temporary {
            name: self.key_temporary(span),
            ty: Type::String,
        };
        stmts.push(self.push_stmt(
            TypedStmtKind::Const {
                name: held_key.name.clone(),
                ty: Type::String,
                value,
                doc: None,
            },
            span,
        )?);
        let writes = KeyedWrites {
            node,
            key: &held_key,
            assigned,
            element: element.as_ref(),
            by_class: by_class.as_deref(),
            span,
        };
        let chain = self.key_write_chain(&writes, &names.members)?;
        stmts.push(chain);
        Ok(())
    }

    /// The chain of the tests of the held key's name of
    /// [`Self::write_by_key_name`] as a statement at the current level:
    /// `if (#key_n === "<member>") { <its write> } else { <the rest> }`,
    /// its test and blocks a level below it and their writes two; the
    /// element's after every member. One call a member, each two levels of
    /// the tree deeper (`enter`).
    fn key_write_chain(
        &mut self,
        writes: &KeyedWrites<'_, 'l>,
        members: &[(String, TypeId)],
    ) -> Step<StmtId> {
        let node = writes.node;
        let span = writes.span;
        // (A key of members' names alone writes none: TypeScript lets no
        // program write two members of a value read by index, of which
        // only an array's `length` is a property; the chain ends at the
        // element, which a defence then refuses.)
        let Some(((first, _), rest)) = members.split_first() else {
            return self.keyed_element_write(writes);
        };
        // (Names written by class, or members' names alone, a type
        // parameter's of one name, `xs[k] = 0` of a `K extends "length"`,
        // I-470: the last one's untested, as the key's type holds the
        // names.)
        if rest.is_empty() && (writes.by_class.is_some() || writes.element.is_none()) {
            return self.keyed_member_write(writes, first);
        }
        self.enter(node)?;
        let built = self
            .key_test(node, span, writes.key, first)
            .and_then(|condition| {
                let then_block =
                    self.write_block(writes, |lowerer| lowerer.keyed_member_write(writes, first))?;
                let else_block =
                    self.write_block(writes, |lowerer| lowerer.key_write_chain(writes, rest))?;
                Ok((condition, then_block, else_block))
            });
        self.leave();
        let (condition, then_block, else_block) = built?;
        self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: Some(else_block),
            },
            span,
        )
    }

    /// The block of the one statement `write` builds, at the current level,
    /// the statement a level below it.
    fn write_block(
        &mut self,
        writes: &KeyedWrites<'_, 'l>,
        write: impl FnOnce(&mut Self) -> Step<StmtId>,
    ) -> Step<StmtId> {
        self.enter(writes.node)?;
        let written = write(self);
        self.leave();
        self.push_stmt(TypedStmtKind::Block(vec![written?]), writes.span)
    }

    /// The write of the held value to the member `name` of the receiver, by
    /// its name, at the current level: `AssignField`, its receiver and
    /// value a level below it.
    fn keyed_member_write(&mut self, writes: &KeyedWrites<'_, 'l>, name: &str) -> Step<StmtId> {
        let node = writes.node;
        let ast = self.ast;
        if let Some(by_class) = writes.by_class {
            // A defence: each name has its write (`class_key_writes`).
            let Some(write) = by_class.iter().find(|write| write.name() == name) else {
                return Err(self.refuse_kind(node));
            };
            let left = super::expressions::skip_parentheses(ast, node.expression(ast));
            // A defence: `member_writes` holds the receiver of every target
            // it writes.
            let Some(receiver) = self.held_operand(left) else {
                return Err(self.refuse_kind(node));
            };
            return self.class_write_statement(
                node,
                write,
                &receiver,
                writes.assigned,
                writes.span,
            );
        }
        let (receiver, receiver_ty) = self.lower_receiver(node.expression(ast))?;
        let name = Ident {
            name: name.to_string(),
            span: self.span(node.argument_expression(ast))?,
        };
        if !self.declares_field(&receiver_ty, &name.name) {
            self.externals
                .written
                .insert((receiver_ty.clone(), name.name.clone()));
        }
        self.note_interface_field(&receiver_ty, &name);
        self.enter(node)?;
        let value = self.read_temporary(writes.span, writes.assigned);
        self.leave();
        self.push_stmt(
            TypedStmtKind::AssignField {
                private_name: None,
                receiver,
                name,
                value: value?,
            },
            writes.span,
        )
    }

    /// The write of the held value to the element the held key's name
    /// names, at the current level: `AssignIndex` at the number whose
    /// canonical name it is (`NaN` for none), of the element's type,
    /// its receiver, index and value a level below it.
    fn keyed_element_write(&mut self, writes: &KeyedWrites<'_, 'l>) -> Step<StmtId> {
        let node = writes.node;
        let span = writes.span;
        // A defence: a chain with no element ends at its last member.
        let Some(elem_ty) = writes.element.cloned() else {
            return Err(self.refuse_kind(node));
        };
        let receiver = self.lower_indexed_receiver(node.expression(self.ast))?;
        self.enter(node)?;
        let parts = self
            .canonical_index(node, span, writes.key)
            .and_then(|index| Ok((index, self.read_temporary(span, writes.assigned)?)));
        self.leave();
        let (index, value) = parts?;
        self.push_stmt(
            TypedStmtKind::AssignIndex {
                receiver,
                index,
                value,
                elem_ty,
            },
            span,
        )
    }

    /// The refusal of the element access `node` by a key one of whose
    /// values names the member `name`, which the receiver's values read in
    /// no way the lowering knows (a member of a brand's array part, row
    /// `brand-member`; a method some objects read off their prototype and
    /// others hold in a field, which `typeof` does not tell apart).
    fn refuse_named_member(&mut self, node: Node, name: &str) -> Stop {
        let construct = format!(
            "the member `{name}` of `{}` read by a key",
            self.source_text(node.expression(self.ast))
        );
        self.refuse(node, &construct)
    }

    /// The refusal of the element access `node` of a value of a union of
    /// types whose values read no element the lowering knows, or whose
    /// objects read them in two ways that `typeof` does not tell apart,
    /// which the contract has no test of (I-067, I-168).
    fn refuse_union_element(&mut self, node: Node) -> Stop {
        let construct = format!(
            "the element `{}` of a union of types",
            self.source_text(node)
        );
        self.refuse(node, &construct)
    }
}

/// The view of a value of `ty`, whose values read elements by index, as
/// the parts that read them where it holds an intersection (I-169): an
/// intersection of no primitive as its member that reads them (`number[]`
/// of a `number[] & { extra?: number }`), a union with such a member as the
/// union of its members with each such intersection so viewed; `None` where
/// `ty` holds none (or one with no such part, a defence: `element_groups`
/// reads it by its part). Each part is the lowered type's own member. A
/// union whose values read elements by name and that holds an intersection
/// with a generic mapped type (`(Partial<T> & { x: 1 }) | { x: 2 }`,
/// I-613), whose values are plain objects, is viewed as any object, which
/// the tree reads by name ([`reads_objects_by_name`]).
pub(super) fn indexed_view(ty: &Type) -> Option<Type> {
    if reads_objects_by_name(ty) {
        return Some(Type::any_object());
    }
    let part_of = |member: &Type| -> Option<Type> {
        let unlabeled = unlabeled(member);
        let Type::Intersection(parts) = unlabeled else {
            return None;
        };
        // A branded primitive is its primitive (`Type::peel`).
        if !matches!(member.peel(), Type::Intersection(_)) {
            return None;
        }
        parts
            .iter()
            .find(|part| super::elements::indexing(part) == Some(Indexing::ByElement))
            .cloned()
    };
    match unlabeled(ty) {
        Type::Union(members) if members.iter().any(|member| part_of(member).is_some()) => {
            Some(Type::union(
                members
                    .iter()
                    .map(|member| part_of(member).unwrap_or_else(|| member.clone()))
                    .collect(),
            ))
        }
        Type::Union(_) => None,
        _ => part_of(ty),
    }
}

/// Whether `ty` is a union of object types and of intersections of one with
/// a generic mapped type, one at least: every value a plain object, which
/// the tree reads by name only through a view ([`indexed_view`]), as an
/// intersection's member is none of its structural objects.
pub(super) fn reads_objects_by_name(ty: &Type) -> bool {
    let Type::Union(members) = unlabeled(ty) else {
        return false;
    };
    let mapped = super::elements::is_mapped_intersection;
    members.iter().any(mapped)
        && members
            .iter()
            .all(|member| mapped(member) || member.is_structural_object())
}

/// Whether a key of `ty` is a number: an element's index as it is.
pub(super) fn is_number_key(ty: &Type) -> bool {
    let number = |ty: &Type| {
        matches!(
            ty.peel(),
            Type::Number
                | Type::NumberLiteral(_)
                | Type::NumberEnum { .. }
                | Type::Never
                // The placeholder of what an error covers (INT-026).
                | Type::Error
        )
    };
    match ty.peel() {
        Type::Union(members) => members.iter().all(number),
        other => number(other),
    }
}

/// Whether a key of `ty` is a string: a property's name as it is.
pub(super) fn is_string_key(ty: &Type) -> bool {
    let string = |ty: &Type| {
        matches!(
            ty.peel(),
            Type::String
                | Type::StringLiteral(_)
                | Type::TemplateLiteral { .. }
                | Type::StringEnum { .. }
        )
    };
    match ty.peel() {
        Type::Union(members) => members.iter().all(string),
        other => string(other),
    }
}

/// The names a key that may name a member gives
/// ([`Lowerer::member_key_names`]).
pub(super) struct KeyNames {
    /// The members' names, each once, in the key's order, with the
    /// checker's type of the key's value that names it.
    pub(super) members: Vec<(String, TypeId)>,
    /// The key's values that name elements (numbers, numbers' canonical
    /// names, `${number}`), as the checker's types.
    pub(super) elements: Vec<TypeId>,
    /// Whether the key is a type parameter's whose bound is one name
    /// (`K extends "m"`, I-400), no union.
    pub(super) one_of_type_parameter: bool,
}

/// The longest tuple [`Lowerer::tuple_probe`] builds: an object type of
/// an element's name past it (`{ 9998: number }`) stays refused beside
/// other kinds, as at the base, so that each distinct length, a tuple
/// target the checker builds and compares element by element, costs
/// little whatever numeral the source writes (the rust fix check, round
/// 2: a name `9998` cost 4 MB a type).
const TUPLE_PROBE_LIMIT: usize = 64;

/// Whether `ty` is the prelude's interface `name`.
pub(super) fn is_prelude_interface(ty: &Type, name: &str) -> bool {
    matches!(ty.peel(), Type::InterfaceRef { mangled, .. } if *mangled == submilli_front_end::mangle::prelude(name))
}

/// What [`Lowerer::tuple_probe`] finds of an object type.
enum TupleProbe {
    /// No property names an element.
    NoElement,
    /// The tuple of `any` as long as its greatest element's name says.
    Tuple(TypeId),
    /// An element's name past [`TUPLE_PROBE_LIMIT`].
    TooLong,
}

/// The message of the `TypeError` a write of a string's element throws
/// ([`Lowerer::write_by_element`]).
const STRING_ELEMENT_WRITE: &str = "Cannot assign to read only property of a string";

/// Whether every value of `ty` is a number (a byte array stores it as
/// it is, [`Lowerer::element_group_write`]).
fn holds_numbers_alone(ty: &Type) -> bool {
    match ty.peel() {
        Type::Number | Type::NumberLiteral(_) | Type::NumberEnum { .. } => true,
        Type::Union(members) => members.iter().all(holds_numbers_alone),
        _ => false,
    }
}

/// What each block of a write by the kind of the receiver's values writes
/// ([`Lowerer::write_by_element`]).
struct ElementWrite<'w> {
    /// The written element access.
    target: Node,
    /// The receiver, held as a dispatch holds it.
    receiver: &'w HeldReceiver,
    /// The written value, held.
    assigned: &'w Temporary,
    /// TypeScript's write type of the element.
    elem_ty: &'w Type,
    /// The write's span, of every statement it makes.
    span: Span,
}

/// A member a key may name, and how the receiver's values read it.
struct KeyedMember<'l> {
    name: Ident,
    /// The checker's type of the key's value that names it.
    key_ty: TypeId,
    groups: Vec<Group<'l>>,
    /// The type of its read.
    ty: Type,
}

/// What the chain of a key that may name a member reads.
struct Keyed<'k, 'l> {
    site: &'k Site,
    receiver: &'k HeldReceiver,
    /// The key held by its name (`#key_n`, a string).
    key: &'k Temporary,
    /// The checker's type of the key's values that name elements, and the
    /// type of their read; `None` where every value names a member.
    element: Option<(TypeId, Type)>,
    element_groups: &'k [Group<'l>],
}

/// What the writes by a key that may name a member write
/// ([`Lowerer::write_by_key_name`]).
struct KeyedWrites<'k, 'l> {
    /// The element access written.
    node: Node,
    /// The key held by its name (`#key_n`, a string).
    key: &'k Temporary,
    /// The value written, held.
    assigned: &'k Temporary,
    /// The type of the element written, where a value of the key names an
    /// element.
    element: Option<&'k Type>,
    /// Each name's write, where the receiver's values write the names by
    /// class (`class_writes`' `class_key_writes`), in the key's order.
    by_class: Option<&'k [super::class_writes::ClassWrite<'l>]>,
    span: Span,
}

/// How a value reads its elements at run time, by its kind.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ElementKind {
    /// A string's, by index.
    String,
    /// An array's or a tuple's, by index.
    Array,
    /// A regex match array's, by index.
    MatchArray,
    /// A `Uint8Array`'s, by index.
    Bytes,
    /// An object's, by name.
    Named,
}

/// The values of one `typeof` tag that one group holds: those a run-time
/// test of the value tells apart from the others (`Test`), in the order of
/// their tests.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Family {
    /// Byte arrays, by `instanceof Uint8Array`.
    Bytes,
    /// Arrays, tuples and regex match arrays, by `Array.isArray`: they read
    /// their elements alike.
    Arrays,
    /// Objects read by name, and strings: the last of their tag, untested.
    Named,
}

impl Family {
    fn test(self) -> super::dispatch::Test<'static> {
        match self {
            Family::Bytes => Test::Bytes,
            Family::Arrays => Test::Array,
            Family::Named => Test::Tag,
        }
    }
}

impl ElementKind {
    fn family(self) -> Family {
        match self {
            ElementKind::Bytes => Family::Bytes,
            ElementKind::Array | ElementKind::MatchArray => Family::Arrays,
            ElementKind::String | ElementKind::Named => Family::Named,
        }
    }

    fn indexing(self) -> Indexing {
        match self {
            ElementKind::Named => Indexing::ByName,
            ElementKind::String
            | ElementKind::Array
            | ElementKind::MatchArray
            | ElementKind::Bytes => Indexing::ByElement,
        }
    }
}
