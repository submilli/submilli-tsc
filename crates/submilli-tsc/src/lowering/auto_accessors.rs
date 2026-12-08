//! Auto-accessors (`accessor x = 0`, INT-130, D-427): a property of a
//! getter and a setter over a private storage field, as JavaScript defines
//! one (and TypeScript's emit below ES2022 writes it out).
//!
//! The class's entry has the property (`x`, of the declared type, an
//! accessor's: its getter and setter halves), and a private field of its
//! own, the storage (`#x accessor storage`, a name no source writes, as a
//! private name is an identifier: no member of the class has it, and the
//! `.d.ts` rendering of a package's class tells it from a private name
//! the class declares, I-644), which the declaration's initializer
//! initializes in the place of the declaration among the fields. Each half's body is the one
//! JavaScript gives it: the getter reads the storage of `this`, the setter
//! writes it. A static one is a static accessor (its halves functions of
//! the tree, `classes`' `static_accessor_function`) over a private static
//! storage field; its copy for a subclass (`static_copies`) throws the
//! `TypeError` JavaScript's halves throw there, since `this`, the
//! subclass, has no storage of its own.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use submilli_front_end::typed_ast::{
    TypedClassAccessor, TypedExprKind, TypedFunction, TypedParam, TypedStmtKind,
};
use submilli_front_end::{Ident, MangledName, Type, Visibility};

use super::declarations::ScriptType;
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{ModifierFlags, Node, SyntaxKind};

/// Whether the class member `member` is an auto-accessor (`accessor x`).
pub(super) fn is_auto_accessor(ast: &crate::ast::Ast, member: Node) -> bool {
    member.kind(ast) == SyntaxKind::PropertyDeclaration
        && member
            .modifier_flags(ast)
            .intersects(ModifierFlags::ACCESSOR)
}

/// The end of an auto-accessor's storage's name, after the accessor's
/// (`#x accessor storage`): its spaces make a name no private name a
/// source writes holds, an identifier's (D-758).
const STORAGE_SUFFIX: &str = " accessor storage";

/// Whether `name`, of a class's private-name member, is an auto-accessor's
/// storage's: one of a space, which no identifier holds (D-758).
pub(crate) fn is_auto_accessor_storage(name: &str) -> bool {
    name.contains(' ')
}

/// The name of the setter's parameter of an auto-accessor.
pub(super) const VALUE: &str = "value";

impl Lowerer<'_, '_> {
    /// The private name of the storage of the auto-accessor `member`:
    /// `#<name> accessor storage` (its name without a `#`; see
    /// [`STORAGE_SUFFIX`]), with `_` after it while another member of its
    /// class, or the storage of an auto-accessor before it, has that name.
    /// Each class's names are decided once, in the order of its members.
    pub(super) fn auto_accessor_storage(&mut self, member: Node) -> Option<String> {
        if let Some(storage) = self.auto_accessor_storages.get(&member) {
            return Some(storage.clone());
        }
        let ast = self.ast;
        let class = member.parent(ast);
        let members: Vec<Node> = class.members(ast).iter().collect();
        // (The storage's name begins with `#`, which only a named
        // member's name can: no constructor's parameter property.)
        let mut taken: rustc_hash::FxHashSet<String> = members
            .iter()
            .filter(|other| {
                matches!(
                    other.kind(ast),
                    SyntaxKind::PropertyDeclaration
                        | SyntaxKind::MethodDeclaration
                        | SyntaxKind::GetAccessor
                        | SyntaxKind::SetAccessor
                )
            })
            .filter_map(|&other| self.class_member_name(other))
            .collect();
        // A second auto-accessor of a name and side (the pin's TS2300) is
        // refused as a second declaration (`classes`' `build_class_member`):
        // it has no storage, so that a class of many has no more names to
        // try than members of other names (a name, its private name, each
        // static and not, share a storage's text).
        let mut named: rustc_hash::FxHashSet<(String, bool)> = rustc_hash::FxHashSet::default();
        for other in members {
            if !is_auto_accessor(ast, other) {
                continue;
            }
            let Some(name) = self.class_member_name(other) else {
                continue;
            };
            let is_static = other.modifier_flags(ast).intersects(ModifierFlags::STATIC);
            if !named.insert((name.clone(), is_static)) {
                continue;
            }
            // (Each `_` makes a name `taken` does not hold yet, or one more
            // of its names: at most as many as it holds.)
            let mut storage = format!("#{}{STORAGE_SUFFIX}", name.trim_start_matches('#'));
            while !taken.insert(storage.clone()) {
                storage.push('_');
            }
            self.auto_accessor_storages.insert(other, storage);
        }
        self.auto_accessor_storages.get(&member).cloned()
    }

    /// The halves of the instance's auto-accessor `member` (named `name`,
    /// of the type `ty`) of the class `owner`, whose storage is `storage`:
    /// the getter that reads it on `this` and the setter that writes its
    /// parameter there; of an abstract one, each of an empty body (the
    /// contract's abstract accessor).
    pub(super) fn auto_accessor_halves(
        &mut self,
        member: Node,
        (owner, instance): (&MangledName, &Type),
        (name, ty, storage): (&Ident, &Type, Option<&str>),
    ) -> Step<[TypedClassAccessor; 2]> {
        let ast = self.ast;
        let span = self.span(member)?;
        let private_name = super::classes::is_private_name_member(ast, member);
        let visibility = super::classes::member_visibility(ast, member);
        let abstract_member = member
            .modifier_flags(ast)
            .intersects(ModifierFlags::ABSTRACT);
        let param = value_param(ty, name);
        let (getter, setter) = match storage {
            Some(storage) => {
                let storage = Ident {
                    name: storage.to_string(),
                    span: name.span,
                };
                self.externals
                    .class_fields
                    .insert((owner.clone(), storage.name.clone()));
                let getter = self.below(member, 1, |lowerer| {
                    let this = lowerer.push_expr(TypedExprKind::This, span, instance.clone())?;
                    let read = lowerer.push_expr(
                        TypedExprKind::FieldAccess {
                            receiver: this,
                            name: storage.clone(),
                            private_name: Some(owner.clone()),
                        },
                        span,
                        ty.clone(),
                    )?;
                    let back = lowerer.push_stmt(TypedStmtKind::Return(Some(read)), span)?;
                    lowerer.push_stmt(TypedStmtKind::Block(vec![back]), span)
                })?;
                let setter = self.below(member, 1, |lowerer| {
                    let this = lowerer.push_expr(TypedExprKind::This, span, instance.clone())?;
                    let value = lowerer.push_expr(
                        TypedExprKind::LocalRef {
                            ident: param.name.clone(),
                            boxed: false,
                        },
                        span,
                        ty.clone(),
                    )?;
                    let write = lowerer.push_stmt(
                        TypedStmtKind::AssignField {
                            receiver: this,
                            name: storage.clone(),
                            value,
                            private_name: Some(owner.clone()),
                        },
                        span,
                    )?;
                    lowerer.push_stmt(TypedStmtKind::Block(vec![write]), span)
                })?;
                (getter, setter)
            }
            None => (
                self.push_stmt(TypedStmtKind::Block(Vec::new()), span)?,
                self.push_stmt(TypedStmtKind::Block(Vec::new()), span)?,
            ),
        };
        self.collect_shapes(ty);
        Ok([
            TypedClassAccessor::Getter {
                abstract_member,
                private_name,
                name: name.clone(),
                ret_ty: ty.clone(),
                visibility,
                body: getter,
            },
            TypedClassAccessor::Setter {
                abstract_member,
                private_name,
                name: name.clone(),
                param,
                visibility,
                body: setter,
            },
        ])
    }

    /// The function of a half (the getter where `is_getter` says) of the
    /// static auto-accessor `member` of the class `script_type`, named
    /// `mangled`: it reads or writes the class's private static storage;
    /// in a copy for a subclass (the walk's class context runs on another
    /// class, `static_copies`), it throws JavaScript's `TypeError`, as the
    /// subclass has no storage of its own.
    pub(super) fn auto_accessor_function(
        &mut self,
        script_type: &ScriptType,
        member: Node,
        is_getter: bool,
        mangled: MangledName,
    ) -> Step<TypedFunction> {
        let name = self.member_ident(member)?;
        let span = self.span(member)?;
        let owner = &script_type.entry().mangled_name;
        let (Some(storage), Some(entry)) =
            (self.auto_accessor_storage(member), script_type.built())
        else {
            return Err(Stop::Failed(internal("an auto-accessor has no storage")));
        };
        let submilli_front_end::TypeKind::Class { static_fields, .. } = &entry.kind else {
            return Err(Stop::Failed(internal("a class's entry is no class")));
        };
        let Some(sig) = static_fields.get(&storage) else {
            return Err(Stop::Failed(internal(
                "an auto-accessor's storage is not in its entry",
            )));
        };
        let ty = sig.ty.clone();
        let param = value_param(&ty, &name);
        let elsewhere = self
            .class_context
            .as_ref()
            .and_then(|context| context.running.as_ref())
            .is_some_and(|running| running != owner);
        let body = if elsewhere {
            let message = if is_getter {
                format!(
                    "Cannot read private member {storage} from an object whose class did not declare it"
                )
            } else {
                format!(
                    "Cannot write private member {storage} to an object whose class did not declare it"
                )
            };
            self.in_member(member, |lowerer| lowerer.throw_type_error(member, message))?
        } else {
            let global = Ident {
                name: format!("{}.{storage}", script_type.name()),
                span: name.span,
            };
            let global_name = submilli_front_end::mangle::static_member(owner, &storage);
            self.in_member(member, |lowerer| {
                lowerer.below(member, 1, |lowerer| {
                    let statement = if is_getter {
                        let read = lowerer.push_expr(
                            TypedExprKind::GlobalRef {
                                mangled: global_name.clone(),
                                name: global.clone(),
                            },
                            span,
                            ty.clone(),
                        )?;
                        lowerer.push_stmt(TypedStmtKind::Return(Some(read)), span)?
                    } else {
                        let value = lowerer.push_expr(
                            TypedExprKind::LocalRef {
                                ident: param.name.clone(),
                                boxed: false,
                            },
                            span,
                            ty.clone(),
                        )?;
                        lowerer.push_stmt(
                            TypedStmtKind::AssignGlobal {
                                ident: global.clone(),
                                mangled: global_name.clone(),
                                target_ty: ty.clone(),
                                value,
                            },
                            span,
                        )?
                    };
                    lowerer.push_stmt(TypedStmtKind::Block(vec![statement]), span)
                })
            })?
        };
        self.collect_shapes(&ty);
        let half = if is_getter { "get" } else { "set" };
        Ok(TypedFunction {
            name: Ident {
                name: format!("{}.{half} {}", script_type.name(), name.name),
                span: name.span,
            },
            mangled_name: mangled,
            generics: submilli_front_end::GenericParameters::default(),
            params: if is_getter { Vec::new() } else { vec![param] },
            return_type: if is_getter { ty } else { Type::Void },
            type_predicate: None,
            body,
            doc: None,
            span,
        })
    }
}

/// The setter's parameter of an auto-accessor named `name`, of the type
/// `ty`.
fn value_param(ty: &Type, name: &Ident) -> TypedParam {
    TypedParam {
        name: Ident {
            name: VALUE.to_string(),
            span: name.span,
        },
        optional: false,
        ty: ty.clone(),
        boxed: false,
        rest: false,
        default: None,
    }
}

/// The visibility of an auto-accessor's storage: a private name's.
pub(super) const STORAGE_VISIBILITY: Visibility = Visibility::Private;

/// An internal failure of the lowering of auto-accessors.
fn internal(message: &str) -> submilli_front_end::compiler_error::CompilerFailure {
    submilli_front_end::compiler_error::CompilerFailure::Internal {
        stage: submilli_front_end::compiler_error::CompilerStage::Infer,
        span: None,
        message: format!("lowering: {message}"),
    }
}
