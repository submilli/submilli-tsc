//! The parity harness of the runtime contract (INT-001, D-022, D-094).
//!
//! [`Mirror`] converts each type of `submilli_tsc_contract` (ours) to and
//! from upstream's (`submilli_engine` at the contract pin). A conversion
//! destructures both sides exhaustively, without `..` or a wildcard arm, so
//! a field or variant added, removed or renamed on either side fails to
//! compile. The few types whose fields upstream keeps private
//! (`MangledName`, `ModulePath`, `Sources`, `LineIndex`, and the two arenas
//! of `TypedAst`) convert through their public API instead; the round trip
//! tests compare their `Debug` output, which shows every field, with
//! upstream's. `Sources` and its `SourceFile`s, which derive no `Debug`, are
//! compared through their public API (paths, texts, line indexes, ids in
//! order). `DiagnosticView`, a borrowed view, is checked for its field list
//! only (`shape_checks`); `RenderedText`, `TypeInfoIndex`, `TypeLimits` and
//! `TypeBudget`, whose fields are private and which have no constructor
//! from values, are compared by behavior and `Debug` in `tests/surface.rs`.
//!
//! Nothing of this crate ships: it is its own workspace, and only
//! `scripts/check.sh` (`parity`) builds it.

use std::collections::{BTreeMap, BTreeSet};

pub use submilli_engine as up;
pub use submilli_tsc_contract as ours;

/// A type of ours and its upstream counterpart.
pub trait Mirror: Sized {
    type Upstream;
    fn to_upstream(self) -> Self::Upstream;
    fn from_upstream(upstream: Self::Upstream) -> Self;
}

macro_rules! identity {
    ($($t:ty),* $(,)?) => {$(
        impl Mirror for $t {
            type Upstream = $t;
            fn to_upstream(self) -> $t {
                self
            }
            fn from_upstream(upstream: $t) -> $t {
                upstream
            }
        }
    )*};
}

identity!(
    String,
    bool,
    u8,
    u16,
    u32,
    u64,
    usize,
    i32,
    i64,
    f64,
    char,
    &'static str,
    std::collections::TryReserveError,
);

impl<T: Mirror> Mirror for Vec<T> {
    type Upstream = Vec<T::Upstream>;
    fn to_upstream(self) -> Self::Upstream {
        self.into_iter().map(Mirror::to_upstream).collect()
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        upstream.into_iter().map(Mirror::from_upstream).collect()
    }
}

impl<T: Mirror> Mirror for Option<T> {
    type Upstream = Option<T::Upstream>;
    fn to_upstream(self) -> Self::Upstream {
        self.map(Mirror::to_upstream)
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        upstream.map(Mirror::from_upstream)
    }
}

impl<T: Mirror> Mirror for Box<T> {
    type Upstream = Box<T::Upstream>;
    fn to_upstream(self) -> Self::Upstream {
        Box::new((*self).to_upstream())
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        Box::new(T::from_upstream(*upstream))
    }
}

impl<K: Mirror + Ord, V: Mirror> Mirror for BTreeMap<K, V>
where
    K::Upstream: Ord,
{
    type Upstream = BTreeMap<K::Upstream, V::Upstream>;
    fn to_upstream(self) -> Self::Upstream {
        self.into_iter()
            .map(|(key, value)| (key.to_upstream(), value.to_upstream()))
            .collect()
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        upstream
            .into_iter()
            .map(|(key, value)| (K::from_upstream(key), V::from_upstream(value)))
            .collect()
    }
}

impl<T: Mirror + Ord> Mirror for BTreeSet<T>
where
    T::Upstream: Ord,
{
    type Upstream = BTreeSet<T::Upstream>;
    fn to_upstream(self) -> Self::Upstream {
        self.into_iter().map(Mirror::to_upstream).collect()
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        upstream.into_iter().map(Mirror::from_upstream).collect()
    }
}

impl<A: Mirror, B: Mirror> Mirror for (A, B) {
    type Upstream = (A::Upstream, B::Upstream);
    fn to_upstream(self) -> Self::Upstream {
        (self.0.to_upstream(), self.1.to_upstream())
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        (A::from_upstream(upstream.0), B::from_upstream(upstream.1))
    }
}

impl<A: Mirror, B: Mirror, C: Mirror> Mirror for (A, B, C) {
    type Upstream = (A::Upstream, B::Upstream, C::Upstream);
    fn to_upstream(self) -> Self::Upstream {
        (
            self.0.to_upstream(),
            self.1.to_upstream(),
            self.2.to_upstream(),
        )
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        (
            A::from_upstream(upstream.0),
            B::from_upstream(upstream.1),
            C::from_upstream(upstream.2),
        )
    }
}

/// A struct with named fields: both sides destructured with every field.
macro_rules! mirror_struct {
    ($ours:path => $up:path { $($field:ident),* $(,)? }) => {
        impl Mirror for $ours {
            type Upstream = $up;
            fn to_upstream(self) -> $up {
                type O = $ours;
                type U = $up;
                let O { $($field),* } = self;
                U { $($field: Mirror::to_upstream($field)),* }
            }
            fn from_upstream(upstream: $up) -> Self {
                type O = $ours;
                type U = $up;
                let U { $($field),* } = upstream;
                O { $($field: Mirror::from_upstream($field)),* }
            }
        }
    };
}

/// A struct with named fields that implements `Drop`, so its fields cannot
/// move out: both sides destructured by reference, with every field, and
/// each field cloned.
macro_rules! mirror_struct_by_ref {
    ($ours:path => $up:path { $($field:ident),* $(,)? }) => {
        impl Mirror for $ours {
            type Upstream = $up;
            fn to_upstream(self) -> $up {
                type O = $ours;
                type U = $up;
                let O { $($field),* } = &self;
                U { $($field: Mirror::to_upstream($field.clone())),* }
            }
            fn from_upstream(upstream: $up) -> Self {
                type O = $ours;
                type U = $up;
                let U { $($field),* } = &upstream;
                O { $($field: Mirror::from_upstream($field.clone())),* }
            }
        }
    };
}

/// A tuple struct of one public field.
macro_rules! mirror_newtype {
    ($ours:path => $up:path) => {
        impl Mirror for $ours {
            type Upstream = $up;
            fn to_upstream(self) -> $up {
                type O = $ours;
                type U = $up;
                let O { 0: value } = self;
                U {
                    0: Mirror::to_upstream(value),
                }
            }
            fn from_upstream(upstream: $up) -> Self {
                type O = $ours;
                type U = $up;
                let U { 0: value } = upstream;
                O {
                    0: Mirror::from_upstream(value),
                }
            }
        }
    };
}

/// An enum: every variant matched on both sides, with every field.
macro_rules! mirror_enum {
    ($ours:path => $up:path {
        $( $variant:ident $( ( $($t:ident),* ) )? $( { $($f:ident),* } )? ),* $(,)?
    }) => {
        impl Mirror for $ours {
            type Upstream = $up;
            fn to_upstream(self) -> $up {
                type O = $ours;
                type U = $up;
                match self {
                    $( O::$variant $( ( $($t),* ) )? $( { $($f),* } )? =>
                        U::$variant $( ( $(Mirror::to_upstream($t)),* ) )? $( { $($f: Mirror::to_upstream($f)),* } )?, )*
                }
            }
            fn from_upstream(upstream: $up) -> Self {
                type O = $ours;
                type U = $up;
                match upstream {
                    $( U::$variant $( ( $($t),* ) )? $( { $($f),* } )? =>
                        O::$variant $( ( $(Mirror::from_upstream($t)),* ) )? $( { $($f: Mirror::from_upstream($f)),* } )?, )*
                }
            }
        }
    };
}

mirror_enum!(ours::arena::ArenaKind => up::arena::ArenaKind {
    Expressions,
    Statements,
    TypedExpressions,
    TypedStatements,
});
mirror_enum!(ours::arena::ArenaOperation => up::arena::ArenaOperation {
    Read,
    Mutate,
    Allocate,
    Iterate,
});
mirror_enum!(ours::arena::ArenaError => up::arena::ArenaError {
    InvalidId { arena, operation, id, len },
    Capacity { arena, operation, len, max_nodes },
    Allocation { arena, len, source },
});
mirror_newtype!(ours::ast::ExprId => up::ast::ExprId);
mirror_newtype!(ours::ast::StmtId => up::ast::StmtId);
mirror_struct!(ours::ast::Ident => up::ast::Ident { name, span });
mirror_enum!(ours::ast::PostfixOp => up::ast::PostfixOp {
    Inc,
    Dec,
    NonNullAssert,
});
mirror_enum!(ours::ast::BinOp => up::ast::BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    UnsignedShr,
    Eq,
    NotEq,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    In,
    NullishCoalesce,
});
mirror_enum!(ours::ast::UnOp => up::ast::UnOp {
    Not,
    BitNot,
    Neg,
    Pos,
});
mirror_enum!(ours::ast::BindingKind => up::ast::BindingKind {
    Let,
    Const,
});
mirror_enum!(ours::ast::Visibility => up::ast::Visibility {
    Public,
    Private,
});
mirror_enum!(ours::compiler_error::CompilerStage => up::compiler_error::CompilerStage {
    Parse,
    Infer,
    Codegen,
});
mirror_enum!(ours::compiler_error::CompilerFailure => up::compiler_error::CompilerFailure {
    Limit { stage, span, message, help },
    Internal { stage, span, message },
});
mirror_struct!(ours::compiler_error::CompileError => up::compiler_error::CompileError { diagnostics, fatal });
mirror_struct!(ours::compiler_limits::UnsupportedClosureArity => up::compiler_limits::UnsupportedClosureArity { actual });
mirror_enum!(ours::diagnostics::Severity => up::diagnostics::Severity {
    Error,
    Warning,
});
mirror_struct!(ours::diagnostics::Diagnostic => up::diagnostics::Diagnostic { severity, span, message, help, notes });
mirror_struct!(ours::doc_comment::RawDoc => up::doc_comment::RawDoc { text, span });
mirror_struct!(ours::doc_comment::DocComment => up::doc_comment::DocComment { span, summary, params, returns, capabilities, throws, deprecated, examples, unknown_tags });
mirror_struct!(ours::doc_comment::DocParam => up::doc_comment::DocParam { tag_span, name, name_span, description });
mirror_struct!(ours::doc_comment::DocReturns => up::doc_comment::DocReturns { tag_span, description });
mirror_struct!(ours::doc_comment::DocCapability => up::doc_comment::DocCapability { tag_span, capability, capability_span, bindings, description, diagnostics });
mirror_struct!(ours::doc_comment::DocCapabilityBinding => up::doc_comment::DocCapabilityBinding { field, field_span, kind });
mirror_enum!(ours::doc_comment::DocCapabilityBindingKind => up::doc_comment::DocCapabilityBindingKind {
    Parameter { param, path, span },
    Type { name, span },
    Literal { value, span },
});
mirror_enum!(ours::doc_comment::DocCapabilityLiteral => up::doc_comment::DocCapabilityLiteral {
    String(f0),
    Number(f0),
    Boolean(f0),
    Null,
});
mirror_struct!(ours::doc_comment::DocCapabilityDiagnostic => up::doc_comment::DocCapabilityDiagnostic { span, message });
mirror_struct!(ours::doc_comment::DocText => up::doc_comment::DocText { tag_span, text });
mirror_struct!(ours::doc_comment::DocUnknownTag => up::doc_comment::DocUnknownTag { tag_span, name, text });
mirror_enum!(ours::package_declaration::VirtualDispatch => up::package_declaration::VirtualDispatch {
    Mcp { server },
    Tools,
});
mirror_struct!(ours::package_declaration::PackageDeclaration => up::package_declaration::PackageDeclaration { runtime_functions, runtime_globals, package_name, virtual_dispatch, values, types, runtime_types, runtime_generics, shapes, namespaces, closure_caches });
mirror_struct!(ours::package_declaration::RuntimeFunction => up::package_declaration::RuntimeFunction { params, ret });
mirror_struct!(ours::package_declaration::ValueSymbol => up::package_declaration::ValueSymbol { name, mangled_name, declaration_span, kind });
mirror_struct!(ours::package_declaration::Param => up::package_declaration::Param { name, ty, default, optional, rest });
mirror_enum!(ours::package_declaration::DefaultValue => up::package_declaration::DefaultValue {
    Undefined,
    Number(f0),
    OmittedNumber { omitted, undefined },
    OmittedString(f0),
    String(f0),
    Boolean(f0),
    Null,
    EmptyArray,
    EmptyObject,
    GlobalConst(f0),
    EnumVariant { enum_mangled, variant, value },
});
mirror_enum!(ours::package_declaration::EnumVariantValue => up::package_declaration::EnumVariantValue {
    Number(f0),
    String(f0),
});
mirror_enum!(ours::package_declaration::ValueKind => up::package_declaration::ValueKind {
    Function { generics, params, ret, type_predicate, doc },
    Let { ty, doc },
    Const { ty, doc },
});
mirror_struct!(ours::package_declaration::GenericParameters => up::package_declaration::GenericParameters { names, constraints });
mirror_struct!(ours::package_declaration::TypeSymbol => up::package_declaration::TypeSymbol { name, mangled_name, declaration_span, kind });
mirror_enum!(ours::package_declaration::TypeKind => up::package_declaration::TypeKind {
    Interface { extends, generics, methods, properties, index, more_indexes, dispatch, doc },
    NumberEnum { variants, doc },
    StringEnum { variants, doc },
    Alias { generics, ty, doc },
    Class { generics, fields, narrowing_checks, methods, method_visibility, accessors, constructor, constructor_visibility, statics, static_visibility, static_fields, extends, implements, doc },
});
mirror_struct!(ours::package_declaration::ClassExtends => up::package_declaration::ClassExtends { parent, args });
mirror_enum!(ours::package_declaration::Dispatch => up::package_declaration::Dispatch {
    Direct,
    Static,
    VTable,
});
mirror_struct!(ours::package_declaration::MethodSig => up::package_declaration::MethodSig { overloads, optional, generics, params, ret, predicate, doc });
mirror_struct!(ours::package_declaration::MethodOverload => up::package_declaration::MethodOverload { generics, params, ret, predicate });
mirror_enum!(ours::package_declaration::AccessorSig => up::package_declaration::AccessorSig {
    Getter { name, ret_ty },
    Setter { name, param },
});
mirror_struct!(ours::package_declaration::PropertySig => up::package_declaration::PropertySig { ty, readonly, optional, intrinsic, doc });
mirror_struct!(ours::package_declaration::FieldSig => up::package_declaration::FieldSig { ty, visibility, readonly, optional, method, doc });
mirror_struct_by_ref!(ours::package_declaration::NamespaceSymbol => up::package_declaration::NamespaceSymbol { name, mangled_prefix, declaration_span, values, types, namespaces, doc });
mirror_enum!(ours::shape::Shape => up::shape::Shape {
    Object { fields, index, more_indexes },
    Array(f0),
    Tuple(f0),
    Union(f0),
});
mirror_enum!(ours::source::SourceError => up::source::SourceError {
    InvalidSpan { span, reason },
    InvalidOffset { offset },
    InvalidPosition { line, col },
    UnknownFile { file },
    SourceLimit { len },
    FileLimit { len },
    Allocation(f0),
});
mirror_enum!(ours::source::RelativeImportError => up::source::RelativeImportError {
    EscapesRoot,
});
mirror_newtype!(ours::span::FileId => up::span::FileId);
mirror_struct!(ours::span::Span => up::span::Span { file, start, end });
mirror_newtype!(ours::type_info::TypeInfoId => up::type_info::TypeInfoId);
mirror_struct!(ours::type_info::TypeInfoTable => up::type_info::TypeInfoTable { package_name, types });
mirror_struct!(ours::type_info::TypeInfo => up::type_info::TypeInfo { id, kind });
mirror_enum!(ours::type_info::TypeInfoKind => up::type_info::TypeInfoKind {
    Null,
    Undefined,
    Boolean,
    Number,
    String,
    NumberLiteral(f0),
    StringLiteral(f0),
    BooleanLiteral(f0),
    Array { element },
    Tuple { elements, optional },
    Object { fields },
    Union { members },
    Unsupported { label },
});
mirror_struct!(ours::type_info::FieldInfo => up::type_info::FieldInfo { name, optional, type_id });
mirror_enum!(ours::type_size::TypeTooLarge => up::type_size::TypeTooLarge {
    InvalidTemplate,
    InvalidIntersection,
    Allocation,
    Nodes,
    Depth,
    NamespaceMetadata,
    Work,
});
mirror_struct!(ours::type_size::TypeExtent => up::type_size::TypeExtent { nodes, depth });
mirror_struct!(ours::typechecker::infer::narrowing::ReferencePath => up::typechecker::infer::narrowing::ReferencePath { root, chain });
mirror_enum!(ours::typechecker::infer::narrowing::BindingId => up::typechecker::infer::narrowing::BindingId {
    Local { name, decl_scope },
    Global(f0),
    This,
});
mirror_newtype!(ours::typechecker::infer::narrowing::ScopeId => up::typechecker::infer::narrowing::ScopeId);
mirror_enum!(ours::typechecker::infer::narrowing::PathElem => up::typechecker::infer::narrowing::PathElem {
    Field(f0),
    Index(f0),
    Key(f0, f1),
});
mirror_enum!(ours::typechecker::infer::narrowing::KeyKind => up::typechecker::infer::narrowing::KeyKind {
    Property,
    Element,
});
mirror_enum!(ours::typechecker::infer::narrowing::LiteralValue => up::typechecker::infer::narrowing::LiteralValue {
    Number(f0),
    String(f0),
    Boolean(f0),
    BigInt(f0),
    Null,
    Undefined,
});
mirror_struct!(ours::typechecker::infer::narrowing::CastInfo => up::typechecker::infer::narrowing::CastInfo { from_ty, to_ty, cast_kind });
mirror_enum!(ours::typechecker::infer::narrowing::CastKind => up::typechecker::infer::narrowing::CastKind {
    NonNull,
    Unbox,
    RefSubtype,
});
mirror_struct!(ours::typed_ast::TypedExpr => up::typed_ast::TypedExpr { kind, span, ty });
mirror_enum!(ours::typed_ast::TypedExprKind => up::typed_ast::TypedExprKind {
    Number(f0),
    BigInt(f0),
    String(f0),
    Boolean(f0),
    Null,
    Undefined,
    This,
    Regex { source, flags },
    LocalRef { ident, boxed },
    LocalNarrowRef { binding, path },
    GlobalRef { mangled, name },
    FunctionRef { mangled, name },
    EffectThen { effect, result },
    Sequence { stmts, result },
    Binary { op, lhs, rhs },
    Unary { op, operand },
    Call { mangled, args, type_predicate },
    CallClosure { callee, args },
    VirtualCall { target, tool, args },
    GenericCall { mangled, type_args, args, return_cast, type_predicate },
    IntrinsicCall { kind, args },
    MethodCall { receiver, iface, name, args, type_predicate },
    SuperCtorCall { parent, args },
    SuperMethodCall { owner, name, args },
    GenericMethodCall { receiver, iface, name, type_args, args, return_cast, type_predicate },
    ObjectLiteral { members, fields },
    ArrayLiteral { elements, element_ty },
    TupleLiteral { elements, element_types },
    FieldAccess { receiver, name },
    InterfacePropertyAccess { receiver, iface, name },
    NumberEnumMember { enum_mangled, variant, value },
    StringEnumMember { enum_mangled, variant, value },
    IndexAccess { receiver, index },
    Closure { runtime_generics, params, return_type, body, captured },
    TypeofTag { value, tag },
    Narrowed { path, source, binding, cast_info, inner },
    Ternary { cond, then_, else_ },
    NullishCoalesce { lhs, rhs },
    OptionalChain { base, parts },
    PostfixUnary { op, target },
    NonNullAssert { value },
    Cast { value, target_ty, check },
    InstanceOf { value, class },
});
mirror_enum!(ours::typed_ast::PostfixTarget => up::typed_ast::PostfixTarget {
    Local { ident, boxed, target_ty },
    Global { name, mangled, target_ty },
    Field { receiver, name, target_ty },
    Index { receiver, index, elem_ty },
});
mirror_enum!(ours::typed_ast::TypedChainPart => up::typed_ast::TypedChainPart {
    Constraint { result_ty, span },
    Field { name, optional, result_ty, span },
    InterfaceProperty { iface, name, optional, result_ty, span },
    Index { idx, optional, result_ty, span },
    Call { args, optional, result_ty, union_signature, span },
    MethodCall { iface, name, args, optional, result_ty, span },
    NonNull { result_ty, span },
});
mirror_struct!(ours::typed_ast::GenericArgument => up::typed_ast::GenericArgument { expr, is_generic });
mirror_struct!(ours::typed_ast::CapturedVar => up::typed_ast::CapturedVar { name, ty, boxed });
mirror_enum!(ours::typed_ast::ClosureBody => up::typed_ast::ClosureBody {
    Expr(f0),
    Block(f0),
});
mirror_struct!(ours::typed_ast::TypedObjectLiteralField => up::typed_ast::TypedObjectLiteralField { name, value });
mirror_struct!(ours::typed_ast::TypedObjectFieldOrigin => up::typed_ast::TypedObjectFieldOrigin { name, source, optional, ty });
mirror_enum!(ours::typed_ast::TypedObjectFieldSource => up::typed_ast::TypedObjectFieldSource {
    Literal(f0),
    Absent(f0),
    Spread { source_index, field_name, source_ty, fallback },
});
mirror_enum!(ours::typed_ast::TypedObjectMember => up::typed_ast::TypedObjectMember {
    Computed { key, value },
    Value(f0),
    Spread { source, by_name },
});
mirror_enum!(ours::typed_ast::TypedArrayElement => up::typed_ast::TypedArrayElement {
    Value(f0),
    Spread(f0),
});
mirror_enum!(ours::typed_ast::TypeofTagKind => up::typed_ast::TypeofTagKind {
    Undefined,
    BigInt,
    Number,
    String,
    Boolean,
    Object,
    Function,
});
mirror_enum!(ours::typed_ast::Intrinsic => up::typed_ast::Intrinsic {
    Assert,
    JsonStringify,
    JsonParse,
    BigIntFromString,
    ToString,
    ToObject,
});
mirror_struct!(ours::typed_ast::TypedStmt => up::typed_ast::TypedStmt { kind, span });
mirror_enum!(ours::typed_ast::ForOfKind => up::typed_ast::ForOfKind {
    Array,
    Iterator,
    Iterable,
});
mirror_enum!(ours::typed_ast::TypedStmtKind => up::typed_ast::TypedStmtKind {
    Let { name, ty, value, boxed, doc },
    ReboxLocal { ident, ty },
    Const { name, ty, value, doc },
    If { condition, then_block, else_block },
    While { condition, body },
    For { init, condition, update, body },
    ForOf { binding_kind, name, element_ty, iter, body, kind },
    DoWhile { body, condition },
    Switch { discriminant, discriminant_ty, cases, default },
    Break,
    Continue,
    Return(f0),
    Throw { value },
    Try { body, catches, finally },
    Expr(f0),
    Block(f0),
    AssignLocal { ident, target_ty, value, boxed, narrowed_shadow_ty },
    AssignGlobal { ident, mangled, target_ty, value },
    AssignField { receiver, name, value },
    AssignIndex { receiver, index, value, elem_ty },
    NarrowRegion { path, source, binding, cast_info, body },
});
mirror_struct!(ours::typed_ast::TypedCatchClause => up::typed_ast::TypedCatchClause { binding, ty, body, boxed, span });
mirror_struct!(ours::typed_ast::TypedSwitchCase => up::typed_ast::TypedSwitchCase { values, body, span });
mirror_enum!(ours::typed_ast::TypedSwitchValue => up::typed_ast::TypedSwitchValue {
    Expr { label, comparison, literal, span },
    String { value, span },
    Number { value, span },
    Boolean { value, span },
    Null { span },
    Undefined { span },
    Enum { enum_name, member, value, span },
});
mirror_enum!(ours::typed_ast::EnumVariantPayload => up::typed_ast::EnumVariantPayload {
    Number(f0),
    String(f0),
});
mirror_struct!(ours::typed_ast::TypedParam => up::typed_ast::TypedParam { name, optional, ty, boxed, rest, default });
mirror_struct!(ours::typed_ast::FinalizerArgumentCheck => up::typed_ast::FinalizerArgumentCheck { target, check });
mirror_struct!(ours::typed_ast::FunctionInvokePlan => up::typed_ast::FunctionInvokePlan { arguments, return_type });
mirror_enum!(ours::typed_ast::FunctionArgumentCheck => up::typed_ast::FunctionArgumentCheck {
    Checked(f0),
    Uncastable { reason },
});
mirror_struct!(ours::typed_ast::InstanceTypeContext => up::typed_ast::InstanceTypeContext { declaration, args });
mirror_struct!(ours::typed_ast::InternalModuleExports => up::typed_ast::InternalModuleExports { values, types, unexported });
mirror_struct!(ours::typed_ast::ExportEntry => up::typed_ast::ExportEntry { public_name, target, kind, span });
mirror_enum!(ours::typed_ast::ExportKind => up::typed_ast::ExportKind {
    Function,
    Global,
    Type,
});
mirror_struct!(ours::typed_ast::TypedGlobal => up::typed_ast::TypedGlobal { name, mangled_name, ty, kind, doc, span });
mirror_enum!(ours::typed_ast::GlobalKind => up::typed_ast::GlobalKind {
    Let,
    Const,
});
mirror_struct!(ours::typed_ast::TypedFunction => up::typed_ast::TypedFunction { name, mangled_name, generics, params, return_type, type_predicate, body, doc, span });
mirror_enum!(ours::typed_ast::TypedTypeDecl => up::typed_ast::TypedTypeDecl {
    Interface(f0),
    Class(f0),
    NumberEnum(f0),
    StringEnum(f0),
    Alias(f0),
});
mirror_struct!(ours::typed_ast::TypedClassDecl => up::typed_ast::TypedClassDecl { name, generics, fields, static_methods, static_fields, constructor, inherited_ctor_params, methods, accessors, extends, implements, mangled_name, doc });
mirror_enum!(ours::typed_ast::TypedClassAccessor => up::typed_ast::TypedClassAccessor {
    Getter { name, ret_ty, visibility, body },
    Setter { name, param, visibility, body },
});
mirror_struct!(ours::typed_ast::TypedClassField => up::typed_ast::TypedClassField { name, ty, visibility, readonly, optional, initializer, auto_assigned, method_signature, narrowing_check, doc });
mirror_struct!(ours::typed_ast::FieldNarrowingCheck => up::typed_ast::FieldNarrowingCheck { declaration, test, minimal_test_target, message });
mirror_struct!(ours::typed_ast::InstantiatedFieldGuard => up::typed_ast::InstantiatedFieldGuard { field, target, check });
mirror_enum!(ours::typed_ast::FieldNarrowingTest => up::typed_ast::FieldNarrowingTest {
    NonNull,
    Shape(f0),
    Interface(f0),
    Substituted,
    Representation,
});
mirror_struct!(ours::typed_ast::InterfaceNarrowingTest => up::typed_ast::InterfaceNarrowingTest { index, more_indexes, members, methods, non_shape_carriers, shape_allowed, nullable, undefined });
mirror_enum!(ours::typed_ast::InterfaceCarrier => up::typed_ast::InterfaceCarrier {
    Number,
    Boolean,
    String,
    BigInt,
    Uint8Array,
    ArrayAny,
    Array(f0),
    FunctionAny,
    Function(f0),
    MapAny,
    Map(f0, f1),
    SetAny,
    Set(f0),
    RegExp,
    RegExpMatch,
    RegExpMatchArray,
    TemporalInstant,
    TemporalDuration,
    TemporalZonedDateTime,
    TemporalPlainDate,
    TemporalPlainTime,
    TemporalPlainDateTime,
    TemporalPlainYearMonth,
    TemporalPlainMonthDay,
    ObjectShape,
    Url,
    FsStat,
    FsPeek,
    FsDirEntry,
    FsInfo,
    FsMountInfo,
    FsFileWriter,
    HttpResponse,
    HttpDownloadResult,
    SessionEntry,
    SessionPage,
});
mirror_struct!(ours::typed_ast::TypedClassConstructor => up::typed_ast::TypedClassConstructor { doc, span, params, body });
mirror_struct!(ours::typed_ast::TypedClassMethod => up::typed_ast::TypedClassMethod { name, generics, params, return_type, body, visibility, doc });
mirror_struct!(ours::typed_ast::TypedInterfaceDecl => up::typed_ast::TypedInterfaceDecl { property_names, index, more_indexes, name, generics, extends, members, doc });
mirror_enum!(ours::typed_ast::TypedInterfaceMember => up::typed_ast::TypedInterfaceMember {
    Method { name, generics, params, return_type, doc },
    Property { name, ty, readonly, optional, doc },
});
mirror_struct!(ours::typed_ast::TypedNumberEnumDecl => up::typed_ast::TypedNumberEnumDecl { name, members, doc });
mirror_struct!(ours::typed_ast::TypedNumberEnumMember => up::typed_ast::TypedNumberEnumMember { name, value, doc });
mirror_struct!(ours::typed_ast::TypedStringEnumDecl => up::typed_ast::TypedStringEnumDecl { name, members, doc });
mirror_struct!(ours::typed_ast::TypedStringEnumMember => up::typed_ast::TypedStringEnumMember { name, value, doc });
mirror_struct!(ours::typed_ast::MaybeMissingLocal => up::typed_ast::MaybeMissingLocal { message, has_present_flag });
mirror_struct!(ours::typed_ast::TypedTypeAliasDecl => up::typed_ast::TypedTypeAliasDecl { name, generics, ty, doc });
mirror_enum!(ours::types::EnumValue => up::types::EnumValue {
    Number(f0),
    String(f0),
});
mirror_newtype!(ours::types::LiteralF64 => up::types::LiteralF64);
mirror_newtype!(ours::types::Package => up::types::Package);
mirror_struct!(ours::types::ObjectField => up::types::ObjectField { ty, optional, readonly, method });
mirror_struct!(ours::types::IndexSignature => up::types::IndexSignature { string_keyof_includes_number, key, value, readonly });
mirror_struct!(ours::types::TypePredicate => up::types::TypePredicate { parameter_index, asserted_type, kind });
mirror_enum!(ours::types::PredicateKind => up::types::PredicateKind {
    Guard,
    Asserts,
    AssertsTruthy,
});
mirror_enum!(ours::types::MappedModifier => up::types::MappedModifier {
    Keep,
    Add,
    Remove,
});
mirror_struct!(ours::types::TupleType => up::types::TupleType { elements, optional });
mirror_enum!(ours::types::Type => up::types::Type {
    Number,
    NumberLiteral(f0),
    BigInt,
    BigIntLiteral(f0),
    String,
    StringLiteral(f0),
    TemplateLiteral { parts, substitutions },
    Uint8Array,
    Boolean,
    BooleanLiteral(f0),
    Null,
    Undefined,
    Void,
    Unknown,
    Function { params, optional, ret, predicate, has_rest },
    Object { fields, index, more_indexes },
    Array(f0),
    Tuple(f0),
    Readonly(f0),
    Error,
    Never,
    TypeVar(f0),
    GenericParam { id, name },
    Refined { original, ty },
    InterfaceRef { mangled, package, name, args },
    ClassRef { mangled, package, name, args },
    NumberEnum { mangled, package, name, member },
    StringEnum { mangled, package, name, member },
    Union(f0),
    Alias { mangled, package, name, args, ty },
    AliasRef { mangled, package, name, args },
    NonPrimitive,
    KeyOf(f0),
    IndexedAccess { object, index },
    Mapped { key, constraint, name, template, optional, readonly },
    Conditional { check, extends, infers, true_ty, false_ty },
    Intersection(f0),
});

mirror_struct!(ours::rendering::RenderLimits => up::rendering::RenderLimits { bytes, steps, type_depth });
mirror_enum!(ours::rendering::RenderError => up::rendering::RenderError {
    InvalidMetadata(f0),
    Source(f0),
    Allocation,
    Formatting,
    Truncated,
});

impl<V: Mirror> Mirror for ours::types::EnumMember<V> {
    type Upstream = up::types::EnumMember<V::Upstream>;
    fn to_upstream(self) -> Self::Upstream {
        let ours::types::EnumMember {
            name,
            value,
            member_count,
        } = self;
        up::types::EnumMember {
            name: name.to_upstream(),
            value: value.to_upstream(),
            member_count: member_count.to_upstream(),
        }
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        let up::types::EnumMember {
            name,
            value,
            member_count,
        } = upstream;
        ours::types::EnumMember {
            name: Mirror::from_upstream(name),
            value: Mirror::from_upstream(value),
            member_count: Mirror::from_upstream(member_count),
        }
    }
}

/// `value` through its serialized form: for a newtype whose one field
/// upstream keeps private, and which serializes as that field.
fn through_json<T: serde::Serialize, U: serde::de::DeserializeOwned>(value: &T) -> U {
    serde_json::from_value(serde_json::to_value(value).expect("a mirrored value serializes"))
        .expect("the serialized form of a mirrored value is upstream's")
}

impl Mirror for ours::mangle::MangledName {
    type Upstream = up::mangle::MangledName;
    fn to_upstream(self) -> Self::Upstream {
        through_json(&self)
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        through_json(&upstream)
    }
}

impl Mirror for ours::source::ModulePath {
    type Upstream = up::source::ModulePath;
    fn to_upstream(self) -> Self::Upstream {
        up::source::ModulePath::from(self.as_str())
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        ours::source::ModulePath::from(upstream.as_str())
    }
}

impl Mirror for ours::span::LineIndex {
    type Upstream = up::span::LineIndex;
    fn to_upstream(self) -> Self::Upstream {
        up::span::LineIndex::new(self.source()).expect("a valid source indexes upstream too")
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        ours::span::LineIndex::new(upstream.source()).expect("a valid source indexes here too")
    }
}

impl Mirror for ours::source::Sources {
    type Upstream = up::source::Sources;
    fn to_upstream(self) -> Self::Upstream {
        let mut target = up::source::Sources::new();
        for id in 0.. {
            let Some(file) = self.get(ours::FileId(id)) else {
                break;
            };
            target
                .add(file.path.as_str(), file.text())
                .expect("a registered source registers upstream too");
        }
        target
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        let mut target = ours::source::Sources::new();
        for id in 0.. {
            let Some(file) = upstream.get(up::FileId(id)) else {
                break;
            };
            target
                .add(file.path.as_str(), file.text())
                .expect("a registered source registers here too");
        }
        target
    }
}

/// The two arenas of `TypedAst` are private on both sides: they convert
/// through the arena API, in id order, so every id keeps its node. The
/// public fields are listed; `..` stands for the arenas only.
impl Mirror for ours::typed_ast::TypedAst {
    type Upstream = up::typed_ast::TypedAst;
    fn to_upstream(self) -> Self::Upstream {
        let mut target = up::typed_ast::TypedAst::new();
        for id in self.expr_ids().expect("expression ids") {
            let expr = self.try_expr(id).expect("an allocated expression").clone();
            target
                .try_push_expr(expr.to_upstream())
                .expect("room for the expression");
        }
        for id in self.stmt_ids().expect("statement ids") {
            let stmt = self.try_stmt(id).expect("an allocated statement").clone();
            target
                .try_push_stmt(stmt.to_upstream())
                .expect("room for the statement");
        }
        let ours::typed_ast::TypedAst {
            call_spread_index_reads,
            maybe_missing_locals,
            widened_missing_reads,
            missing_reads_undefined,
            widened_bindings,
            call_spread_values,
            tuple_call_spread_sources,
            parameter_default_prologues,
            closure_this,
            closure_names,
            nested_function_names,
            placeholder_closures,
            authored_arguments,
            authored_parameter_types,
            postfix_operand_types,
            parameter_inputs,
            parameter_initializations,
            runtime_source_types,
            runtime_chain_types,
            spread_mask_fields,
            spread_omitted_fields,
            inherited_static_receivers,
            exhaustive_switches,
            package_name,
            globals,
            rebindable_globals,
            functions,
            unparsed_main,
            top_level_statements,
            class_declaration_points,
            types,
            shapes,
            exports,
            package_root_module,
            imported_packages,
            internal_modules,
            test_exports,
            finalizer_argument,
            function_invoke,
            runtime_type_tests,
            runtime_class_fields,
            runtime_class_contexts,
            runtime_field_guards,
            ..
        } = self;
        target.call_spread_index_reads = call_spread_index_reads.to_upstream();
        target.maybe_missing_locals = maybe_missing_locals.to_upstream();
        target.widened_missing_reads = widened_missing_reads.to_upstream();
        target.missing_reads_undefined = missing_reads_undefined.to_upstream();
        target.widened_bindings = widened_bindings.to_upstream();
        target.call_spread_values = call_spread_values.to_upstream();
        target.tuple_call_spread_sources = tuple_call_spread_sources.to_upstream();
        target.parameter_default_prologues = parameter_default_prologues.to_upstream();
        target.closure_this = closure_this.to_upstream();
        target.closure_names = closure_names.to_upstream();
        target.nested_function_names = nested_function_names.to_upstream();
        target.placeholder_closures = placeholder_closures.to_upstream();
        target.authored_arguments = authored_arguments.to_upstream();
        target.authored_parameter_types = authored_parameter_types.to_upstream();
        target.postfix_operand_types = postfix_operand_types.to_upstream();
        target.parameter_inputs = parameter_inputs.to_upstream();
        target.parameter_initializations = parameter_initializations.to_upstream();
        target.runtime_source_types = runtime_source_types.to_upstream();
        target.runtime_chain_types = runtime_chain_types.to_upstream();
        target.spread_mask_fields = spread_mask_fields.to_upstream();
        target.spread_omitted_fields = spread_omitted_fields.to_upstream();
        target.inherited_static_receivers = inherited_static_receivers.to_upstream();
        target.exhaustive_switches = exhaustive_switches.to_upstream();
        target.package_name = package_name.to_upstream();
        target.globals = globals.to_upstream();
        target.rebindable_globals = rebindable_globals.to_upstream();
        target.functions = functions.to_upstream();
        target.unparsed_main = unparsed_main.to_upstream();
        target.top_level_statements = top_level_statements.to_upstream();
        target.class_declaration_points = class_declaration_points.to_upstream();
        target.types = types.to_upstream();
        target.shapes = shapes.to_upstream();
        target.exports = exports.to_upstream();
        target.package_root_module = package_root_module.to_upstream();
        target.imported_packages = imported_packages.to_upstream();
        target.internal_modules = internal_modules.to_upstream();
        target.test_exports = test_exports.to_upstream();
        target.finalizer_argument = finalizer_argument.to_upstream();
        target.function_invoke = function_invoke.to_upstream();
        target.runtime_type_tests = runtime_type_tests.to_upstream();
        target.runtime_class_fields = runtime_class_fields.to_upstream();
        target.runtime_class_contexts = runtime_class_contexts.to_upstream();
        target.runtime_field_guards = runtime_field_guards.to_upstream();
        target
    }
    fn from_upstream(upstream: Self::Upstream) -> Self {
        let mut target = ours::typed_ast::TypedAst::new();
        for id in upstream.expr_ids().expect("expression ids") {
            let expr = upstream
                .try_expr(id)
                .expect("an allocated expression")
                .clone();
            target
                .try_push_expr(Mirror::from_upstream(expr))
                .expect("room for the expression");
        }
        for id in upstream.stmt_ids().expect("statement ids") {
            let stmt = upstream
                .try_stmt(id)
                .expect("an allocated statement")
                .clone();
            target
                .try_push_stmt(Mirror::from_upstream(stmt))
                .expect("room for the statement");
        }
        let up::typed_ast::TypedAst {
            call_spread_index_reads,
            maybe_missing_locals,
            widened_missing_reads,
            missing_reads_undefined,
            widened_bindings,
            call_spread_values,
            tuple_call_spread_sources,
            parameter_default_prologues,
            closure_this,
            closure_names,
            nested_function_names,
            placeholder_closures,
            authored_arguments,
            authored_parameter_types,
            postfix_operand_types,
            parameter_inputs,
            parameter_initializations,
            runtime_source_types,
            runtime_chain_types,
            spread_mask_fields,
            spread_omitted_fields,
            inherited_static_receivers,
            exhaustive_switches,
            package_name,
            globals,
            rebindable_globals,
            functions,
            unparsed_main,
            top_level_statements,
            class_declaration_points,
            types,
            shapes,
            exports,
            package_root_module,
            imported_packages,
            internal_modules,
            test_exports,
            finalizer_argument,
            function_invoke,
            runtime_type_tests,
            runtime_class_fields,
            runtime_class_contexts,
            runtime_field_guards,
            ..
        } = upstream;
        target.call_spread_index_reads = Mirror::from_upstream(call_spread_index_reads);
        target.maybe_missing_locals = Mirror::from_upstream(maybe_missing_locals);
        target.widened_missing_reads = Mirror::from_upstream(widened_missing_reads);
        target.missing_reads_undefined = Mirror::from_upstream(missing_reads_undefined);
        target.widened_bindings = Mirror::from_upstream(widened_bindings);
        target.call_spread_values = Mirror::from_upstream(call_spread_values);
        target.tuple_call_spread_sources = Mirror::from_upstream(tuple_call_spread_sources);
        target.parameter_default_prologues = Mirror::from_upstream(parameter_default_prologues);
        target.closure_this = Mirror::from_upstream(closure_this);
        target.closure_names = Mirror::from_upstream(closure_names);
        target.nested_function_names = Mirror::from_upstream(nested_function_names);
        target.placeholder_closures = Mirror::from_upstream(placeholder_closures);
        target.authored_arguments = Mirror::from_upstream(authored_arguments);
        target.authored_parameter_types = Mirror::from_upstream(authored_parameter_types);
        target.postfix_operand_types = Mirror::from_upstream(postfix_operand_types);
        target.parameter_inputs = Mirror::from_upstream(parameter_inputs);
        target.parameter_initializations = Mirror::from_upstream(parameter_initializations);
        target.runtime_source_types = Mirror::from_upstream(runtime_source_types);
        target.runtime_chain_types = Mirror::from_upstream(runtime_chain_types);
        target.spread_mask_fields = Mirror::from_upstream(spread_mask_fields);
        target.spread_omitted_fields = Mirror::from_upstream(spread_omitted_fields);
        target.inherited_static_receivers = Mirror::from_upstream(inherited_static_receivers);
        target.exhaustive_switches = Mirror::from_upstream(exhaustive_switches);
        target.package_name = Mirror::from_upstream(package_name);
        target.globals = Mirror::from_upstream(globals);
        target.rebindable_globals = Mirror::from_upstream(rebindable_globals);
        target.functions = Mirror::from_upstream(functions);
        target.unparsed_main = Mirror::from_upstream(unparsed_main);
        target.top_level_statements = Mirror::from_upstream(top_level_statements);
        target.class_declaration_points = Mirror::from_upstream(class_declaration_points);
        target.types = Mirror::from_upstream(types);
        target.shapes = Mirror::from_upstream(shapes);
        target.exports = Mirror::from_upstream(exports);
        target.package_root_module = Mirror::from_upstream(package_root_module);
        target.imported_packages = Mirror::from_upstream(imported_packages);
        target.internal_modules = Mirror::from_upstream(internal_modules);
        target.test_exports = Mirror::from_upstream(test_exports);
        target.finalizer_argument = Mirror::from_upstream(finalizer_argument);
        target.function_invoke = Mirror::from_upstream(function_invoke);
        target.runtime_type_tests = Mirror::from_upstream(runtime_type_tests);
        target.runtime_class_fields = Mirror::from_upstream(runtime_class_fields);
        target.runtime_class_contexts = Mirror::from_upstream(runtime_class_contexts);
        target.runtime_field_guards = Mirror::from_upstream(runtime_field_guards);
        target
    }
}

/// Field lists checked at compile time for the types that do not convert.
#[allow(dead_code)]
mod shape_checks {
    use super::{ours, up};

    fn diagnostic_view(
        ours: ours::diagnostics::DiagnosticView<'_>,
        up: up::diagnostics::DiagnosticView<'_>,
    ) {
        let ours::diagnostics::DiagnosticView {
            severity: _,
            span: _,
            message: _,
            help: _,
            notes: _,
        } = ours;
        let up::diagnostics::DiagnosticView {
            severity: _,
            span: _,
            message: _,
            help: _,
            notes: _,
        } = up;
    }
}
