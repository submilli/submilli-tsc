//! The STC catalog (`docs/diagnostics.md`, "STC catalog"): every code a
//! Submilli diagnostic may carry, its number, its name and the rows of
//! `docs/divergences.md` it reports. Retired codes have no variant; a new
//! code is added here and in the document by the issue that introduces it.

use std::fmt;

/// A Submilli diagnostic code, `STC0001` to `STC0599` but the retired ones
/// (STC0004, STC0012, STC0020, STC0021, STC0023, STC0026, STC0030, STC0031,
/// STC0034, STC0035) and the numbers of no rule (each plan row takes its own
/// from a range of its own, D-1022).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stc {
    InternalFailure,
    CompilerLimit,
    SplitSurrogatePair,
    Decorators,
    Namespaces,
    Var,
    Delete,
    ImportEquals,
    ExportEquals,
    Require,
    RuntimeEvaluation,
    DynamicImport,
    AsyncAwait,
    Generators,
    Using,
    Overloads,
    Symbols,
    SuppressionDirective,
    IntrinsicAsValue,
    NotLowered,
    CheckerOnlyName,
    TypeOnlyPackageImport,
    CircularImport,
    DeclareInScript,
    ForgivenPreludeExport,
    GenericFunctionValue,
    ClassForm,
    BuiltinNamespaceWrite,
    CircularPatternRead,
    ArrayLengthConstructor,
    StoredMissingRead,
    UnreachableCatch,
    ThrowOfNoError,
    ArrayHole,
    InvalidTemplateEscape,
    ReservedNamespace,
    TaggedTemplates,
    Labels,
    ObjectAccessors,
    GenericClosures,
    ConstructSignatures,
    TupleRest,
    NestedClasses,
    FunctionProperties,
    ArgumentsObject,
    Intersections,
    EnumForms,
    ClassValues,
    InstantiatedTupleRest,
    RestPatternTarget,
    ConstructorAccessor,
    RequiredInitializer,
    DefiniteAssignmentAssertion,
    VoidPosition,
    AnyBan,
    LooseNullishEquality,
    RelationalKinds,
    UnaryKind,
    UpdateWrite,
    GenericUpdateKind,
    GenericArithmeticKind,
    FunctionType,
    SharedTypeParameter,
    OverrideParameters,
    UnionMemberWrite,
    BrandedMemberWrite,
    GenericLimits,
    MethodSlotWrite,
    UnstableNarrowing,
    CallFlow,
    NarrowedThisWrite,
    UserPredicate,
    GuardFalseBranch,
    AssertionPredicate,
    ErasedCast,
    UntestedCast,
    CastWriteTarget,
    InferredGuard,
    FlatStaticType,
    RecordKeys,
    SpreadPositionShift,
    TupleMutators,
    LiteralAbsentMember,
    OptionalInheritedMember,
    ThisOutsideClass,
    InterfaceMerging,
    DefaultExport,
    StaticFieldInit,
    ToStringShape,
    SetterOnlyRead,
    RegexFeatures,
    PrototypeMutation,
    HostGeneric,
    ArrayFromArrayLike,
    ConcatArrayElement,
    TupleElementOrder,
    SpreadBuiltIn,
    GenericCopy,
    ObjectAssignMember,
    CatchBlockDeclaration,
    DeleteOff,
    ComputedKeyOverMember,
    RecordOverMember,
}

impl Stc {
    /// Every code, in number order.
    pub const ALL: [Stc; 103] = [
        Stc::InternalFailure,
        Stc::CompilerLimit,
        Stc::SplitSurrogatePair,
        Stc::Decorators,
        Stc::Namespaces,
        Stc::Var,
        Stc::Delete,
        Stc::ImportEquals,
        Stc::ExportEquals,
        Stc::Require,
        Stc::RuntimeEvaluation,
        Stc::DynamicImport,
        Stc::AsyncAwait,
        Stc::Generators,
        Stc::Using,
        Stc::Overloads,
        Stc::Symbols,
        Stc::SuppressionDirective,
        Stc::IntrinsicAsValue,
        Stc::NotLowered,
        Stc::CheckerOnlyName,
        Stc::TypeOnlyPackageImport,
        Stc::CircularImport,
        Stc::DeclareInScript,
        Stc::ForgivenPreludeExport,
        Stc::GenericFunctionValue,
        Stc::ClassForm,
        Stc::BuiltinNamespaceWrite,
        Stc::CircularPatternRead,
        Stc::ArrayLengthConstructor,
        Stc::StoredMissingRead,
        Stc::UnreachableCatch,
        Stc::ThrowOfNoError,
        Stc::ArrayHole,
        Stc::InvalidTemplateEscape,
        Stc::ReservedNamespace,
        Stc::TaggedTemplates,
        Stc::Labels,
        Stc::ObjectAccessors,
        Stc::GenericClosures,
        Stc::ConstructSignatures,
        Stc::TupleRest,
        Stc::NestedClasses,
        Stc::FunctionProperties,
        Stc::ArgumentsObject,
        Stc::Intersections,
        Stc::EnumForms,
        Stc::ClassValues,
        Stc::InstantiatedTupleRest,
        Stc::RestPatternTarget,
        Stc::ConstructorAccessor,
        Stc::RequiredInitializer,
        Stc::DefiniteAssignmentAssertion,
        Stc::VoidPosition,
        Stc::AnyBan,
        Stc::LooseNullishEquality,
        Stc::RelationalKinds,
        Stc::UnaryKind,
        Stc::UpdateWrite,
        Stc::GenericUpdateKind,
        Stc::GenericArithmeticKind,
        Stc::FunctionType,
        Stc::SharedTypeParameter,
        Stc::OverrideParameters,
        Stc::UnionMemberWrite,
        Stc::BrandedMemberWrite,
        Stc::GenericLimits,
        Stc::MethodSlotWrite,
        Stc::UnstableNarrowing,
        Stc::CallFlow,
        Stc::NarrowedThisWrite,
        Stc::UserPredicate,
        Stc::GuardFalseBranch,
        Stc::AssertionPredicate,
        Stc::ErasedCast,
        Stc::UntestedCast,
        Stc::CastWriteTarget,
        Stc::InferredGuard,
        Stc::FlatStaticType,
        Stc::RecordKeys,
        Stc::SpreadPositionShift,
        Stc::TupleMutators,
        Stc::LiteralAbsentMember,
        Stc::OptionalInheritedMember,
        Stc::ThisOutsideClass,
        Stc::InterfaceMerging,
        Stc::DefaultExport,
        Stc::StaticFieldInit,
        Stc::ToStringShape,
        Stc::SetterOnlyRead,
        Stc::RegexFeatures,
        Stc::PrototypeMutation,
        Stc::HostGeneric,
        Stc::ArrayFromArrayLike,
        Stc::ConcatArrayElement,
        Stc::TupleElementOrder,
        Stc::SpreadBuiltIn,
        Stc::GenericCopy,
        Stc::ObjectAssignMember,
        Stc::CatchBlockDeclaration,
        Stc::DeleteOff,
        Stc::ComputedKeyOverMember,
        Stc::RecordOverMember,
    ];

    /// The code's number (`25` of `STC0025`).
    #[must_use]
    pub const fn number(self) -> u16 {
        match self {
            Stc::InternalFailure => 1,
            Stc::CompilerLimit => 2,
            Stc::SplitSurrogatePair => 3,
            Stc::Decorators => 5,
            Stc::Namespaces => 6,
            Stc::Var => 7,
            Stc::Delete => 8,
            Stc::ImportEquals => 9,
            Stc::ExportEquals => 10,
            Stc::Require => 11,
            Stc::RuntimeEvaluation => 13,
            Stc::DynamicImport => 14,
            Stc::AsyncAwait => 15,
            Stc::Generators => 16,
            Stc::Using => 17,
            Stc::Overloads => 18,
            Stc::Symbols => 19,
            Stc::SuppressionDirective => 22,
            Stc::IntrinsicAsValue => 24,
            Stc::NotLowered => 25,
            Stc::CheckerOnlyName => 27,
            Stc::TypeOnlyPackageImport => 28,
            Stc::CircularImport => 29,
            Stc::DeclareInScript => 32,
            Stc::ForgivenPreludeExport => 33,
            Stc::GenericFunctionValue => 36,
            Stc::ClassForm => 37,
            Stc::BuiltinNamespaceWrite => 38,
            Stc::CircularPatternRead => 39,
            Stc::ArrayLengthConstructor => 40,
            Stc::StoredMissingRead => 41,
            Stc::UnreachableCatch => 42,
            Stc::ThrowOfNoError => 43,
            Stc::ArrayHole => 44,
            Stc::InvalidTemplateEscape => 45,
            Stc::ReservedNamespace => 46,
            Stc::TaggedTemplates => 47,
            Stc::Labels => 48,
            Stc::ObjectAccessors => 49,
            Stc::GenericClosures => 50,
            Stc::ConstructSignatures => 51,
            Stc::TupleRest => 52,
            Stc::NestedClasses => 53,
            Stc::FunctionProperties => 54,
            Stc::ArgumentsObject => 55,
            Stc::Intersections => 56,
            Stc::EnumForms => 57,
            Stc::ClassValues => 58,
            Stc::InstantiatedTupleRest => 59,
            Stc::RestPatternTarget => 60,
            Stc::ConstructorAccessor => 61,
            Stc::RequiredInitializer => 62,
            Stc::DefiniteAssignmentAssertion => 63,
            Stc::VoidPosition => 64,
            Stc::AnyBan => 65,
            Stc::LooseNullishEquality => 66,
            Stc::RelationalKinds => 67,
            Stc::UnaryKind => 68,
            Stc::UpdateWrite => 69,
            Stc::GenericUpdateKind => 70,
            Stc::GenericArithmeticKind => 71,
            Stc::FunctionType => 72,
            Stc::SharedTypeParameter => 73,
            Stc::OverrideParameters => 74,
            Stc::UnionMemberWrite => 75,
            Stc::BrandedMemberWrite => 76,
            Stc::GenericLimits => 77,
            Stc::MethodSlotWrite => 78,
            Stc::UnstableNarrowing => 79,
            Stc::CallFlow => 80,
            Stc::NarrowedThisWrite => 81,
            Stc::UserPredicate => 82,
            Stc::GuardFalseBranch => 83,
            Stc::AssertionPredicate => 84,
            Stc::ErasedCast => 85,
            Stc::UntestedCast => 86,
            Stc::CastWriteTarget => 87,
            Stc::InferredGuard => 88,
            Stc::FlatStaticType => 89,
            Stc::RecordKeys => 90,
            Stc::SpreadPositionShift => 91,
            Stc::TupleMutators => 92,
            Stc::LiteralAbsentMember => 93,
            Stc::OptionalInheritedMember => 94,
            Stc::ThisOutsideClass => 113,
            Stc::InterfaceMerging => 114,
            Stc::DefaultExport => 115,
            Stc::StaticFieldInit => 116,
            Stc::ToStringShape => 117,
            Stc::SetterOnlyRead => 118,
            Stc::RegexFeatures => 125,
            Stc::PrototypeMutation => 126,
            Stc::HostGeneric => 127,
            Stc::ArrayFromArrayLike => 128,
            Stc::ConcatArrayElement => 155,
            Stc::TupleElementOrder => 156,
            Stc::SpreadBuiltIn => 173,
            Stc::GenericCopy => 174,
            Stc::ObjectAssignMember => 175,
            Stc::CatchBlockDeclaration => 371,
            Stc::DeleteOff => 599,
            Stc::ComputedKeyOverMember => 677,
            Stc::RecordOverMember => 731,
        }
    }

    /// The code's short name, the catalog's "Name" column in brief.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Stc::InternalFailure => "internal compiler failure",
            Stc::CompilerLimit => "compiler limit",
            Stc::SplitSurrogatePair => "surrogate pair split by a line continuation",
            Stc::Decorators => "decorators",
            Stc::Namespaces => "namespaces",
            Stc::Var => "`var`",
            Stc::Delete => "`delete`",
            Stc::ImportEquals => "`import =`",
            Stc::ExportEquals => "`export =`",
            Stc::Require => "`require`",
            Stc::RuntimeEvaluation => "runtime evaluation",
            Stc::DynamicImport => "dynamic import",
            Stc::AsyncAwait => "async and await",
            Stc::Generators => "generators",
            Stc::Using => "`using`",
            Stc::Overloads => "overloads",
            Stc::Symbols => "symbols",
            Stc::SuppressionDirective => "suppression directive",
            Stc::IntrinsicAsValue => "intrinsic used as a value",
            Stc::NotLowered => "construct not lowered yet",
            Stc::CheckerOnlyName => "a name only the type checker may use",
            Stc::TypeOnlyPackageImport => "import from a type-only package",
            Stc::CircularImport => "circular import between a package's modules",
            Stc::DeclareInScript => "`declare` in a script",
            Stc::ForgivenPreludeExport => "an export of a name a forgiven prelude import binds",
            Stc::GenericFunctionValue => {
                "a generic function value where its type arguments cannot reach it"
            }
            Stc::ClassForm => "a class form TypeScript types otherwise than JavaScript runs it",
            Stc::BuiltinNamespaceWrite => "a write to a built-in namespace's member",
            Stc::CircularPatternRead => "a read TypeScript types `any` while its type is circular",
            Stc::ArrayLengthConstructor => "the length form of the `Array` constructor",
            Stc::StoredMissingRead => {
                "a read that may hold the missing value of a read stored into its place"
            }
            Stc::UnreachableCatch => "a catch clause no error reaches",
            Stc::ThrowOfNoError => "a thrown value of no `Error` class",
            Stc::ArrayHole => "array literal hole",
            Stc::InvalidTemplateEscape => "invalid escape in a tagged template",
            Stc::ReservedNamespace => "a binding named `namespace`",
            Stc::TaggedTemplates => "tagged templates",
            Stc::Labels => "labeled statements",
            Stc::ObjectAccessors => "accessors of object literals",
            Stc::GenericClosures => "generic function expressions and call signatures",
            Stc::ConstructSignatures => "construct signatures and constructor types",
            Stc::TupleRest => "rest elements of tuple types",
            Stc::NestedClasses => "class expressions and nested classes",
            Stc::FunctionProperties => "properties on a function",
            Stc::ArgumentsObject => "the `arguments` object",
            Stc::Intersections => "an intersection of no object types",
            Stc::EnumForms => "an enum of number and string members, a reverse mapping",
            Stc::ClassValues => "a class read as a value",
            Stc::InstantiatedTupleRest => "a rest element a tuple type gets by instantiation",
            Stc::RestPatternTarget => "an object rest whose target is a pattern",
            Stc::ConstructorAccessor => "a class accessor named `constructor`",
            Stc::RequiredInitializer => "a module-level `let` of no initializer",
            Stc::DefiniteAssignmentAssertion => "a definite assignment assertion",
            Stc::VoidPosition => "a union with `void` outside a return type",
            Stc::AnyBan => "the type `any`",
            Stc::LooseNullishEquality => "`==` against `null` or `undefined`",
            Stc::RelationalKinds => "a relational comparison of two kinds",
            Stc::UnaryKind => "unary `-` or `+` of another kind",
            Stc::UpdateWrite => "an update the target's type does not hold",
            Stc::GenericUpdateKind => "an update typed without its operand's kind",
            Stc::GenericArithmeticKind => "an operator typed without its operand's kind",
            Stc::FunctionType => "the type `Function`",
            Stc::SharedTypeParameter => {
                "a value of a type parameter shared with an enclosing function"
            }
            Stc::OverrideParameters => "an override of fewer parameters",
            Stc::UnionMemberWrite => "a write through a union",
            Stc::BrandedMemberWrite => "a write through a brand",
            Stc::GenericLimits => "a limit of the generic forms",
            Stc::MethodSlotWrite => "a write to a method",
            Stc::UnstableNarrowing => "a narrowing of an unstable read",
            Stc::CallFlow => "a call whose flow TypeScript misreads",
            Stc::NarrowedThisWrite => "a write of a narrowed class's value",
            Stc::UserPredicate => "a type guard its body does not establish",
            Stc::GuardFalseBranch => "a type guard that is false for its own type",
            Stc::AssertionPredicate => "an assertion its body does not establish",
            Stc::ErasedCast => "a cast to a type erased at run time",
            Stc::UntestedCast => "a cast to a type with no run-time test",
            Stc::CastWriteTarget => "a write through a cast",
            Stc::InferredGuard => "an inferred type guard its body does not show",
            Stc::FlatStaticType => "a `flat` whose type may not be its run's",
            Stc::RecordKeys => "generic keys of a `Record`",
            Stc::SpreadPositionShift => "arguments a spread of unknown length shifts",
            Stc::TupleMutators => "a call that changes a tuple's length",
            Stc::LiteralAbsentMember => "a read of a member an object literal's type lacks",
            Stc::OptionalInheritedMember => "a read of an optional property every object inherits",
            Stc::ThisOutsideClass => "`this` outside a class and `this` parameters",
            Stc::InterfaceMerging => "a class merged with an interface",
            Stc::DefaultExport => "a default export",
            Stc::StaticFieldInit => "a static field with no initializer",
            Stc::ToStringShape => "a `toString` or `toJson` that conversions do not use",
            Stc::SetterOnlyRead => "a read of a property with only a setter",
            Stc::RegexFeatures => "regular-expression syntax the engine does not run",
            Stc::PrototypeMutation => "a prototype set or read",
            Stc::HostGeneric => "a type argument no JSON answer has",
            Stc::ArrayFromArrayLike => "an `Array.from` whose elements are missing",
            Stc::ConcatArrayElement => "a `concat` that spreads an array meant as an element",
            Stc::TupleElementOrder => "a call that moves or replaces a tuple's elements",
            Stc::SpreadBuiltIn => "a spread of an array or a built-in's value into an object",
            Stc::GenericCopy => "a copy of a generic value that may be no plain object",
            Stc::ObjectAssignMember => "an `Object.assign` of a property the target does not take",
            Stc::CatchBlockDeclaration => "a declaration named as its catch clause's variable",
            Stc::DeleteOff => "`delete`, off in this build",
            Stc::ComputedKeyOverMember => "a computed name that may be a member of another type",
            Stc::RecordOverMember => "a record's spread over a member of another type",
        }
    }

    /// The rows of `docs/divergences.md` the code reports (none for the
    /// program boundary's codes, STC0001 to STC0003), by the id the hook
    /// table places them by (a Cargo feature's `feature:<name>`, D-853). A diagnostic of a
    /// code of one row names it (`Diagnostic::stc`); one of several names
    /// its own.
    #[must_use]
    pub const fn rows(self) -> &'static [&'static str] {
        match self {
            Stc::InternalFailure | Stc::CompilerLimit | Stc::SplitSurrogatePair => &[],
            Stc::Decorators => &["decorators"],
            Stc::Namespaces => &["feature:namespaces"],
            Stc::Var => &["var"],
            Stc::Delete => &["delete"],
            Stc::ImportEquals => &["import-equals"],
            Stc::ExportEquals => &["export-equals"],
            Stc::Require => &["require"],
            Stc::RuntimeEvaluation => &["runtime-evaluation"],
            Stc::DynamicImport => &["dynamic-import"],
            Stc::AsyncAwait => &["feature:async"],
            Stc::Generators => &["feature:generators"],
            Stc::Using => &["feature:using"],
            Stc::Overloads => &["feature:overloads"],
            Stc::Symbols => &["feature:symbols"],
            Stc::SuppressionDirective => &["suppression-directives"],
            Stc::IntrinsicAsValue => &["feature:intrinsic-values"],
            Stc::NotLowered => &["not-lowered"],
            Stc::CheckerOnlyName => &["absent-globals"],
            Stc::TypeOnlyPackageImport => &["type-only-transitive"],
            Stc::CircularImport => &["import-cycles"],
            Stc::DeclareInScript => &["ambient-declarations"],
            Stc::ForgivenPreludeExport => &["prelude-import-noop"],
            Stc::GenericFunctionValue => &["generic-value-conversions"],
            Stc::ClassForm => &[
                "super-call-value",
                "new-target-function",
                "super-object-literal",
                "computed-name-key",
                "accessor-half-redefinition",
                "static-method-value-this",
                "this-spread",
                "setter-over-getter",
                "super-write-below-setter",
                "static-this-construct",
                "super-write-narrowing",
                "this-mapped-spread",
                "abstract-this-construct",
                "generic-instance-spread",
                "interface-instance-spread",
                "this-mapped-rest",
                "object-instance-spread",
                "instance-rest",
                "interface-function-property-spread",
                "object-assign-held-instance",
                "object-assign-parameter-built-in",
                "object-assign-of-built-in-interface",
            ],
            Stc::BuiltinNamespaceWrite => &["builtin-namespace-write"],
            Stc::CircularPatternRead => &["circular-pattern-read"],
            Stc::ArrayLengthConstructor => &["array-length-constructor"],
            Stc::StoredMissingRead => &["missing-read-storage"],
            Stc::UnreachableCatch => &["typed-multi-catch"],
            Stc::ThrowOfNoError => &["throw-error-only"],
            Stc::ArrayHole => &["array-holes"],
            Stc::InvalidTemplateEscape => &["template-invalid-escape"],
            Stc::ReservedNamespace => &["reserved-namespace"],
            Stc::TaggedTemplates => &["feature:tagged-templates"],
            Stc::Labels => &["feature:labels"],
            Stc::ObjectAccessors => &["feature:object-accessors"],
            Stc::GenericClosures => &["feature:generic-closures"],
            Stc::ConstructSignatures => &["feature:class-values"],
            Stc::TupleRest => &["feature:tuple-rest"],
            Stc::NestedClasses => &["feature:nested-classes"],
            Stc::FunctionProperties => &["function-expando"],
            Stc::ArgumentsObject => &["arguments"],
            Stc::Intersections => &["feature:intersections"],
            Stc::EnumForms => &["feature:enum-forms"],
            Stc::ClassValues => &["feature:class-values"],
            Stc::InstantiatedTupleRest => &["feature:tuple-rest"],
            Stc::RestPatternTarget => &["early-error-rest-pattern"],
            Stc::ConstructorAccessor => &["early-error-constructor-accessor"],
            Stc::RequiredInitializer => &["required-initializer"],
            Stc::DefiniteAssignmentAssertion => {
                &["definite-assignment-assertion", "definite-assignment-field"]
            }
            Stc::VoidPosition => &["void-position"],
            Stc::AnyBan => &["any-ban"],
            Stc::LooseNullishEquality => &["eq-null"],
            Stc::RelationalKinds => &["relational-same-type"],
            Stc::UnaryKind => &["unary-numeric"],
            Stc::UpdateWrite => &["update-write-soundness", "generic-update-write"],
            Stc::GenericUpdateKind => &["generic-update-kind"],
            Stc::GenericArithmeticKind => &["generic-arithmetic-kind"],
            Stc::FunctionType => &["no-function-type"],
            Stc::SharedTypeParameter => &["shared-contextual-type-parameters"],
            Stc::OverrideParameters => &["rest-and-overrides"],
            Stc::UnionMemberWrite => &["union-member-write"],
            Stc::BrandedMemberWrite => &["branded-primitive-object-view"],
            Stc::GenericLimits => &["generic-limits"],
            Stc::MethodSlotWrite => &["method-slot-write", "method-write-by-call"],
            Stc::UnstableNarrowing => &[
                "stable-predicate-reference",
                "getter-narrowing",
                "closure-assignment-extent",
            ],
            Stc::CallFlow => &["declared-never-calls", "self-referencing-iife"],
            Stc::NarrowedThisWrite => &["narrowed-this-member-write", "narrowed-view-member-write"],
            Stc::UserPredicate => &["user-predicates"],
            Stc::GuardFalseBranch => &["guard-false-branch"],
            Stc::AssertionPredicate => &["assertion-predicates"],
            Stc::ErasedCast => &["cast-erased"],
            Stc::UntestedCast => &["cast-targets"],
            Stc::CastWriteTarget => &["cast-write-target"],
            Stc::InferredGuard => &["inferred-guard-default"],
            Stc::FlatStaticType => &["flat-static-type"],
            Stc::RecordKeys => &["feature:record-keys"],
            Stc::SpreadPositionShift => &[
                "spread-position-shift",
                "spread-over-optionals",
                "optional-spread-generic-rest",
                "optional-spread-last",
            ],
            Stc::TupleMutators => &[
                "tuple-mutators",
                "tuple-rest-mutators",
                "tuple-rest-moved-elements",
            ],
            Stc::LiteralAbsentMember => &[
                "literal-computed-key",
                "literal-inherited-member",
                "literal-spread-member",
                "literal-normalized-member",
                "held-literal-default",
                "folded-literal-member",
                "spread-normalized-member",
            ],
            Stc::OptionalInheritedMember => &["optional-inherited-member-type"],
            Stc::ThisOutsideClass => &["this-outside-class"],
            Stc::InterfaceMerging => &["interface-merging"],
            Stc::DefaultExport => &["default-exports"],
            Stc::StaticFieldInit => &["static-field-init"],
            Stc::ToStringShape => &["to-string-shape"],
            Stc::SetterOnlyRead => &["setter-only-read"],
            Stc::RegexFeatures => &["feature:regex-features"],
            Stc::PrototypeMutation => &["prototype-mutation"],
            Stc::HostGeneric => &["host-generics"],
            Stc::ArrayFromArrayLike => &["array-from-array-like"],
            Stc::ConcatArrayElement => &["concat-array-element"],
            Stc::TupleElementOrder => &["tuple-element-order"],
            Stc::SpreadBuiltIn => &[
                "spread-built-in",
                "spread-built-in-instance",
                "built-in-subclass-spread",
                "built-in-interface-copy",
                "instance-rest",
            ],
            Stc::GenericCopy => &["generic-spread", "generic-rest"],
            Stc::ObjectAssignMember => &[
                "object-assign-member-type",
                "object-assign-index-source",
                "object-assign-inferred-source",
            ],
            Stc::CatchBlockDeclaration => &["catch-block-function", "catch-block-declaration"],
            Stc::DeleteOff => &["feature:delete"],
            Stc::ComputedKeyOverMember => &["computed-key-over-member", "computed-key-of-a-union"],
            Stc::RecordOverMember => &["record-spread-over-member"],
        }
    }

    /// The one row the code reports, if it reports exactly one.
    #[must_use]
    pub const fn row(self) -> Option<&'static str> {
        match self.rows() {
            [row] => Some(*row),
            _ => None,
        }
    }
}

impl fmt::Display for Stc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "STC{:04}", self.number())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use std::collections::BTreeSet;

    use super::Stc;

    /// The cells of each row of the markdown table whose first cell
    /// starts with `prefix`.
    fn table_rows<'d>(document: &'d str, prefix: &str) -> Vec<Vec<&'d str>> {
        document
            .lines()
            .filter(|line| line.starts_with(&format!("| {prefix}")))
            .map(|line| line.trim_matches('|').split(" | ").map(str::trim).collect())
            .collect()
    }

    fn document(name: &str) -> String {
        let path = format!("{}/../../docs/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path).expect("the document")
    }

    #[test]
    fn the_catalog_is_the_documents() {
        let diagnostics = document("diagnostics.md");
        let rows = table_rows(&diagnostics, "STC0");
        let live: BTreeSet<String> = rows
            .iter()
            .filter(|cells| {
                let name = cells.get(1).copied().unwrap_or_default();
                !name.starts_with("retired")
            })
            .map(|cells| cells[0].to_string())
            .collect();
        let catalog: BTreeSet<String> = Stc::ALL.iter().map(ToString::to_string).collect();
        assert_eq!(catalog, live);
        // Each code's rows are named in its document row's last cell.
        for code in Stc::ALL {
            let cells = rows
                .iter()
                .find(|cells| cells[0] == code.to_string())
                .expect("a row");
            let last = cells.last().copied().unwrap_or_default();
            for row in code.rows() {
                assert!(
                    last.contains(&format!("`{row}`")),
                    "{code}: {row} in {last}"
                );
            }
        }
        // In number order, each once.
        let numbers: Vec<u16> = Stc::ALL.iter().map(|code| code.number()).collect();
        assert!(numbers.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn every_row_of_the_catalog_is_placed_in_the_hook_table() {
        // The rows a diagnostic names are the hook table's ids (D-853),
        // which the harness's `submilli` mode labels a case by.
        let divergences = document("divergences.md");
        let placed: BTreeSet<&str> = divergences
            .lines()
            .skip_while(|line| *line != "| Row | Class | Decision | Placement | Site | Status |")
            .skip(2)
            .take_while(|line| line.starts_with('|'))
            .filter_map(|line| line.strip_prefix("| "))
            .filter_map(|line| line.split(" | ").next())
            .collect();
        assert!(placed.contains("not-lowered"), "the hook table is read");
        assert!(!placed.contains("Row"), "its header is not a row");
        assert!(!placed.contains("Hook"), "the table after it is not read");
        for code in Stc::ALL {
            for row in code.rows() {
                assert!(placed.contains(row), "{code}: {row}");
            }
        }
    }

    #[test]
    fn a_code_is_written_with_four_digits() {
        assert_eq!(Stc::InternalFailure.to_string(), "STC0001");
        assert_eq!(Stc::NotLowered.to_string(), "STC0025");
        assert_eq!(Stc::ThrowOfNoError.to_string(), "STC0043");
        assert_eq!(Stc::ClassForm.row(), None);
        assert_eq!(Stc::NotLowered.row(), Some("not-lowered"));
        assert_eq!(Stc::CompilerLimit.row(), None);
    }
}
