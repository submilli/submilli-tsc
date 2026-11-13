//! `submilli_tsc_contract`: this repository's copy of the runtime contract
//! (D-022, `docs/runtime-contract.md`): the types that the compiler API of
//! `submilli-engine` (upstream, `~/git/submilli-public`) carries, mirrored at
//! the pinned commit field for field and name for name. `PROVENANCE.tsv`
//! records each mirrored upstream file with its blob hash, and
//! `NOT-MIRRORED.tsv` the items of those files left out, none of them
//! contract surface (D-090). `scripts/check-contract.py` checks the hashes
//! at the pin and recomputes the items left out.
//!
//! Every module has upstream's path and every item upstream's name, fields,
//! variants, field order, derives, serde attributes and doc comments; the
//! crate root re-exports what upstream's root re-exports of them. Code here
//! meets this repository's no-panic rules, so an upstream body that indexes,
//! casts or does unchecked arithmetic is written with checked operations that
//! give the same results. A difference from upstream in shape, content or
//! behavior needs an `Approved` row of `docs/contract-divergences.md`.
//!
//! The entry points are the facade's (`submilli_tsc::compile`,
//! `submilli_tsc::typechecker::infer`); this crate has no compiler in it and
//! depends on nothing of this repository.

#![allow(clippy::pedantic)]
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

/// The upstream commit this crate mirrors (D-081, D-126, D-130, D-221):
/// `submilli/submilli-runtime` main of 2026-11-13, "SUB-2110: Allow several
/// index signatures per object type".
pub const UPSTREAM_COMMIT: &str = "b13b17275db3e0d498f77491583b624a2f01c9bc";

pub mod arena;
pub(crate) mod artifact_f64;
pub mod ast;
pub mod compiler_error;
pub mod compiler_limits;
pub mod diagnostics;
pub mod doc_comment;
pub(crate) mod literal_units;
pub(crate) mod lower_local_types;
pub mod mangle;
pub mod package_declaration;
pub mod rendering;
pub(crate) mod runtime;
pub mod shape;
pub mod source;
pub mod span;
pub mod type_info;
mod type_rendering;
pub mod type_size;
mod type_walk;
pub mod typechecker;
pub mod typed_ast;
pub mod types;

pub use ast::{BinOp, BindingKind, ExprId, Ident, PostfixOp, StmtId, UnOp, Visibility};
pub use diagnostics::{Diagnostic, Severity};
pub use doc_comment::{
    DocCapability, DocCapabilityBinding, DocCapabilityBindingKind, DocCapabilityDiagnostic,
    DocCapabilityLiteral, DocComment, DocParam, DocReturns, DocText, DocUnknownTag, RawDoc, doc,
    parse_doc_comment,
};
pub use mangle::MangledName;
pub use package_declaration::{
    AccessorSig, ClassExtends, DefaultValue, Dispatch, EnumVariantValue, FieldSig,
    GenericParameters, MethodOverload, MethodSig, NamespaceSymbol, PackageDeclaration, Param,
    PropertySig, RuntimeFunction, TypeKind, TypeSymbol, ValueKind, ValueSymbol, VirtualDispatch,
};
pub use shape::Shape;
pub use source::{ModulePath, SourceFile, Sources};
pub use span::{FileId, LineIndex, Span};
pub use type_info::{FieldInfo, TypeInfo, TypeInfoId, TypeInfoIndex, TypeInfoKind, TypeInfoTable};
pub use typed_ast::{
    CapturedVar, ClosureBody, EnumVariantPayload, ExportEntry, ExportKind, FieldNarrowingCheck,
    FieldNarrowingTest, FinalizerArgumentCheck, ForOfKind, FunctionArgumentCheck,
    FunctionInvokePlan, GenericArgument, GlobalKind, InterfaceCarrier, InterfaceNarrowingTest,
    InternalModuleExports, Intrinsic, MaybeMissingLocal, PostfixTarget, TypedArrayElement,
    TypedAst, TypedCatchClause, TypedChainPart, TypedClassAccessor, TypedClassConstructor,
    TypedClassDecl, TypedClassField, TypedClassMethod, TypedExpr, TypedExprKind, TypedFunction,
    TypedGlobal, TypedInterfaceDecl, TypedInterfaceMember, TypedNumberEnumDecl,
    TypedNumberEnumMember, TypedObjectFieldOrigin, TypedObjectFieldSource, TypedObjectLiteralField,
    TypedObjectMember, TypedParam, TypedStmt, TypedStmtKind, TypedStringEnumDecl,
    TypedStringEnumMember, TypedSwitchCase, TypedSwitchValue, TypedTypeAliasDecl, TypedTypeDecl,
    TypeofTagKind,
};
pub use types::{
    IndexSignature, ObjectField, Package, PredicateKind, TupleType, Type, TypePredicate,
    split_index_signatures, stored_index_signatures,
};
