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
//!   (`number[] | Uint8Array`, which `typeof` does not tell apart) wait
//!   for a run-time test of a value's interface (INT-024, I-067).

use submilli_front_end::typed_ast::{Intrinsic, TypedExprKind, TypedStmtKind};
use submilli_front_end::{BinOp, ExprId, Span, StmtId, Type, UnOp};

use super::dispatch::{Group, Reading, Site, Temporary, Use};
use super::elements::{Indexing, Written};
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
}

impl<'l> Lowerer<'l, '_> {
    /// The index of the element of an array, a tuple or a string that the
    /// key `key`, of `key_ty`, a type that is no number's, names (see the
    /// module documentation), at the key's level.
    pub(super) fn lower_key_index(&mut self, key: Node, key_ty: &Type) -> Step<ExprId> {
        self.key_index(key, KeyName::Written(key), key_ty)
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
    /// reads an element (see the module documentation), in tag order;
    /// `None` where a value reads none the lowering knows, or the values
    /// of one tag read them in two ways ([`ElementKind`]).
    /// A type of a value past the type limits is that limit's failure.
    fn element_groups(&mut self, left: Node) -> Step<Option<Vec<Group<'l>>>> {
        let Some(values) = self.receiver_values(left) else {
            return Ok(None);
        };
        let mut groups: Vec<(Group<'l>, ElementKind)> = Vec::new();
        for (value, tag) in values {
            let kind = match self.element_kind(value) {
                Ok(Some(kind)) => kind,
                Ok(None) => return Ok(None),
                Err(limit) => {
                    let span = self.span(left)?;
                    return Err(Stop::Failed(limit.into_failure(Some(span))));
                }
            };
            match groups.iter_mut().find(|(group, _)| group.tag == tag) {
                None => groups.push((
                    Group {
                        tag,
                        types: vec![value],
                        reading: Reading::Indexed(kind.indexing()),
                    },
                    kind,
                )),
                Some((group, of_group)) => {
                    if *of_group != kind {
                        return Ok(None);
                    }
                    group.types.push(value);
                }
            }
        }
        let mut groups: Vec<Group<'l>> = groups.into_iter().map(|(group, _)| group).collect();
        groups.sort_by_key(|group| group.tag);
        Ok(Some(groups))
    }

    /// How a value of `ty` (of a type parameter, its bound's) reads an
    /// element, if the lowering reads one of it: an interface of the
    /// global scope, whose values may be the host's, is read by its
    /// members, not by a key (but a regex match array, an array).
    fn element_kind(&mut self, ty: TypeId) -> Result<Option<ElementKind>, TypeLimit> {
        let holder = if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            self.checker.get_base_constraint_of_type(ty)
        } else {
            ty
        };
        if holder.is_nil() {
            return Ok(None);
        }
        let Some(lowered) = self.lower_type(holder)? else {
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
            Type::InterfaceRef { .. } if !self.is_script_interface(&lowered) => return Ok(None),
            Type::Object { .. } | Type::InterfaceRef { .. } => ElementKind::Named,
            _ if lowered.is_string_shaped() => ElementKind::String,
            _ => return Ok(None),
        }))
    }

    /// The part of the intersection of the receiver `left` (of no
    /// primitive) that reads its elements by index (`number[]` of a
    /// `number[] & { extra: number }`): an element the checker read
    /// through no property is the part's, read through its view.
    pub(super) fn indexed_part(&mut self, left: Node) -> Option<TypeId> {
        let receiver = super::expressions::skip_parentheses(self.ast, left);
        let ty = self.checker.typed_facts().expression(receiver)?.ty;
        let apparent = self.checker.get_apparent_type_exported(ty);
        // The value's own intersection, which the view refines: one whose
        // part is a type parameter's bound has no such view (I-173,
        // INT-033). A defence: the generic route (`o[k]` by the key's name)
        // takes such a receiver first.
        if self.checker.is_generic_object_type(ty) {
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
    /// the view of its part `part` that reads elements by index.
    pub(super) fn lower_part_element(
        &mut self,
        node: Node,
        part: TypeId,
        ty: Option<Type>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let left = node.expression(ast);
        self.refuse_named_by_other_part(node, part)?;
        self.view_as_part(left, part);
        let (receiver, _) = self.lower_receiver(left)?;
        let index = self.written_index(node.argument_expression(ast), Indexing::ByElement)?;
        let ty = self.access_type(node, ty)?;
        Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
    }

    /// The write `node` of an element of a value of an intersection,
    /// through the view of its part `part` that reads elements by index.
    pub(super) fn lower_written_part_element(&mut self, node: Node, part: TypeId) -> Step<Written> {
        let ast = self.ast;
        let left = node.expression(ast);
        self.refuse_named_by_other_part(node, part)?;
        self.view_as_part(left, part);
        let (receiver, _) = self.lower_receiver(left)?;
        let index = self.written_index(node.argument_expression(ast), Indexing::ByElement)?;
        let elem_ty = self.recorded_type(node)?;
        Ok(Written::Index {
            receiver,
            index,
            elem_ty,
        })
    }

    /// Refuses the element access `node` of an intersection through its
    /// indexed part `part` where its key is a string and another part
    /// reads names through an index signature (`x["01"]` of a `number[] &
    /// { [k: string]: number }` may be the object part's property, which
    /// no index is; I-167, INT-033).
    fn refuse_named_by_other_part(&mut self, node: Node, part: TypeId) -> Step<()> {
        let ast = self.ast;
        let key = super::expressions::skip_parentheses(ast, node.argument_expression(ast));
        let key_ty = self.recorded_type(key)?;
        if is_number_key(&key_ty) {
            return Ok(());
        }
        let receiver = super::expressions::skip_parentheses(ast, node.expression(ast));
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty)
        else {
            return Ok(());
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        let TypeData::Intersection(intersection) = &self.checker.ty(apparent).data else {
            return Ok(());
        };
        let others: Vec<TypeId> = intersection
            .union_or_intersection
            .types
            .iter()
            .copied()
            .filter(|other| *other != part)
            .collect();
        let named = others.into_iter().any(|other| {
            let other = self.checker.get_apparent_type_exported(other);
            !self.checker.get_index_infos_of_type(other).is_empty()
        });
        if !named {
            return Ok(());
        }
        let text = self.recorded_text(key);
        Err(self.refuse(key, &format!("an element index of type `{text}`")))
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
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty)
        else {
            return false;
        };
        // TypeScript's `isGenericObjectType`: a type parameter, an indexed
        // access over one, or a form over one (an intersection with one, a
        // generic conditional or mapped type), which the tree erases.
        if !self.checker.is_generic_object_type(ty) {
            return false;
        }
        let bound = self.checker.get_base_constraint_of_type(ty);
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
        let receiver = self.lower_generic_receiver(node.expression(ast))?;
        let index = self.lower_property_key(node.argument_expression(ast))?;
        let ty = self.access_type(node, ty)?;
        Ok((TypedExprKind::IndexAccess { receiver, index }, ty))
    }

    /// The receiver `left` of a type parameter's element, as it is; one
    /// the checker typed through its error recovery (a placeholder) has no
    /// value to read by name: its error covers the element (INT-026).
    fn lower_generic_receiver(&mut self, left: Node) -> Step<ExprId> {
        let (receiver, receiver_ty) = self.lower_expression(left)?;
        if receiver_ty == Type::Error {
            return Err(Stop::Covered);
        }
        Ok(receiver)
    }

    /// The write `node` (`o[k] = v`) of an element of a value of a type
    /// parameter, by the key's name, of the checker's type of the target
    /// (TypeScript's write type, `O[K]`).
    pub(super) fn lower_written_generic_element(&mut self, node: Node) -> Step<Written> {
        let ast = self.ast;
        let receiver = self.lower_generic_receiver(node.expression(ast))?;
        let index = self.lower_property_key(node.argument_expression(ast))?;
        let elem_ty = self.recorded_type(node)?;
        Ok(Written::Index {
            receiver,
            index,
            elem_ty,
        })
    }

    /// Whether the checker's apparent type of the receiver of the element
    /// access `node` is a union, whose elements `keyed` reads.
    pub(super) fn reads_union_elements(&mut self, node: Node) -> bool {
        let left = node.expression(self.ast);
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(super::expressions::skip_parentheses(self.ast, left))
            .map(|facts| facts.ty)
        else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        self.checker.ty(apparent).flags.intersects(TypeFlags::UNION)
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
        let Some(groups) = self.element_groups(left)? else {
            return Err(self.refuse_union_element(node));
        };
        // A key that may name a member of a value read by index (I-167).
        if groups
            .iter()
            .any(|group| matches!(group.reading, Reading::Indexed(Indexing::ByElement)))
        {
            self.refuse_member_key(key)?;
        }
        let ty = self.access_type(node, ty)?;
        if let [group] = groups.as_slice() {
            let Reading::Indexed(indexing) = group.reading else {
                return Err(self.refuse_kind(node));
            };
            let receiver = self.lower_indexed_receiver(left)?;
            let index = self.written_index(key, indexing)?;
            return Ok((TypedExprKind::IndexAccess { receiver, index }, ty));
        }
        let key_id = self
            .checker
            .typed_facts()
            .expression(super::expressions::skip_parentheses(ast, key))
            .map(|facts| facts.ty);
        let Some(key_id) = key_id else {
            return Err(self.refuse_kind(node));
        };
        let site = Site {
            node,
            left,
            arguments: vec![key],
            used: Use::Read,
            ty,
            callee: None,
        };
        self.dispatch(&site, &groups, &mut |lowerer, group, viewed| {
            // A defence: a read's branch has its view, and an element's
            // group reads by the key.
            let (Some(receiver), Reading::Indexed(indexing)) = (viewed, group.reading) else {
                return Err(lowerer.refuse_kind(node));
            };
            let Some(held) = lowerer.dispatch_state.held.first().cloned() else {
                return Err(lowerer.refuse_kind(node));
            };
            let index = lowerer.held_index(node, &held, indexing);
            let group_ty = lowerer.checker.get_union_type(&group.types);
            lowerer.checker.begin_query();
            let element = lowerer.checker.get_indexed_access_type(group_ty, key_id);
            // A defence: the checker indexes each member of the union.
            if element.is_nil() {
                return Err(lowerer.refuse_kind(node));
            }
            let element_ty = lowerer.lower_type_at(element, node)?;
            Ok((
                TypedExprKind::IndexAccess {
                    receiver,
                    index: index?,
                },
                element_ty,
            ))
        })
    }

    /// The write `node` (`x[k] = v`) of an element of a value of a union
    /// of types whose values read their elements one way (an array's and
    /// a tuple's by index, an object's by name): on the receiver as it is,
    /// the element of the checker's type of the target (TypeScript's
    /// write type). A union whose values write elements in more than one
    /// way (`number[] | Uint8Array`, which `typeof` does not tell apart; a
    /// string's, which TypeScript does not let a program write) is
    /// refused.
    pub(super) fn lower_written_element_by_value(&mut self, node: Node) -> Step<Written> {
        let ast = self.ast;
        let left = node.expression(ast);
        let key = node.argument_expression(ast);
        let indexing = match self.element_groups(left)?.as_deref() {
            Some(
                [
                    Group {
                        reading: Reading::Indexed(indexing),
                        ..
                    },
                ],
            ) => *indexing,
            _ => return Err(self.refuse_union_element(node)),
        };
        let receiver = self.lower_indexed_receiver(left)?;
        let index = self.written_index(key, indexing)?;
        let elem_ty = self.recorded_type(node)?;
        Ok(Written::Index {
            receiver,
            index,
            elem_ty,
        })
    }

    /// The receiver `left` of an element read on it as it is; one the
    /// checker typed through its error recovery (a placeholder, INT-026)
    /// has no value to read an element of: its error covers the read.
    fn lower_indexed_receiver(&mut self, left: Node) -> Step<ExprId> {
        let (receiver, receiver_ty) = self.lower_receiver(left)?;
        if receiver_ty == Type::Error {
            return Err(Stop::Covered);
        }
        Ok(receiver)
    }

    /// The index of an element read `indexing`'s way by the key `key` as
    /// written: by index, a number as it is and any other key by its name
    /// ([`Self::lower_key_index`]); by name, its property name.
    /// A key that may name a member is refused (I-167).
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
    /// reads the member by its name; I-167, INT-033).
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

    /// Whether every value of the key `key` (by the checker's type of it)
    /// names an element, or no property, of an array, a tuple or a string:
    /// a number, a string that is a number's canonical name (`"1"`,
    /// `"1.5"`, a string enum's member of such a value), or a number's
    /// template (`` `${number}` ``), whose other values (`"01"`) name no
    /// property of such a value.
    pub(super) fn key_names_elements_only(&mut self, key: Node) -> bool {
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(key)
            .map(|facts| facts.ty)
        else {
            return false;
        };
        let members = match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        };
        members.into_iter().all(|member| {
            // The checker's error type: the placeholder of what an error
            // covers (INT-026), as `is_number_key` takes it.
            if self.checker.is_error_type(member) {
                return true;
            }
            let data = self.checker.ty(member);
            if data.flags.intersects(TypeFlags::NUMBER_LIKE | TypeFlags::NEVER) {
                return true;
            }
            match &data.data {
                // `${number}` alone: another template's values may name a
                // member. A defence: the checker admits another template as
                // an element's key only where a part reads names through an
                // index signature (`le${string}` of a `number[] & { [k:
                // string]: number }`), which `refuse_named_by_other_part`
                // refuses before.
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
        })
    }

    /// The refusal of the element access `node` of a value of a union of
    /// types whose values read no element the lowering knows, or whose
    /// objects read them in two ways that `typeof` does not tell apart,
    /// which the contract has no test of (INT-024's run-time test of a
    /// value's interface, I-067, I-168), or whose member is an
    /// intersection (I-169, INT-033).
    fn refuse_union_element(&mut self, node: Node) -> Stop {
        let construct = format!(
            "the element `{}` of a union of types",
            self.source_text(node)
        );
        self.refuse(node, &construct)
    }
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

/// How a value reads its elements at run time, by its kind: two kinds of
/// one `typeof` tag are not told apart.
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

impl ElementKind {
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
