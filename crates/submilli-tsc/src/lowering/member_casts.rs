//! A checked cast to an object type that names a type parameter, by its
//! members (I-711): `t as { length: T }`.
//!
//! The values other than an object that such a type takes (a string, an array,
//! a function) depend on what the type parameter is: `"abc"` is a `{ length:
//! number }` and no `{ length: string }`. The back end's test of an object type
//! has one list of them (`interfaces`' carriers), and tells a type parameter
//! only by the value tested against it. So the value is held, and then:
//!
//! 1. a primitive, a function, an array or a byte array that the type takes by
//!    what a type parameter is ([`Lowerer::carried_tests`]) is tested at the
//!    members its kind may have ([`ByMembers::carried`]), `unknown` standing for
//!    each type parameter, whose carriers TypeScript's assignability gives as any
//!    other type's; then each of them whose type names a type parameter is read,
//!    and tested at its own type, which a `T` of the caller decides; and so is
//!    each optional one, of which that assignability asks nothing where the
//!    kind's interface does not declare it, though the value may have it (`[1]`
//!    is an `{ 0?: string }`, a match an array of an `index`);
//! 2. any other value is tested at the cast's type, as it is in any other cast:
//!    one of a kind that the type takes whatever a type parameter is (`[1]` at `{
//!    length: number; 0?: T }`), and an object, whose member's read may run a
//!    getter of the script's, which a cast does not;
//! 3. the value is viewed as the cast's type.
//!
//! A type that only holds such a type (`{ length: T }[]`, `{ text: { length: T }
//! }`) is tested whole, and so takes no string there (I-3297).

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

use std::collections::BTreeMap;

use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Ident, ObjectField, Span, StmtId, Type};

use super::dispatch::Temporary;
use super::interfaces::{CarriedTest, names_type_parameter};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SymbolId, TypeFlags, TypeId};
use crate::sources::literal_text;

/// The role of the temporary that holds a value cast by its members.
pub(super) const CAST_TEMPORARY: &str = "cast";

/// What the steps of a cast by members test.
struct ByMembers {
    /// The object type a value that is no object of the script's is tested at:
    /// the members of the cast's type that such a value may have
    /// (`is_member_of_carriers`), with `unknown` for each type parameter and for
    /// the type of an optional one. (One left out is optional.)
    carried: Type,
    /// The members of `carried` that are tested after it, those whose types are
    /// others there: each name, with the type a read of it has in the cast's
    /// type.
    members: Vec<(String, Type)>,
    /// The first and the other tests of the values tested at `carried`
    /// ([`Lowerer::carried_tests`]).
    tests: (CarriedTest, Vec<CarriedTest>),
}

/// What the tree tests of the value a cast by members holds.
pub(super) struct TestedSteps<'t> {
    /// Whether a function is among the values tested at `carried`.
    pub(super) takes_functions: bool,
    /// The type a value that is no object of the script's is tested at.
    pub(super) carried: &'t Type,
    /// The members of it that are tested, each at a type.
    pub(super) members: BTreeMap<&'t str, &'t Type>,
    /// The type any other value is tested at.
    pub(super) whole: &'t Type,
}

/// The object type `ty` is, alone or beside `null` and `undefined`.
fn object_of(ty: &Type) -> Option<&Type> {
    let members = match ty.peel() {
        Type::Union(members) => members.as_slice(),
        _ => std::slice::from_ref(ty),
    };
    let mut object = None;
    for member in members {
        match member {
            Type::Null | Type::Undefined => {}
            _ if object.is_none() && matches!(member.peel(), Type::Object { .. }) => {
                object = Some(member);
            }
            _ => return None,
        }
    }
    object
}

/// The members of the object type `ty`, where no index signature of it names a
/// type parameter.
fn members_of(ty: &Type) -> Option<&BTreeMap<String, ObjectField>> {
    let Type::Object {
        fields,
        index,
        more_indexes,
    } = ty.peel()
    else {
        return None;
    };
    submilli_front_end::stored_index_signatures(index, more_indexes)
        .all(|signature| !names_type_parameter(&signature.value))
        .then_some(fields)
}

/// The type a read of `field` has.
fn read_type(field: &ObjectField) -> Type {
    if field.optional {
        Type::union(vec![field.ty.clone(), Type::Undefined])
    } else {
        field.ty.clone()
    }
}

/// Whether the tree's `viewed`, viewed as `target` with no check, is the value
/// that a cast by members tested, its temporary: as `target` once its steps
/// tested it, or, among them, as the type they tested it at first.
pub(super) fn is_view_of_steps<'a, 't: 'a>(
    viewed: &TypedExpr,
    target: &Type,
    tested: impl Fn(&str) -> Option<&'a TestedSteps<'t>>,
) -> bool {
    let TypedExprKind::LocalRef { ident, .. } = &viewed.kind else {
        return false;
    };
    tested(&ident.name).is_some_and(|tested| {
        target == tested.carried || (target == tested.whole && takes_only(tested))
    })
}

/// Whether the steps `tested` test each value at all that the cast's type says
/// of it: a member left out of the first test is one that the value, no
/// function, has not, and may be absent; one that is tested at another type
/// than its own is tested at its own next.
fn takes_only(tested: &TestedSteps<'_>) -> bool {
    let Some(whole) = object_of(tested.whole) else {
        return false;
    };
    let (Some(carried), Some(members)) = (members_of(tested.carried), members_of(whole)) else {
        return false;
    };
    has_index_signatures_of(tested.carried, whole)
        && carried.keys().all(|name| members.contains_key(name))
        && members.iter().all(|(name, member)| {
            let Some(own) = carried.get(name) else {
                return member.optional && !tested.takes_functions;
            };
            own.optional == member.optional
                && match tested.members.get(name.as_str()) {
                    Some(at) => **at == read_type(member),
                    None => own.ty == member.ty,
                }
        })
}

/// Whether the object types `ty` and `other` have the same index signatures.
fn has_index_signatures_of(ty: &Type, other: &Type) -> bool {
    let (
        Type::Object {
            index,
            more_indexes,
            ..
        },
        Type::Object {
            index: other_index,
            more_indexes: other_indexes,
            ..
        },
    ) = (ty.peel(), other.peel())
    else {
        return false;
    };
    index == other_index && more_indexes == other_indexes
}

impl Lowerer<'_, '_> {
    /// The checked cast at `node` of `value`, of the type `value_ty`, built a
    /// level below the current one and entered `reached` levels below it, to
    /// the checker's type `target`, lowered to `target_ty`, by its members;
    /// `None` where it is tested whole.
    pub(super) fn cast_by_members(
        &mut self,
        node: Node,
        (value, value_ty, reached): (ExprId, &Type, u32),
        (target, target_ty): (TypeId, &Type),
    ) -> Step<Option<ExprId>> {
        let Some(cast) = self.by_members_of(target, target_ty)? else {
            return Ok(None);
        };
        let span = self.span(node)?;
        // (The value sinks under the sequence and its declaration.)
        self.sink(node, reached, 2)?;
        let name = self.temporary(CAST_TEMPORARY, span);
        let declared = self.push_stmt(
            TypedStmtKind::Const {
                name: name.clone(),
                ty: value_ty.clone(),
                value,
                doc: None,
            },
            span,
        )?;
        let held = Temporary {
            name,
            ty: value_ty.clone(),
        };
        let steps = self.below(node, 1, |lowerer| {
            lowerer.cast_steps(node, span, (&held, &cast), target_ty)
        })?;
        let result = self.below(node, 1, |lowerer| {
            lowerer.view_of_held(node, span, &held, target_ty)
        })?;
        let sequence = TypedExprKind::Sequence {
            stmts: vec![declared, steps],
            result,
        };
        self.push_expr(sequence, span, target_ty.clone()).map(Some)
    }

    /// What the cast to `target`, lowered to `target_ty`, tests member by
    /// member; `None` where it is tested whole.
    fn by_members_of(&mut self, target: TypeId, target_ty: &Type) -> Step<Option<ByMembers>> {
        let Some(object_ty) = object_of(target_ty) else {
            return Ok(None);
        };
        let Some(fields) = members_of(object_ty) else {
            return Ok(None);
        };
        if !fields.values().any(|field| names_type_parameter(&field.ty)) {
            return Ok(None);
        }
        self.checker.begin_query();
        let object = self.checker.get_non_nullable_type(target);
        let Some((open, is_whole)) = self.carried_members(object, fields)? else {
            return Ok(None);
        };
        let mut tests = self.carried_tests(open, object);
        if !is_whole {
            // (A function may have a member of the program's, `Object.assign(f,
            // { tag })`: it is tested whole.)
            tests.retain(|test| !test.is_of_functions());
        }
        let mut tests = tests.into_iter();
        let Some(first) = tests.next() else {
            return Ok(None);
        };
        // (A conditional type of `unknown` may take less than one of a `T`.)
        if !self.is_related(object, open) {
            return Ok(None);
        }
        let Some(carried) = self.limited(|lowerer| lowerer.lower_type(open))? else {
            return Ok(None);
        };
        let Some(held) = members_of(&carried) else {
            return Ok(None);
        };
        let members = fields
            .iter()
            .filter(|(name, field)| held.get(*name).is_some_and(|open| open.ty != field.ty))
            .map(|(name, field)| (name.clone(), read_type(field)))
            .collect();
        Ok(Some(ByMembers {
            carried,
            members,
            tests: (first, tests.collect()),
        }))
    }

    /// The object type of the members of the checker's type `object`, lowered
    /// to `fields`, that a primitive, an array or a function may have or that
    /// must be present, with `unknown` for each type parameter they name and for
    /// the type of an optional one, and `object`'s index signatures; and whether
    /// it has every member. `None` where it has none, or where a member's type
    /// has more parts than are looked at (`type_parts`).
    fn carried_members(
        &mut self,
        object: TypeId,
        fields: &BTreeMap<String, ObjectField>,
    ) -> Step<Option<(TypeId, bool)>> {
        let mut kept = Vec::new();
        let mut is_whole = true;
        for property in self.checker.get_properties_of_type(object).iter().copied() {
            let name = literal_text(self.ast.names.text(&self.checker.sym(property).name));
            let Some(field) = fields.get(name.as_str()) else {
                return Ok(None);
            };
            if field.optional && !self.is_member_of_carriers(&name) {
                is_whole = false;
                continue;
            }
            let open = if field.optional {
                self.checker.unknown_type
            } else if names_type_parameter(&field.ty) {
                let ty = self.checker.get_type_of_symbol(property);
                match self.with_unknown_parameters(ty) {
                    Some(open) => open,
                    None => return Ok(None),
                }
            } else {
                kept.push(property);
                continue;
            };
            kept.push(self.checker.create_symbol_with_type(property, open));
        }
        // (Such a value is no `{ a?: T }`, whose members it has none of, TS2559.)
        if kept.is_empty() {
            return Ok(None);
        }
        let table = self.checker.create_symbol_table(&kept);
        let indexes = self.checker.get_index_infos_of_type(object);
        let open =
            self.checker
                .new_anonymous_type(SymbolId::NIL, table, &[], &[], indexes.as_ref());
        Ok(Some((open, is_whole)))
    }

    /// The checker's type `ty` with `unknown` for each type parameter it names.
    fn with_unknown_parameters(&mut self, ty: TypeId) -> Option<TypeId> {
        let mut parameters = Vec::new();
        crate::type_parts::holds_part(self.checker, ty, |checker, part| {
            if checker.ty(part).flags.intersects(TypeFlags::TYPE_PARAMETER) {
                parameters.push(part);
            }
            false
        })?;
        if parameters.is_empty() {
            return None;
        }
        self.checker.begin_query();
        let unknown = vec![self.checker.unknown_type; parameters.len()];
        let mapper = self.checker.new_type_mapper(&parameters, &unknown);
        Some(self.checker.instantiate_type(ty, mapper))
    }

    /// The tests of the value `held` at the current level: at `cast.carried`
    /// and its members where it is no object of the script's, at `target_ty`
    /// where it is.
    fn cast_steps(
        &mut self,
        node: Node,
        span: Span,
        (held, cast): (&Temporary, &ByMembers),
        target_ty: &Type,
    ) -> Step<StmtId> {
        let (first, others) = &cast.tests;
        let condition = self.below(node, 1, |lowerer| {
            lowerer.any_carried_test(node, span, held, (*first, others))
        })?;
        // (In a block of the statement.)
        let mut tests = Vec::with_capacity(cast.members.len().saturating_add(1));
        if held.ty != cast.carried {
            tests.push(self.below(node, 2, |lowerer| {
                lowerer.held_test(node, span, held, &cast.carried)
            })?);
        }
        for member in &cast.members {
            tests.push(self.below(node, 2, |lowerer| {
                lowerer.member_test(node, span, (held, cast), member)
            })?);
        }
        let whole = self.below(node, 2, |lowerer| {
            lowerer.held_test(node, span, held, target_ty)
        })?;
        let then_block = self.push_stmt(TypedStmtKind::Block(tests), span)?;
        let else_block = self.push_stmt(TypedStmtKind::Block(vec![whole]), span)?;
        let steps = TypedStmtKind::If {
            condition,
            then_block,
            else_block: Some(else_block),
        };
        self.push_stmt(steps, span)
    }

    /// Whether `held` passes the test `first` or one of `others` (at most six,
    /// one a [`CarriedTest`]), at the current level.
    fn any_carried_test(
        &mut self,
        node: Node,
        span: Span,
        held: &Temporary,
        (first, others): (CarriedTest, &[CarriedTest]),
    ) -> Step<ExprId> {
        let Some((next, rest)) = others.split_first() else {
            return self.carried_test(node, held, first);
        };
        let kind = self.below(node, 1, |lowerer| {
            let cond = lowerer.carried_test(node, held, first)?;
            let then_ = lowerer.push_expr(TypedExprKind::Boolean(true), span, Type::Boolean)?;
            let else_ = lowerer.any_carried_test(node, span, held, (*next, rest))?;
            Ok(TypedExprKind::Ternary { cond, then_, else_ })
        })?;
        self.push_expr(kind, span, Type::Boolean)
    }

    /// The test `test` of the value `held`, at the current level.
    fn carried_test(&mut self, node: Node, held: &Temporary, test: CarriedTest) -> Step<ExprId> {
        match test {
            CarriedTest::Tag(tag) => self.typeof_kind_test(node, held, tag),
            CarriedTest::Array => self.array_test(node, held),
            CarriedTest::Bytes => self.bytes_test(node, held),
        }
    }

    /// The statement at the current level that tests the value `held` at `ty`.
    fn held_test(&mut self, node: Node, span: Span, held: &Temporary, ty: &Type) -> Step<StmtId> {
        let value = self.below(node, 2, |lowerer| lowerer.read_temporary(span, held))?;
        self.tested_at(span, value, ty)
    }

    /// The statement at the current level that tests the member `name` of the
    /// value `held`, one tested at `cast.carried`, at its own type `member_ty`.
    fn member_test(
        &mut self,
        node: Node,
        span: Span,
        (held, cast): (&Temporary, &ByMembers),
        (name, member_ty): &(String, Type),
    ) -> Step<StmtId> {
        let field = members_of(&cast.carried).and_then(|fields| fields.get(name));
        let Some(ty) = field.map(read_type) else {
            return Err(self.refuse_kind(node));
        };
        let receiver = self.below(node, 3, |lowerer| {
            lowerer.view_of_held(node, span, held, &cast.carried)
        })?;
        self.externals.fields.insert(name.clone());
        let read = TypedExprKind::FieldAccess {
            receiver,
            name: Ident {
                name: name.clone(),
                span,
            },
            private_name: None,
        };
        let read = self.push_expr(read, span, ty)?;
        self.tested_at(span, read, member_ty)
    }

    /// The value `held`, of the type `ty` or tested at it, as one of it, at the
    /// current level.
    fn view_of_held(
        &mut self,
        node: Node,
        span: Span,
        held: &Temporary,
        ty: &Type,
    ) -> Step<ExprId> {
        if held.ty == *ty {
            return self.read_temporary(span, held);
        }
        let value = self.below(node, 1, |lowerer| lowerer.read_temporary(span, held))?;
        let view = TypedExprKind::Cast {
            value,
            target_ty: ty.clone(),
            check: None,
        };
        let view = self.push_expr(view, span, ty.clone())?;
        self.externals.member_casts.insert(view);
        Ok(view)
    }

    /// The statement that tests `value` at the type `ty`, as a written cast
    /// tests it.
    fn tested_at(&mut self, span: Span, value: ExprId, ty: &Type) -> Step<StmtId> {
        let check = Some(Box::new(self.cast_check(ty)));
        let target_ty = ty.clone();
        let cast = TypedExprKind::Cast {
            value,
            target_ty,
            check,
        };
        let cast = self.push_expr(cast, span, ty.clone())?;
        self.externals.casts.insert(cast);
        self.push_stmt(TypedStmtKind::Expr(cast), span)
    }
}
