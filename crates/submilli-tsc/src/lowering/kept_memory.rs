//! What the tree's types take, charged to the program's memory, and where the
//! lowering asks whether the program goes on (HRD-002, D-2112).
//!
//! The tree writes a type of no name out at each expression of it, so its
//! memory grows with the types' size and their uses together (D-204). Every
//! type that is built, copied from the memo or put into the tree is charged
//! here, to the allowance that the checker's types are charged to
//! (`checker::work`), and the walks of the lowering stop where it is spent, or
//! where the program's work is.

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

use rustc_hash::FxHashMap;
use submilli_front_end::narrowing::CastInfo;
use submilli_front_end::type_size::for_each_child;
use submilli_front_end::typed_ast::{PostfixTarget, TypedChainPart, TypedExprKind, TypedStmtKind};
use submilli_front_end::{
    CompilerFailure, CompilerStage, DocComment, MangledName, ObjectField, Type, TypeKind,
    TypePredicate, TypeSymbol, TypedFunction, TypedGlobal, ValueKind, ValueSymbol,
};

use super::script::{Lowerer, Step, Stop};
use super::types::Outside;
use crate::ast::Ast;
use crate::global_scope::{type_kind_types, value_types};
use crate::prelude::TypeId;

/// The steps of a lookup by a mangled name, which hashes its text.
pub(super) const LOOKUP_STEPS: usize = 16;
/// The steps of a walk of a type, or of its build, at each of its parts.
pub(super) const STEPS_PER_PART: usize = 4;
/// What the listing of an inherited static by a class takes.
pub(super) const LISTED_STATIC_BYTES: usize = 1_024;
/// The bytes of a type that a walk of it reads in one step.
pub(super) const BYTES_PER_STEP: usize = 16;
/// The bytes of a part of a type: its place in the type that holds it.
const PART_BYTES: usize = std::mem::size_of::<Type>();
/// The fields that a node of an object type's map has room for, and how many
/// of them are used as it is built.
const ROOM_OF_NODE: usize = 11;
const USED_OF_NODE: usize = 8;
/// The bytes of such a node.
const NODE_BYTES: usize =
    (std::mem::size_of::<String>() + std::mem::size_of::<ObjectField>()) * ROOM_OF_NODE;
/// What an allocation takes beside the bytes asked for.
const ALLOCATION_BYTES: usize = 16;
/// The copies of a spread's fields that a literal makes of its value's type: its
/// own, the spread's layout and the literal's.
pub(super) const SPREAD_COPIES: usize = 3;
/// What the tree holds of an expression or a statement beside its type and the
/// names of declarations in it: the node, its own short names and what the
/// tree's tables keep of it. (A node is of 472 or 512 bytes with the type that
/// stands in it, which is charged as a part besides; the room that a list grows
/// by is not touched before nodes fill it.)
const NODE_OF_TREE_BYTES: usize = 512;
/// What it holds of a function or a global beside its types.
const DECLARATION_BYTES: usize = 2_048;
/// The copies of a declaration's name, which its package's stands in: its
/// binding, the tree's, the exports' and the tables that find each of them.
const COPIES_OF_A_NAME: usize = 8;
/// What a package's declaration holds of a value or a type beside its types.
const SYMBOL_BYTES: usize = 1_024;
/// What it holds of a member or a parameter of one beside its type.
const MEMBER_BYTES: usize = 384;
/// What it holds of a variant of an enum beside its texts.
const VARIANT_BYTES: usize = 64;
/// What it holds of a tag of a doc comment beside its text.
const TAG_BYTES: usize = 192;

impl Lowerer<'_, '_> {
    /// Stops the lowering where the program's budget holds a failure, a limit
    /// that its work or its memory meets here among them.
    pub(super) fn check_budget(&mut self) -> Step<()> {
        let steps = self.library.take_steps();
        self.checker.spend(steps);
        if self.checker.out_of_work() {
            return Err(Stop::Failed(failure_of_budget(self.ast)));
        }
        Ok(())
    }

    /// An expression or a statement of the type `ty` is put into the tree.
    pub(super) fn charge_kept(&mut self, ty: Option<&Type>) -> Step<()> {
        let bytes = ty.map_or(0, bytes_of).saturating_add(NODE_OF_TREE_BYTES);
        self.charge_bytes(bytes);
        self.check_budget()
    }

    /// Puts `function` into the tree.
    pub(super) fn add_function(&mut self, function: TypedFunction) {
        let types = function
            .params
            .iter()
            .map(|parameter| bytes_of(&parameter.ty))
            .fold(bytes_of(&function.return_type), usize::saturating_add);
        self.charge_bytes(
            types
                .saturating_add(DECLARATION_BYTES)
                .saturating_add(bytes_of_docs(&function.doc))
                .saturating_add(bytes_of_declared(&function.mangled_name)),
        );
        self.typed_ast.functions.push(function);
    }

    /// Puts `global` into the tree.
    pub(super) fn add_global(&mut self, global: TypedGlobal) {
        self.charge_bytes(
            bytes_of(&global.ty)
                .saturating_add(DECLARATION_BYTES)
                .saturating_add(bytes_of_docs(&global.doc))
                .saturating_add(bytes_of_declared(&global.mangled_name)),
        );
        self.typed_ast.globals.push(global);
    }

    /// The memo of lowered types is `types` again, which was set aside: the
    /// copies that the one in its place kept are gone with it.
    pub(super) fn take_types_back(&mut self, types: FxHashMap<TypeId, Result<Type, Outside>>) {
        let dropped = std::mem::replace(&mut self.lowered_types, types);
        self.checker
            .free_memory(bytes_of_all(dropped.values().flatten()));
    }

    /// `bytes` of types are built.
    pub(super) fn charge_bytes(&self, bytes: usize) {
        self.checker.spend_memory(bytes);
    }
}

/// The failure that the budget of the program `ast` holds.
#[cold]
pub(super) fn failure_of_budget(ast: &Ast) -> CompilerFailure {
    match ast.budget().checkpoint() {
        Err(fatal) => fatal.into_compiler_failure(CompilerStage::Infer),
        // (The budget was asked a moment ago.)
        Ok(()) => CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "lowering: a program stopped with no failure".to_string(),
        },
    }
}

/// The bytes of `name`, which each use of its declaration holds a copy of.
fn name_bytes(name: &MangledName) -> usize {
    name.as_str().len()
}

/// The bytes of `name`, that of a declaration of the program's own, in all that
/// keeps it.
pub(super) fn bytes_of_declared(name: &MangledName) -> usize {
    name_bytes(name).saturating_mul(COPIES_OF_A_NAME)
}

/// The bytes of a copy of `symbol`, a value that a module's surface holds.
pub(super) fn bytes_of_value(symbol: &ValueSymbol) -> usize {
    let mut bytes = name_bytes(&symbol.mangled_name).saturating_add(SYMBOL_BYTES);
    value_types(&symbol.kind, &mut |ty| {
        bytes = bytes
            .saturating_add(bytes_of(ty))
            .saturating_add(MEMBER_BYTES);
    });
    let (ValueKind::Function { doc, .. }
    | ValueKind::Let { doc, .. }
    | ValueKind::Const { doc, .. }) = &symbol.kind;
    bytes.saturating_add(bytes_of_docs(doc))
}

/// The bytes of a copy of `symbol`, a type that a module's surface holds.
pub(super) fn bytes_of_type(symbol: &TypeSymbol) -> usize {
    let mut bytes = name_bytes(&symbol.mangled_name).saturating_add(SYMBOL_BYTES);
    type_kind_types(&symbol.kind, &mut |ty| {
        bytes = bytes
            .saturating_add(bytes_of(ty))
            .saturating_add(MEMBER_BYTES);
    });
    let members = match &symbol.kind {
        TypeKind::Interface {
            methods,
            properties,
            doc,
            ..
        } => bytes_of_docs(doc)
            .saturating_add(bytes_of_docs(
                methods.values().flat_map(|method| &method.doc),
            ))
            .saturating_add(bytes_of_docs(
                properties.values().flat_map(|property| &property.doc),
            )),
        TypeKind::Class {
            fields,
            methods,
            statics,
            static_fields,
            doc,
            ..
        } => {
            let fields = fields.values().chain(static_fields.values());
            let methods = methods.values().chain(statics.values());
            bytes_of_docs(doc)
                .saturating_add(bytes_of_docs(fields.flat_map(|field| &field.doc)))
                .saturating_add(bytes_of_docs(methods.flat_map(|method| &method.doc)))
        }
        TypeKind::NumberEnum { variants, doc } => {
            bytes_of_variants(variants.iter().map(|(name, _)| name.len()))
                .saturating_add(bytes_of_docs(doc))
        }
        TypeKind::StringEnum { variants, doc } => bytes_of_variants(
            variants
                .iter()
                .map(|(name, value)| name.len().saturating_add(value.len())),
        )
        .saturating_add(bytes_of_docs(doc)),
        TypeKind::Alias { doc, .. } => bytes_of_docs(doc),
    };
    bytes.saturating_add(members)
}

/// The bytes of the variants of an enum, whose texts have the lengths `texts`.
fn bytes_of_variants(texts: impl Iterator<Item = usize>) -> usize {
    texts
        .map(|text| text.saturating_add(VARIANT_BYTES))
        .fold(0, usize::saturating_add)
}

/// The bytes of a copy of each of `docs`: its text, and a place for each of its
/// tags.
fn bytes_of_docs<'d>(docs: impl IntoIterator<Item = &'d DocComment>) -> usize {
    docs.into_iter()
        .map(|doc| {
            let tags = [
                doc.params.len(),
                doc.capabilities.len(),
                doc.throws.len(),
                doc.examples.len(),
                doc.unknown_tags.len(),
            ]
            .into_iter()
            .fold(1, usize::saturating_add);
            let text = doc.span.end.saturating_sub(doc.span.start);
            tags.saturating_mul(TAG_BYTES)
                .saturating_add(usize::try_from(text).unwrap_or(usize::MAX))
        })
        .fold(0, usize::saturating_add)
}

/// The bytes of the names of declarations that an expression of the tree holds,
/// each as long as its package's name and its own.
pub(super) fn bytes_of_names(kind: &TypedExprKind) -> usize {
    let (name, private) = match kind {
        TypedExprKind::GlobalRef { mangled, .. }
        | TypedExprKind::FunctionRef { mangled, .. }
        | TypedExprKind::PrivateStaticDefined { mangled }
        | TypedExprKind::Call { mangled, .. }
        | TypedExprKind::GenericCall { mangled, .. }
        | TypedExprKind::ClassValue { class: mangled }
        | TypedExprKind::SuperCtorCall {
            parent: mangled, ..
        }
        | TypedExprKind::SuperMethodCall { owner: mangled, .. }
        | TypedExprKind::SuperGet { owner: mangled, .. }
        | TypedExprKind::InterfacePropertyAccess { iface: mangled, .. }
        | TypedExprKind::NumberEnumMember {
            enum_mangled: mangled,
            ..
        }
        | TypedExprKind::StringEnumMember {
            enum_mangled: mangled,
            ..
        }
        | TypedExprKind::PostfixUnary {
            target: PostfixTarget::Global { mangled, .. },
            ..
        } => (Some(mangled), &None),
        TypedExprKind::MethodCall {
            iface,
            private_name,
            ..
        }
        | TypedExprKind::GenericMethodCall {
            iface,
            private_name,
            ..
        } => (Some(iface), private_name),
        TypedExprKind::FieldAccess { private_name, .. }
        | TypedExprKind::PostfixUnary {
            target: PostfixTarget::Field { private_name, .. },
            ..
        } => (None, private_name),
        TypedExprKind::OptionalChain { parts, .. } => {
            return parts
                .iter()
                .map(|part| match part {
                    TypedChainPart::InterfaceProperty { iface, .. }
                    | TypedChainPart::MethodCall { iface, .. } => name_bytes(iface),
                    _ => 0,
                })
                .fold(0, usize::saturating_add);
        }
        _ => return 0,
    };
    name.map_or(0, name_bytes)
        .saturating_add(private.as_ref().map_or(0, name_bytes))
}

/// The bytes of the texts that an expression of the tree holds at each use of
/// them, which the program may write once: the key of the member that it reads,
/// and a constant's value.
pub(super) fn bytes_of_texts(kind: &TypedExprKind) -> usize {
    match kind {
        TypedExprKind::String(text) | TypedExprKind::BigInt(text) => text.len(),
        TypedExprKind::FieldAccess { name, .. }
        | TypedExprKind::DeleteField { name, .. }
        | TypedExprKind::InterfacePropertyAccess { name, .. }
        | TypedExprKind::NumberEnumMember { variant: name, .. } => name.name.len(),
        TypedExprKind::StringEnumMember { variant, value, .. } => {
            variant.name.len().saturating_add(value.len())
        }
        TypedExprKind::ObjectLiteral { fields, .. } => fields
            .iter()
            .map(|field| field.name.name.len())
            .fold(0, usize::saturating_add),
        _ => 0,
    }
}

/// The bytes of the types that an expression of the tree holds beside its own.
pub(super) fn bytes_of_types(kind: &TypedExprKind) -> usize {
    let predicate = |predicate: &Option<Box<TypePredicate>>| {
        predicate
            .as_ref()
            .map_or(0, |predicate| bytes_of(&predicate.asserted_type))
    };
    let optional = |ty: &Option<Type>| ty.as_ref().map_or(0, bytes_of);
    match kind {
        TypedExprKind::Call { type_predicate, .. }
        | TypedExprKind::MethodCall { type_predicate, .. } => predicate(type_predicate),
        TypedExprKind::CallClosure { type_args, .. }
        | TypedExprKind::SuperMethodCall { type_args, .. }
        | TypedExprKind::InstantiateFunction { type_args, .. } => bytes_of_all(type_args),
        TypedExprKind::GenericCall {
            type_args,
            return_cast,
            type_predicate,
            ..
        }
        | TypedExprKind::GenericMethodCall {
            type_args,
            return_cast,
            type_predicate,
            ..
        } => bytes_of_all(type_args)
            .saturating_add(optional(return_cast))
            .saturating_add(predicate(type_predicate)),
        TypedExprKind::ObjectLiteral { fields, .. } => {
            bytes_of_all(fields.iter().map(|field| &field.ty))
        }
        TypedExprKind::ArrayLiteral { element_ty, .. } => bytes_of(element_ty),
        TypedExprKind::TupleLiteral { element_types, .. } => bytes_of_all(element_types),
        TypedExprKind::Closure {
            params,
            return_type,
            ..
        } => bytes_of_all(params.iter().map(|parameter| &parameter.ty))
            .saturating_add(bytes_of(return_type)),
        TypedExprKind::OptionalChain { parts, .. } => parts
            .iter()
            .map(bytes_of_part)
            .fold(0, usize::saturating_add),
        TypedExprKind::PostfixUnary { target, .. } => bytes_of(match target {
            PostfixTarget::Local { target_ty, .. }
            | PostfixTarget::Global { target_ty, .. }
            | PostfixTarget::Field { target_ty, .. } => target_ty,
            PostfixTarget::Index { elem_ty, .. } => elem_ty,
        }),
        TypedExprKind::Cast {
            target_ty, check, ..
        } => bytes_of(target_ty).saturating_add(check.as_deref().map_or(0, bytes_of)),
        TypedExprKind::InstanceOf { class, .. } => bytes_of(class),
        TypedExprKind::Narrowed { cast_info, .. } => bytes_of_cast(cast_info),
        _ => 0,
    }
}

/// The bytes of `types`.
pub(super) fn bytes_of_all<'t>(types: impl IntoIterator<Item = &'t Type>) -> usize {
    types
        .into_iter()
        .map(bytes_of)
        .fold(0, usize::saturating_add)
}

/// The bytes of the types that `part`, a step of an optional chain, holds.
fn bytes_of_part(part: &TypedChainPart) -> usize {
    let (result, others) = match part {
        TypedChainPart::Call {
            result_ty,
            union_signature,
            ..
        } => (result_ty, union_signature.as_ref().map_or(0, bytes_of)),
        TypedChainPart::MethodCall {
            result_ty,
            type_args,
            ..
        } => (result_ty, bytes_of_all(type_args)),
        TypedChainPart::Constraint { result_ty, .. }
        | TypedChainPart::Field { result_ty, .. }
        | TypedChainPart::InterfaceProperty { result_ty, .. }
        | TypedChainPart::Index { result_ty, .. }
        | TypedChainPart::NonNull { result_ty, .. } => (result_ty, 0),
    };
    bytes_of(result).saturating_add(others)
}

/// The bytes of the types that the cast of a narrowed read holds.
fn bytes_of_cast(cast: &CastInfo) -> usize {
    bytes_of(&cast.from_ty).saturating_add(bytes_of(&cast.to_ty))
}

/// The bytes of the types that a statement of the tree holds.
pub(super) fn bytes_of_statement_types(kind: &TypedStmtKind) -> usize {
    match kind {
        TypedStmtKind::Let { ty, .. }
        | TypedStmtKind::Const { ty, .. }
        | TypedStmtKind::ReboxLocal { ty, .. }
        | TypedStmtKind::ForOf { element_ty: ty, .. }
        | TypedStmtKind::AssignGlobal { target_ty: ty, .. }
        | TypedStmtKind::AssignIndex { elem_ty: ty, .. } => bytes_of(ty),
        TypedStmtKind::AssignLocal {
            target_ty,
            narrowed_shadow_ty,
            ..
        } => bytes_of(target_ty).saturating_add(narrowed_shadow_ty.as_ref().map_or(0, bytes_of)),
        TypedStmtKind::Switch {
            discriminant_ty,
            unmatched,
            ..
        } => bytes_of(discriminant_ty).saturating_add(unmatched.as_ref().map_or(0, |unmatched| {
            bytes_of(&unmatched.values).saturating_add(bytes_of(&unmatched.discriminant_ty))
        })),
        TypedStmtKind::NarrowRegion { cast_info, .. } => bytes_of_cast(cast_info),
        _ => 0,
    }
}

/// [`bytes_of_names`] of a statement.
pub(super) fn bytes_of_statement_names(kind: &TypedStmtKind) -> usize {
    match kind {
        TypedStmtKind::AssignGlobal { mangled, .. } => name_bytes(mangled),
        TypedStmtKind::AssignField {
            name, private_name, ..
        } => private_name
            .as_ref()
            .map_or(0, name_bytes)
            .saturating_add(name.name.len()),
        TypedStmtKind::SuperSet { owner, .. } => name_bytes(owner),
        _ => 0,
    }
}

/// The bytes that `ty` holds beside its own place.
pub(super) fn bytes_of(ty: &Type) -> usize {
    let mut bytes = 0_usize;
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        bytes = bytes
            .saturating_add(own_bytes(ty))
            .saturating_add(PART_BYTES);
        for_each_child(ty, |child| pending.push(child));
    }
    bytes
}

/// The bytes of `layout`, an object type whose fields were collected at once:
/// their map's nodes are full, where one that grew a field at a time has less in
/// each.
pub(super) fn bytes_of_layout(layout: &Type) -> usize {
    let Type::Object { fields, .. } = layout else {
        return bytes_of(layout);
    };
    let grown = fields.len().saturating_add(USED_OF_NODE - 1) / USED_OF_NODE;
    let full = fields.len().saturating_add(ROOM_OF_NODE - 1) / ROOM_OF_NODE;
    bytes_of(layout).saturating_sub(grown.saturating_sub(full).saturating_mul(NODE_BYTES))
}

/// The bytes that `ty` holds beside its own place and its parts: its names, and
/// the nodes of an object type's map.
fn own_bytes(ty: &Type) -> usize {
    match ty {
        Type::Object { fields, .. } => texts_bytes(fields.keys().map(String::as_str))
            .saturating_add(
                (fields.len().saturating_add(USED_OF_NODE - 1) / USED_OF_NODE)
                    .saturating_mul(NODE_BYTES)
                    // (The type of each is a part, which `bytes_of` counts.)
                    .saturating_sub(fields.len().saturating_mul(PART_BYTES)),
            ),
        Type::StringLiteral(text)
        | Type::BigIntLiteral(text)
        | Type::TypeVar(text)
        | Type::GenericParam { name: text, .. }
        | Type::Mapped { key: text, .. } => texts_bytes([text.as_str()]),
        Type::TemplateLiteral { parts: texts, .. } | Type::Conditional { infers: texts, .. } => {
            texts_bytes(texts.iter().map(String::as_str))
        }
        Type::InterfaceRef {
            mangled,
            package,
            name,
            ..
        }
        | Type::ClassRef {
            mangled,
            package,
            name,
            ..
        }
        | Type::Alias {
            mangled,
            package,
            name,
            ..
        }
        | Type::AliasRef {
            mangled,
            package,
            name,
            ..
        }
        | Type::NumberEnum {
            mangled,
            package,
            name,
            ..
        }
        | Type::StringEnum {
            mangled,
            package,
            name,
            ..
        } => texts_bytes([mangled.as_str(), package.0.as_str(), name.as_str()]),
        _ => 0,
    }
}

/// The bytes of `texts` that a type owns, each an allocation of its own.
fn texts_bytes<'a>(texts: impl IntoIterator<Item = &'a str>) -> usize {
    texts
        .into_iter()
        .filter(|text| !text.is_empty())
        .map(|text| text.len().saturating_add(ALLOCATION_BYTES))
        .fold(0, usize::saturating_add)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use submilli_front_end::doc_comment::doc;
    use submilli_front_end::{ExprId, FileId, Ident, ObjectField, Span, mangle};

    use super::*;

    fn span() -> Span {
        Span::new(FileId(0), 0, 1).unwrap()
    }

    /// What each use of a declaration copies has the length of its texts: the key
    /// that a read names, the value of an enum's member, a doc comment.
    #[test]
    fn the_texts_of_a_copy_are_its_memory() {
        let long = "x".repeat(10_000);
        let read = |name: &str| TypedExprKind::FieldAccess {
            receiver: ExprId(0),
            name: Ident {
                name: name.to_string(),
                span: span(),
            },
            private_name: None,
        };
        assert_eq!(bytes_of_texts(&read(&long)), 10_000);
        assert_eq!(bytes_of_texts(&TypedExprKind::String(long.clone())), 10_000);

        let value = |text: &str| ValueSymbol {
            name: "f".to_string(),
            mangled_name: mangle::package_symbol("m", "f"),
            declaration_span: span(),
            kind: ValueKind::Const {
                ty: Type::Number,
                doc: doc(FileId(0), text),
            },
            type_only: false,
        };
        let without = bytes_of_value(&value(""));
        assert!(bytes_of_value(&value(&format!("/** {long} */"))) >= without + 10_000);
        let variant = |name: &str, value: &str| TypeSymbol {
            name: "E".to_string(),
            mangled_name: mangle::package_symbol("m", "E"),
            declaration_span: span(),
            kind: TypeKind::StringEnum {
                variants: vec![(name.to_string(), value.to_string())],
                doc: None,
            },
            type_only: false,
        };
        assert_eq!(
            bytes_of_type(&variant(&long, &long)),
            bytes_of_type(&variant("", "")) + 20_000
        );
    }

    /// The nodes of a map of fields that were collected at once are full, which
    /// those of one that grew are not; each field is counted once in either.
    #[test]
    fn a_layout_collected_at_once_takes_less_than_one_that_grew() {
        let layout = |count: usize| Type::Object {
            fields: (0..count)
                .map(|at| (format!("f{at:04}"), ObjectField::required(Type::Number)))
                .collect(),
            index: None,
            more_indexes: Vec::new(),
        };
        let (grown, full) = (bytes_of(&layout(1_100)), bytes_of_layout(&layout(1_100)));
        assert!(full < grown);
        // (100 full nodes, and each field's name.)
        let least = 100 * NODE_BYTES + 1_100 * 5;
        assert!((least..least * 5 / 4).contains(&full), "{full} {least}");
        assert_eq!(bytes_of_layout(&Type::Number), bytes_of(&Type::Number));
    }
}
