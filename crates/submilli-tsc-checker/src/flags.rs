//! The flag and enum types of the checker, as `flag_set!` and `int_enum!`
//! types. Their readers own what each flag means. It re-exports the binder
//! crate's `flags`, so `crate::flags::` names all of them.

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

// The Go integer flag and enum consts of microsoft/TypeScript 673a5f17d713
// (tsc/internal: ast, binder, checker and core), ported 1:1. The file is kept
// in step with Go by hand at each pin bump. Change a value only to follow Go.
// a generator that FND-001 deleted made the first copy; it cannot parse the Go
// source at this pin (multi-line const expressions).

pub use submilli_tsc_binder::flags::*;
use submilli_tsc_core::{flag_set, int_enum};

flag_set!(CheckMode, u32 {
    NORMAL = 0; // CheckModeNormal
    CONTEXTUAL = 1; // CheckModeContextual
    INFERENTIAL = 2; // CheckModeInferential
    SKIP_CONTEXT_SENSITIVE = 4; // CheckModeSkipContextSensitive
    SKIP_GENERIC_FUNCTIONS = 8; // CheckModeSkipGenericFunctions
    IS_FOR_SIGNATURE_HELP = 0x10; // CheckModeIsForSignatureHelp
    REST_BINDING_ELEMENT = 0x20; // CheckModeRestBindingElement
    TYPE_ONLY = 0x40; // CheckModeTypeOnly
    FORCE_TUPLE = 0x80; // CheckModeForceTuple
});

int_enum!(TypeSystemPropertyName, i32 {
    TYPE = 0; // TypeSystemPropertyNameType
    RESOLVED_BASE_CONSTRUCTOR_TYPE = 1; // TypeSystemPropertyNameResolvedBaseConstructorType
    DECLARED_TYPE = 2; // TypeSystemPropertyNameDeclaredType
    RESOLVED_RETURN_TYPE = 3; // TypeSystemPropertyNameResolvedReturnType
    RESOLVED_BASE_CONSTRAINT = 4; // TypeSystemPropertyNameResolvedBaseConstraint
    RESOLVED_TYPE_ARGUMENTS = 5; // TypeSystemPropertyNameResolvedTypeArguments
    RESOLVED_BASE_TYPES = 6; // TypeSystemPropertyNameResolvedBaseTypes
    WRITE_TYPE = 7; // TypeSystemPropertyNameWriteType
    INITIALIZER_IS_UNDEFINED = 8; // TypeSystemPropertyNameInitializerIsUndefined
    ALIAS_TARGET = 9; // TypeSystemPropertyNameAliasTarget
});

int_enum!(WideningKind, i32 {
    NORMAL = 0; // WideningKindNormal
    FUNCTION_RETURN = 1; // WideningKindFunctionReturn
    GENERATOR_NEXT = 2; // WideningKindGeneratorNext
    GENERATOR_YIELD = 3; // WideningKindGeneratorYield
});

int_enum!(CachedTypeKind, i32 {
    LITERAL_UNION_BASE_TYPE = 0; // CachedTypeKindLiteralUnionBaseType
    INDEX_TYPE = 1; // CachedTypeKindIndexType
    STRING_INDEX_TYPE = 2; // CachedTypeKindStringIndexType
    EQUIVALENT_BASE_TYPE = 3; // CachedTypeKindEquivalentBaseType
    APPARENT_TYPE = 4; // CachedTypeKindApparentType
    AWAITED_TYPE = 5; // CachedTypeKindAwaitedType
    EVOLVING_ARRAY_TYPE = 6; // CachedTypeKindEvolvingArrayType
    ARRAY_LITERAL_TYPE = 7; // CachedTypeKindArrayLiteralType
    PERMISSIVE_INSTANTIATION = 8; // CachedTypeKindPermissiveInstantiation
    RESTRICTIVE_INSTANTIATION = 9; // CachedTypeKindRestrictiveInstantiation
    RESTRICTIVE_TYPE_PARAMETER = 10; // CachedTypeKindRestrictiveTypeParameter
    INDEXED_ACCESS_FOR_READING = 11; // CachedTypeKindIndexedAccessForReading
    INDEXED_ACCESS_FOR_WRITING = 12; // CachedTypeKindIndexedAccessForWriting
    WIDENED = 13; // CachedTypeKindWidened
    REGULAR_OBJECT_LITERAL = 14; // CachedTypeKindRegularObjectLiteral
    PROMISED_TYPE_OF_PROMISE = 15; // CachedTypeKindPromisedTypeOfPromise
    SYNTHETIC_TYPE = 17; // CachedTypeKindSyntheticType
});

flag_set!(InferenceFlags, u32 {
    NONE = 0; // InferenceFlagsNone
    NO_DEFAULT = 1; // InferenceFlagsNoDefault
    SKIPPED_GENERIC_FUNCTION = 4; // InferenceFlagsSkippedGenericFunction
    NO_CONSTRAINT_CHECKS = 8; // InferenceFlagsNoConstraintChecks
});

flag_set!(InferencePriority, i32 {
    NONE = 0; // InferencePriorityNone
    NAKED_TYPE_VARIABLE = 1; // InferencePriorityNakedTypeVariable
    SPECULATIVE_TUPLE = 2; // InferencePrioritySpeculativeTuple
    SUBSTITUTE_SOURCE = 4; // InferencePrioritySubstituteSource
    HOMOMORPHIC_MAPPED_TYPE = 8; // InferencePriorityHomomorphicMappedType
    PARTIAL_HOMOMORPHIC_MAPPED_TYPE = 16; // InferencePriorityPartialHomomorphicMappedType
    MAPPED_TYPE_CONSTRAINT = 32; // InferencePriorityMappedTypeConstraint
    CONTRAVARIANT_CONDITIONAL = 64; // InferencePriorityContravariantConditional
    RETURN_TYPE = 128; // InferencePriorityReturnType
    LITERAL_KEYOF = 256; // InferencePriorityLiteralKeyof
    NO_CONSTRAINTS = 512; // InferencePriorityNoConstraints
    ALWAYS_STRICT = 1024; // InferencePriorityAlwaysStrict
    MAX_VALUE = 2048; // InferencePriorityMaxValue
    CIRCULARITY = -1; // InferencePriorityCircularity
    PRIORITY_IMPLIES_COMBINATION = 416; // InferencePriorityPriorityImpliesCombination
});

flag_set!(DeclarationMeaning, u32 {
    GET_ACCESSOR = 1; // DeclarationMeaningGetAccessor
    SET_ACCESSOR = 2; // DeclarationMeaningSetAccessor
    PROPERTY_ASSIGNMENT = 4; // DeclarationMeaningPropertyAssignment
    METHOD = 8; // DeclarationMeaningMethod
    PRIVATE_STATIC = 0x10; // DeclarationMeaningPrivateStatic
    GET_OR_SET_ACCESSOR = 3; // DeclarationMeaningGetOrSetAccessor
    PROPERTY_ASSIGNMENT_OR_METHOD = 0xc; // DeclarationMeaningPropertyAssignmentOrMethod
});

int_enum!(DeclarationSpaces, i32 {
    NONE = 0; // DeclarationSpacesNone
    EXPORT_VALUE = 1; // DeclarationSpacesExportValue
    EXPORT_TYPE = 2; // DeclarationSpacesExportType
    EXPORT_NAMESPACE = 4; // DeclarationSpacesExportNamespace
});

int_enum!(IntrinsicTypeKind, i32 {
    UNKNOWN = 0; // IntrinsicTypeKindUnknown
    UPPERCASE = 1; // IntrinsicTypeKindUppercase
    LOWERCASE = 2; // IntrinsicTypeKindLowercase
    CAPITALIZE = 3; // IntrinsicTypeKindCapitalize
    UNCAPITALIZE = 4; // IntrinsicTypeKindUncapitalize
    NO_INFER = 5; // IntrinsicTypeKindNoInfer
});

flag_set!(MappedTypeModifiers, u32 {
    INCLUDE_READONLY = 1; // MappedTypeModifiersIncludeReadonly
    EXCLUDE_READONLY = 2; // MappedTypeModifiersExcludeReadonly
    INCLUDE_OPTIONAL = 4; // MappedTypeModifiersIncludeOptional
    EXCLUDE_OPTIONAL = 8; // MappedTypeModifiersExcludeOptional
});

int_enum!(MappedTypeNameTypeKind, i32 {
    NONE = 0; // MappedTypeNameTypeKindNone
    FILTERING = 1; // MappedTypeNameTypeKindFiltering
    REMAPPING = 2; // MappedTypeNameTypeKindRemapping
});

int_enum!(ReferenceHint, i32 {
    IDENTIFIER = 1; // ReferenceHintIdentifier
    PROPERTY = 2; // ReferenceHintProperty
    EXPORT_ASSIGNMENT = 3; // ReferenceHintExportAssignment
    EXPORT_IMPORT_EQUALS = 5; // ReferenceHintExportImportEquals
    EXPORT_SPECIFIER = 6; // ReferenceHintExportSpecifier
});

flag_set!(TypeFacts, u32 {
    NONE = 0; // TypeFactsNone
    TYPEOF_EQ_STRING = 1; // TypeFactsTypeofEQString
    TYPEOF_EQ_NUMBER = 2; // TypeFactsTypeofEQNumber
    TYPEOF_EQ_BIG_INT = 4; // TypeFactsTypeofEQBigInt
    TYPEOF_EQ_BOOLEAN = 8; // TypeFactsTypeofEQBoolean
    TYPEOF_EQ_SYMBOL = 0x10; // TypeFactsTypeofEQSymbol
    TYPEOF_EQ_OBJECT = 0x20; // TypeFactsTypeofEQObject
    TYPEOF_EQ_FUNCTION = 0x40; // TypeFactsTypeofEQFunction
    TYPEOF_EQ_HOST_OBJECT = 0x80; // TypeFactsTypeofEQHostObject
    TYPEOF_NE_STRING = 0x100; // TypeFactsTypeofNEString
    TYPEOF_NE_NUMBER = 0x200; // TypeFactsTypeofNENumber
    TYPEOF_NE_BIG_INT = 0x400; // TypeFactsTypeofNEBigInt
    TYPEOF_NE_BOOLEAN = 0x800; // TypeFactsTypeofNEBoolean
    TYPEOF_NE_SYMBOL = 0x1000; // TypeFactsTypeofNESymbol
    TYPEOF_NE_OBJECT = 0x2000; // TypeFactsTypeofNEObject
    TYPEOF_NE_FUNCTION = 0x4000; // TypeFactsTypeofNEFunction
    TYPEOF_NE_HOST_OBJECT = 0x8000; // TypeFactsTypeofNEHostObject
    EQ_UNDEFINED = 0x10000; // TypeFactsEQUndefined
    EQ_NULL = 0x20000; // TypeFactsEQNull
    EQ_UNDEFINED_OR_NULL = 0x40000; // TypeFactsEQUndefinedOrNull
    NE_UNDEFINED = 0x80000; // TypeFactsNEUndefined
    NE_NULL = 0x100000; // TypeFactsNENull
    NE_UNDEFINED_OR_NULL = 0x200000; // TypeFactsNEUndefinedOrNull
    TRUTHY = 0x400000; // TypeFactsTruthy
    FALSY = 0x800000; // TypeFactsFalsy
    IS_UNDEFINED = 0x1000000; // TypeFactsIsUndefined
    IS_NULL = 0x2000000; // TypeFactsIsNull
    IS_UNDEFINED_OR_NULL = 0x3000000; // TypeFactsIsUndefinedOrNull
    ALL = 0x7ffffff; // TypeFactsAll
    // SUBMILLI INTERVENTION (O-190): no fact of a type, but of who asks: what a
    // type predicate shows, to which row `empty-object-route-truthiness` adds
    // no fact (`hook_truth_in_walk`, D-1209); Go: checker/checker.go:TypeFacts
    OF_PREDICATE = 0x8000000;
    BASE_STRING_STRICT_FACTS = 0x38fe01; // TypeFactsBaseStringStrictFacts
    BASE_STRING_FACTS = 0xbffe01; // TypeFactsBaseStringFacts
    STRING_STRICT_FACTS = 0xf8fe01; // TypeFactsStringStrictFacts
    STRING_FACTS = 0xfffe01; // TypeFactsStringFacts
    EMPTY_STRING_STRICT_FACTS = 0xb8fe01; // TypeFactsEmptyStringStrictFacts
    EMPTY_STRING_FACTS = 0xbffe01; // TypeFactsEmptyStringFacts
    NON_EMPTY_STRING_STRICT_FACTS = 0x78fe01; // TypeFactsNonEmptyStringStrictFacts
    NON_EMPTY_STRING_FACTS = 0xfffe01; // TypeFactsNonEmptyStringFacts
    BASE_NUMBER_STRICT_FACTS = 0x38fd02; // TypeFactsBaseNumberStrictFacts
    BASE_NUMBER_FACTS = 0xbffd02; // TypeFactsBaseNumberFacts
    NUMBER_STRICT_FACTS = 0xf8fd02; // TypeFactsNumberStrictFacts
    NUMBER_FACTS = 0xfffd02; // TypeFactsNumberFacts
    ZERO_NUMBER_STRICT_FACTS = 0xb8fd02; // TypeFactsZeroNumberStrictFacts
    ZERO_NUMBER_FACTS = 0xbffd02; // TypeFactsZeroNumberFacts
    NON_ZERO_NUMBER_STRICT_FACTS = 0x78fd02; // TypeFactsNonZeroNumberStrictFacts
    NON_ZERO_NUMBER_FACTS = 0xfffd02; // TypeFactsNonZeroNumberFacts
    BASE_BIG_INT_STRICT_FACTS = 0x38fb04; // TypeFactsBaseBigIntStrictFacts
    BASE_BIG_INT_FACTS = 0xbffb04; // TypeFactsBaseBigIntFacts
    BIG_INT_STRICT_FACTS = 0xf8fb04; // TypeFactsBigIntStrictFacts
    BIG_INT_FACTS = 0xfffb04; // TypeFactsBigIntFacts
    ZERO_BIG_INT_STRICT_FACTS = 0xb8fb04; // TypeFactsZeroBigIntStrictFacts
    ZERO_BIG_INT_FACTS = 0xbffb04; // TypeFactsZeroBigIntFacts
    NON_ZERO_BIG_INT_STRICT_FACTS = 0x78fb04; // TypeFactsNonZeroBigIntStrictFacts
    NON_ZERO_BIG_INT_FACTS = 0xfffb04; // TypeFactsNonZeroBigIntFacts
    BASE_BOOLEAN_STRICT_FACTS = 0x38f708; // TypeFactsBaseBooleanStrictFacts
    BASE_BOOLEAN_FACTS = 0xbff708; // TypeFactsBaseBooleanFacts
    BOOLEAN_STRICT_FACTS = 0xf8f708; // TypeFactsBooleanStrictFacts
    BOOLEAN_FACTS = 0xfff708; // TypeFactsBooleanFacts
    FALSE_STRICT_FACTS = 0xb8f708; // TypeFactsFalseStrictFacts
    FALSE_FACTS = 0xbff708; // TypeFactsFalseFacts
    TRUE_STRICT_FACTS = 0x78f708; // TypeFactsTrueStrictFacts
    TRUE_FACTS = 0xfff708; // TypeFactsTrueFacts
    SYMBOL_STRICT_FACTS = 0x78ef10; // TypeFactsSymbolStrictFacts
    SYMBOL_FACTS = 0xffef10; // TypeFactsSymbolFacts
    OBJECT_STRICT_FACTS = 0x785fa0; // TypeFactsObjectStrictFacts
    OBJECT_FACTS = 0xff5fa0; // TypeFactsObjectFacts
    FUNCTION_STRICT_FACTS = 0x783fc0; // TypeFactsFunctionStrictFacts
    FUNCTION_FACTS = 0xff3fc0; // TypeFactsFunctionFacts
    VOID_FACTS = 0x95ff00; // TypeFactsVoidFacts
    UNDEFINED_FACTS = 0x195ff00; // TypeFactsUndefinedFacts
    NULL_FACTS = 0x28edf20; // TypeFactsNullFacts
    EMPTY_OBJECT_STRICT_FACTS = 0x4f8ffff; // TypeFactsEmptyObjectStrictFacts
    EMPTY_OBJECT_FACTS = 0x4ffffff; // TypeFactsEmptyObjectFacts
    UNKNOWN_FACTS = 0x4ffffff; // TypeFactsUnknownFacts
    ALL_TYPEOF_NE = 0x87f00; // TypeFactsAllTypeofNE
    OR_FACTS_MASK = 0x2040; // TypeFactsOrFactsMask
    AND_FACTS_MASK = 0x7ffdfbf; // TypeFactsAndFactsMask
});

flag_set!(IterationUse, u32 {
    ALLOWS_SYNC_ITERABLES_FLAG = 1; // IterationUseAllowsSyncIterablesFlag
    ALLOWS_ASYNC_ITERABLES_FLAG = 2; // IterationUseAllowsAsyncIterablesFlag
    ALLOWS_STRING_INPUT_FLAG = 4; // IterationUseAllowsStringInputFlag
    FOR_OF_FLAG = 8; // IterationUseForOfFlag
    YIELD_STAR_FLAG = 0x10; // IterationUseYieldStarFlag
    SPREAD_FLAG = 0x20; // IterationUseSpreadFlag
    DESTRUCTURING_FLAG = 0x40; // IterationUseDestructuringFlag
    POSSIBLY_OUT_OF_BOUNDS = 0x80; // IterationUsePossiblyOutOfBounds
    ELEMENT = 1; // IterationUseElement
    SPREAD = 0x21; // IterationUseSpread
    DESTRUCTURING = 0x41; // IterationUseDestructuring
    FOR_OF = 0xd; // IterationUseForOf
    FOR_AWAIT_OF = 0xf; // IterationUseForAwaitOf
    YIELD_STAR = 0x11; // IterationUseYieldStar
    ASYNC_YIELD_STAR = 0x13; // IterationUseAsyncYieldStar
    GENERATOR_RETURN_TYPE = 1; // IterationUseGeneratorReturnType
    ASYNC_GENERATOR_RETURN_TYPE = 2; // IterationUseAsyncGeneratorReturnType
    CACHE_FLAGS = 0xb; // IterationUseCacheFlags
});

int_enum!(IterationTypeKind, i32 {
    YIELD = 0; // IterationTypeKindYield
    RETURN = 1; // IterationTypeKindReturn
    NEXT = 2; // IterationTypeKindNext
});

flag_set!(UnusedKind, i32 {
    LOCAL = 0; // UnusedKindLocal
    PARAMETER = 1; // UnusedKindParameter
});

flag_set!(PredicateSemantics, u32 {
    NONE = 0; // PredicateSemanticsNone
    ALWAYS = 1; // PredicateSemanticsAlways
    NEVER = 2; // PredicateSemanticsNever
    SOMETIMES = 3; // PredicateSemanticsSometimes
});

int_enum!(UnionReduction, i32 {
    NONE = 0; // UnionReductionNone
    LITERAL = 1; // UnionReductionLiteral
    SUBTYPE = 2; // UnionReductionSubtype
});

flag_set!(IntersectionFlags, u32 {
    NONE = 0; // IntersectionFlagsNone
    NO_SUPERTYPE_REDUCTION = 1; // IntersectionFlagsNoSupertypeReduction
    NO_CONSTRAINT_REDUCTION = 2; // IntersectionFlagsNoConstraintReduction
});

int_enum!(SignatureKind, i32 {
    CALL = 0; // SignatureKindCall
    CONSTRUCT = 1; // SignatureKindConstruct
});

int_enum!(MemberOverrideStatus, i32 {
    NONE = 0; // MemberOverrideStatusNone
    NEEDS_OVERRIDE = 1; // MemberOverrideStatusNeedsOverride
    HAS_INVALID_OVERRIDE = 2; // MemberOverrideStatusHasInvalidOverride
});

flag_set!(ContextFlags, u32 {
    NONE = 0; // ContextFlagsNone
    SIGNATURE = 1; // ContextFlagsSignature
    NO_CONSTRAINTS = 2; // ContextFlagsNoConstraints
    IGNORE_NODE_INFERENCES = 4; // ContextFlagsIgnoreNodeInferences
    SKIP_BINDING_PATTERNS = 8; // ContextFlagsSkipBindingPatterns
});

flag_set!(TypeFormatFlags, u32 {
    NONE = 0; // TypeFormatFlagsNone
    NO_TRUNCATION = 1; // TypeFormatFlagsNoTruncation
    WRITE_ARRAY_AS_GENERIC_TYPE = 2; // TypeFormatFlagsWriteArrayAsGenericType
    GENERATE_NAMES_FOR_SHADOWED_TYPE_PARAMS = 4; // TypeFormatFlagsGenerateNamesForShadowedTypeParams
    USE_STRUCTURAL_FALLBACK = 8; // TypeFormatFlagsUseStructuralFallback
    WRITE_TYPE_ARGUMENTS_OF_SIGNATURE = 0x20; // TypeFormatFlagsWriteTypeArgumentsOfSignature
    USE_FULLY_QUALIFIED_TYPE = 0x40; // TypeFormatFlagsUseFullyQualifiedType
    SUPPRESS_ANY_RETURN_TYPE = 0x100; // TypeFormatFlagsSuppressAnyReturnType
    MULTILINE_OBJECT_LITERALS = 0x400; // TypeFormatFlagsMultilineObjectLiterals
    WRITE_CLASS_EXPRESSION_AS_TYPE_LITERAL = 0x800; // TypeFormatFlagsWriteClassExpressionAsTypeLiteral
    USE_TYPE_OF_FUNCTION = 0x1000; // TypeFormatFlagsUseTypeOfFunction
    OMIT_PARAMETER_MODIFIERS = 0x2000; // TypeFormatFlagsOmitParameterModifiers
    USE_ALIAS_DEFINED_OUTSIDE_CURRENT_SCOPE = 0x4000; // TypeFormatFlagsUseAliasDefinedOutsideCurrentScope
    USE_SINGLE_QUOTES_FOR_STRING_LITERAL_TYPE = 0x10000000; // TypeFormatFlagsUseSingleQuotesForStringLiteralType
    NO_TYPE_REDUCTION = 0x20000000; // TypeFormatFlagsNoTypeReduction
    USE_INSTANTIATION_EXPRESSIONS = 0x40000000; // TypeFormatFlagsUseInstantiationExpressions
    OMIT_THIS_PARAMETER = 0x2000000; // TypeFormatFlagsOmitThisParameter
    WRITE_CALL_STYLE_SIGNATURE = 0x8000000; // TypeFormatFlagsWriteCallStyleSignature
    ALLOW_UNIQUE_ES_SYMBOL_TYPE = 0x100000; // TypeFormatFlagsAllowUniqueESSymbolType
    ADD_UNDEFINED = 0x20000; // TypeFormatFlagsAddUndefined
    WRITE_ARROW_STYLE_SIGNATURE = 0x40000; // TypeFormatFlagsWriteArrowStyleSignature
    IN_ARRAY_TYPE = 0x80000; // TypeFormatFlagsInArrayType
    IN_ELEMENT_TYPE = 0x200000; // TypeFormatFlagsInElementType
    IN_FIRST_TYPE_ARGUMENT = 0x400000; // TypeFormatFlagsInFirstTypeArgument
    IN_TYPE_ALIAS = 0x800000; // TypeFormatFlagsInTypeAlias
});

flag_set!(SymbolFormatFlags, u32 {
    NONE = 0; // SymbolFormatFlagsNone
    WRITE_TYPE_PARAMETERS_OR_ARGUMENTS = 1; // SymbolFormatFlagsWriteTypeParametersOrArguments
    USE_ONLY_EXTERNAL_ALIASING = 2; // SymbolFormatFlagsUseOnlyExternalAliasing
    ALLOW_ANY_NODE_KIND = 4; // SymbolFormatFlagsAllowAnyNodeKind
    USE_ALIAS_DEFINED_OUTSIDE_CURRENT_SCOPE = 8; // SymbolFormatFlagsUseAliasDefinedOutsideCurrentScope
    WRITE_COMPUTED_PROPS = 0x10; // SymbolFormatFlagsWriteComputedProps
    DO_NOT_INCLUDE_SYMBOL_CHAIN = 0x20; // SymbolFormatFlagsDoNotIncludeSymbolChain
});

int_enum!(MembersOrExportsResolutionKind, i64 {
    RESOLVED_EXPORTS = 0; // MembersOrExportsResolutionKindResolvedExports
    RESOLVED_MEMBERS = 1; // MembersOrExportsResolutionKindResolvedMembers
});

flag_set!(VarianceFlags, u32 {
    INVARIANT = 0; // VarianceFlagsInvariant
    COVARIANT = 1; // VarianceFlagsCovariant
    CONTRAVARIANT = 2; // VarianceFlagsContravariant
    BIVARIANT = 3; // VarianceFlagsBivariant
    INDEPENDENT = 4; // VarianceFlagsIndependent
    VARIANCE_MASK = 7; // VarianceFlagsVarianceMask
    UNMEASURABLE = 8; // VarianceFlagsUnmeasurable
    UNRELIABLE = 0x10; // VarianceFlagsUnreliable
    ALLOWS_STRUCTURAL_FALLBACK = 0x18; // VarianceFlagsAllowsStructuralFallback
});

flag_set!(AccessFlags, u32 {
    NONE = 0; // AccessFlagsNone
    INCLUDE_UNDEFINED = 1; // AccessFlagsIncludeUndefined
    NO_INDEX_SIGNATURES = 2; // AccessFlagsNoIndexSignatures
    WRITING = 4; // AccessFlagsWriting
    CACHE_SYMBOL = 8; // AccessFlagsCacheSymbol
    ALLOW_MISSING = 0x10; // AccessFlagsAllowMissing
    EXPRESSION_POSITION = 0x20; // AccessFlagsExpressionPosition
    REPORT_DEPRECATED = 0x40; // AccessFlagsReportDeprecated
    SUPPRESS_NO_IMPLICIT_ANY_ERROR = 0x80; // AccessFlagsSuppressNoImplicitAnyError
    CONTEXTUAL = 0x100; // AccessFlagsContextual
    PERSISTENT = 1; // AccessFlagsPersistent
});

flag_set!(NodeCheckFlags, u32 {
    NONE = 0; // NodeCheckFlagsNone
    TYPE_CHECKED = 1; // NodeCheckFlagsTypeChecked
    CONTEXT_CHECKED = 0x40; // NodeCheckFlagsContextChecked
    ENUM_VALUES_COMPUTED = 0x400; // NodeCheckFlagsEnumValuesComputed
    ASSIGNMENTS_MARKED = 0x20000; // NodeCheckFlagsAssignmentsMarked
    IN_CHECK_IDENTIFIER = 0x400000; // NodeCheckFlagsInCheckIdentifier
    INITIALIZER_IS_UNDEFINED = 0x1000000; // NodeCheckFlagsInitializerIsUndefined
    INITIALIZER_IS_UNDEFINED_COMPUTED = 0x2000000; // NodeCheckFlagsInitializerIsUndefinedComputed
});

flag_set!(TypeFlags, u32 {
    NONE = 0; // TypeFlagsNone
    ANY = 1; // TypeFlagsAny
    UNKNOWN = 2; // TypeFlagsUnknown
    UNDEFINED = 4; // TypeFlagsUndefined
    NULL = 8; // TypeFlagsNull
    VOID = 0x10; // TypeFlagsVoid
    STRING = 0x20; // TypeFlagsString
    NUMBER = 0x40; // TypeFlagsNumber
    BIG_INT = 0x80; // TypeFlagsBigInt
    BOOLEAN = 0x100; // TypeFlagsBoolean
    ES_SYMBOL = 0x200; // TypeFlagsESSymbol
    STRING_LITERAL = 0x400; // TypeFlagsStringLiteral
    NUMBER_LITERAL = 0x800; // TypeFlagsNumberLiteral
    BIG_INT_LITERAL = 0x1000; // TypeFlagsBigIntLiteral
    BOOLEAN_LITERAL = 0x2000; // TypeFlagsBooleanLiteral
    UNIQUE_ES_SYMBOL = 0x4000; // TypeFlagsUniqueESSymbol
    ENUM_LITERAL = 0x8000; // TypeFlagsEnumLiteral
    ENUM = 0x10000; // TypeFlagsEnum
    NON_PRIMITIVE = 0x20000; // TypeFlagsNonPrimitive
    NEVER = 0x40000; // TypeFlagsNever
    TYPE_PARAMETER = 0x80000; // TypeFlagsTypeParameter
    OBJECT = 0x100000; // TypeFlagsObject
    INDEX = 0x200000; // TypeFlagsIndex
    TEMPLATE_LITERAL = 0x400000; // TypeFlagsTemplateLiteral
    STRING_MAPPING = 0x800000; // TypeFlagsStringMapping
    SUBSTITUTION = 0x1000000; // TypeFlagsSubstitution
    INDEXED_ACCESS = 0x2000000; // TypeFlagsIndexedAccess
    CONDITIONAL = 0x4000000; // TypeFlagsConditional
    UNION = 0x8000000; // TypeFlagsUnion
    INTERSECTION = 0x10000000; // TypeFlagsIntersection
    RESERVED1 = 0x20000000; // TypeFlagsReserved1
    RESERVED2 = 0x40000000; // TypeFlagsReserved2
    RESERVED3 = 0x80000000; // TypeFlagsReserved3
    ANY_OR_UNKNOWN = 3; // TypeFlagsAnyOrUnknown
    NULLABLE = 0xc; // TypeFlagsNullable
    LITERAL = 0x3c00; // TypeFlagsLiteral
    UNIT = 0x17c0c; // TypeFlagsUnit
    FRESHABLE = 0x13c00; // TypeFlagsFreshable
    STRING_OR_NUMBER_LITERAL = 0xc00; // TypeFlagsStringOrNumberLiteral
    STRING_OR_NUMBER_LITERAL_OR_UNIQUE = 0x4c00; // TypeFlagsStringOrNumberLiteralOrUnique
    DEFINITELY_FALSY = 0x3c1c; // TypeFlagsDefinitelyFalsy
    POSSIBLY_FALSY = 0x3dfc; // TypeFlagsPossiblyFalsy
    INTRINSIC = 0x602ff; // TypeFlagsIntrinsic
    STRING_LIKE = 0xc00420; // TypeFlagsStringLike
    NUMBER_LIKE = 0x10840; // TypeFlagsNumberLike
    BIG_INT_LIKE = 0x1080; // TypeFlagsBigIntLike
    BOOLEAN_LIKE = 0x2100; // TypeFlagsBooleanLike
    ENUM_LIKE = 0x18000; // TypeFlagsEnumLike
    ES_SYMBOL_LIKE = 0x4200; // TypeFlagsESSymbolLike
    VOID_LIKE = 0x14; // TypeFlagsVoidLike
    PRIMITIVE = 0xc1fffc; // TypeFlagsPrimitive
    DEFINITELY_NON_NULLABLE = 0xd3ffe0; // TypeFlagsDefinitelyNonNullable
    DISJOINT_DOMAINS = 0xc37ffc; // TypeFlagsDisjointDomains
    UNION_OR_INTERSECTION = 0x18000000; // TypeFlagsUnionOrIntersection
    STRUCTURED_TYPE = 0x18100000; // TypeFlagsStructuredType
    TYPE_VARIABLE = 0x2080000; // TypeFlagsTypeVariable
    INSTANTIABLE_NON_PRIMITIVE = 0x7080000; // TypeFlagsInstantiableNonPrimitive
    INSTANTIABLE_PRIMITIVE = 0xe00000; // TypeFlagsInstantiablePrimitive
    INSTANTIABLE = 0x7e80000; // TypeFlagsInstantiable
    STRUCTURED_OR_INSTANTIABLE = 0x1ff80000; // TypeFlagsStructuredOrInstantiable
    OBJECT_FLAGS_TYPE = 0x1814000d; // TypeFlagsObjectFlagsType
    SIMPLIFIABLE = 0x6200000; // TypeFlagsSimplifiable
    SINGLETON = 0x603ff; // TypeFlagsSingleton
    NARROWABLE = 0x1ffb7fe3; // TypeFlagsNarrowable
    INCLUDES_MASK = 0x18d7ffff; // TypeFlagsIncludesMask
    INCLUDES_MISSING_TYPE = 0x80000; // TypeFlagsIncludesMissingType
    INCLUDES_NON_WIDENING_TYPE = 0x200000; // TypeFlagsIncludesNonWideningType
    INCLUDES_WILDCARD = 0x2000000; // TypeFlagsIncludesWildcard
    INCLUDES_EMPTY_OBJECT = 0x4000000; // TypeFlagsIncludesEmptyObject
    INCLUDES_INSTANTIABLE = 0x1000000; // TypeFlagsIncludesInstantiable
    INCLUDES_CONSTRAINED_TYPE_VARIABLE = 0x20000000; // TypeFlagsIncludesConstrainedTypeVariable
    INCLUDES_ERROR = 0x40000000; // TypeFlagsIncludesError
    NOT_PRIMITIVE_UNION = 0x11140013; // TypeFlagsNotPrimitiveUnion
});

flag_set!(ObjectFlags, u32 {
    NONE = 0; // ObjectFlagsNone
    CLASS = 1; // ObjectFlagsClass
    INTERFACE = 2; // ObjectFlagsInterface
    REFERENCE = 4; // ObjectFlagsReference
    TUPLE = 8; // ObjectFlagsTuple
    ANONYMOUS = 0x10; // ObjectFlagsAnonymous
    MAPPED = 0x20; // ObjectFlagsMapped
    INSTANTIATED = 0x40; // ObjectFlagsInstantiated
    OBJECT_LITERAL = 0x80; // ObjectFlagsObjectLiteral
    EVOLVING_ARRAY = 0x100; // ObjectFlagsEvolvingArray
    OBJECT_LITERAL_PATTERN_WITH_COMPUTED_PROPERTIES = 0x200; // ObjectFlagsObjectLiteralPatternWithComputedProperties
    REVERSE_MAPPED = 0x400; // ObjectFlagsReverseMapped
    // SUBMILLI INTERVENTION (D-1006): new; set only on the types that
    // `profile::fresh_values` builds in `submilli` mode, of a value no other
    // place holds. The bit is the pin's `ObjectFlagsJsxAttributes`, which
    // left with JSX; Go: checker/types.go:ObjectFlags
    HELD_HERE = 0x800;
    FRESH_LITERAL = 0x2000; // ObjectFlagsFreshLiteral
    ARRAY_LITERAL = 0x4000; // ObjectFlagsArrayLiteral
    PRIMITIVE_UNION = 0x8000; // ObjectFlagsPrimitiveUnion
    CONTAINS_WIDENING_TYPE = 0x10000; // ObjectFlagsContainsWideningType
    CONTAINS_OBJECT_OR_ARRAY_LITERAL = 0x20000; // ObjectFlagsContainsObjectOrArrayLiteral
    NON_INFERRABLE_TYPE = 0x40000; // ObjectFlagsNonInferrableType
    COULD_CONTAIN_TYPE_VARIABLES_COMPUTED = 0x80000; // ObjectFlagsCouldContainTypeVariablesComputed
    COULD_CONTAIN_TYPE_VARIABLES = 0x100000; // ObjectFlagsCouldContainTypeVariables
    MEMBERS_RESOLVED = 0x200000; // ObjectFlagsMembersResolved
    CLASS_OR_INTERFACE = 3; // ObjectFlagsClassOrInterface
    REQUIRES_WIDENING = 0x30000; // ObjectFlagsRequiresWidening
    PROPAGATING_FLAGS = 0x70000; // ObjectFlagsPropagatingFlags
    INSTANTIATED_MAPPED = 0x60; // ObjectFlagsInstantiatedMapped
    OBJECT_TYPE_KIND_MASK = 0x300053f; // ObjectFlagsObjectTypeKindMask
    CONTAINS_SPREAD = 0x400000; // ObjectFlagsContainsSpread
    OBJECT_REST_TYPE = 0x800000; // ObjectFlagsObjectRestType
    INSTANTIATION_EXPRESSION_TYPE = 0x1000000; // ObjectFlagsInstantiationExpressionType
    SINGLE_SIGNATURE_TYPE = 0x2000000; // ObjectFlagsSingleSignatureType
    IS_CLASS_INSTANCE_CLONE = 0x4000000; // ObjectFlagsIsClassInstanceClone
    IDENTICAL_BASE_TYPE_CALCULATED = 0x8000000; // ObjectFlagsIdenticalBaseTypeCalculated
    IDENTICAL_BASE_TYPE_EXISTS = 0x10000000; // ObjectFlagsIdenticalBaseTypeExists
    FROM_TYPE_NODE = 0x20000000; // ObjectFlagsFromTypeNode
    IS_GENERIC_TYPE_COMPUTED = 0x400000; // ObjectFlagsIsGenericTypeComputed
    IS_GENERIC_OBJECT_TYPE = 0x800000; // ObjectFlagsIsGenericObjectType
    IS_GENERIC_INDEX_TYPE = 0x1000000; // ObjectFlagsIsGenericIndexType
    IS_GENERIC_TYPE = 0x1800000; // ObjectFlagsIsGenericType
    CONTAINS_INTERSECTIONS = 0x2000000; // ObjectFlagsContainsIntersections
    IS_UNKNOWN_LIKE_UNION_COMPUTED = 0x4000000; // ObjectFlagsIsUnknownLikeUnionComputed
    IS_UNKNOWN_LIKE_UNION = 0x8000000; // ObjectFlagsIsUnknownLikeUnion
    IS_UNIFORM_ENUM_COMPUTED = 0x10000000; // ObjectFlagsIsUniformEnumComputed
    IS_UNIFORM_ENUM = 0x20000000; // ObjectFlagsIsUniformEnum
    IS_NEVER_INTERSECTION_COMPUTED = 0x2000000; // ObjectFlagsIsNeverIntersectionComputed
    IS_NEVER_INTERSECTION = 0x4000000; // ObjectFlagsIsNeverIntersection
    IS_CONSTRAINED_TYPE_VARIABLE = 0x8000000; // ObjectFlagsIsConstrainedTypeVariable
});

flag_set!(ElementFlags, u32 {
    NONE = 0; // ElementFlagsNone
    REQUIRED = 1; // ElementFlagsRequired
    OPTIONAL = 2; // ElementFlagsOptional
    REST = 4; // ElementFlagsRest
    VARIADIC = 8; // ElementFlagsVariadic
    FIXED = 3; // ElementFlagsFixed
    VARIABLE = 0xc; // ElementFlagsVariable
    NON_REQUIRED = 0xe; // ElementFlagsNonRequired
    NON_REST = 0xb; // ElementFlagsNonRest
});

flag_set!(IndexFlags, u32 {
    NONE = 0; // IndexFlagsNone
    STRINGS_ONLY = 1; // IndexFlagsStringsOnly
    NO_INDEX_SIGNATURES = 2; // IndexFlagsNoIndexSignatures
    NO_REDUCIBLE_CHECK = 4; // IndexFlagsNoReducibleCheck
});

flag_set!(SignatureFlags, u32 {
    NONE = 0; // SignatureFlagsNone
    HAS_REST_PARAMETER = 1; // SignatureFlagsHasRestParameter
    HAS_LITERAL_TYPES = 2; // SignatureFlagsHasLiteralTypes
    CONSTRUCT = 4; // SignatureFlagsConstruct
    ABSTRACT = 8; // SignatureFlagsAbstract
    IS_INNER_CALL_CHAIN = 0x10; // SignatureFlagsIsInnerCallChain
    IS_OUTER_CALL_CHAIN = 0x20; // SignatureFlagsIsOuterCallChain
    IS_NON_INFERRABLE = 0x80; // SignatureFlagsIsNonInferrable
    IS_SIGNATURE_CANDIDATE_FOR_OVERLOAD_FAILURE = 0x100; // SignatureFlagsIsSignatureCandidateForOverloadFailure
    PROPAGATING_FLAGS = 0x10f; // SignatureFlagsPropagatingFlags
    CALL_CHAIN_FLAGS = 0x30; // SignatureFlagsCallChainFlags
});

int_enum!(TypePredicateKind, i32 {
    THIS = 0; // TypePredicateKindThis
    IDENTIFIER = 1; // TypePredicateKindIdentifier
    ASSERTS_THIS = 2; // TypePredicateKindAssertsThis
    ASSERTS_IDENTIFIER = 3; // TypePredicateKindAssertsIdentifier
});

int_enum!(Ternary, i8 {
    FALSE = 0; // TernaryFalse
    UNKNOWN = 1; // TernaryUnknown
    MAYBE = 3; // TernaryMaybe
    TRUE = -1; // TernaryTrue
});

flag_set!(SignatureCheckMode, u32 {
    NONE = 0; // SignatureCheckModeNone
    BIVARIANT_CALLBACK = 1; // SignatureCheckModeBivariantCallback
    STRICT_CALLBACK = 2; // SignatureCheckModeStrictCallback
    IGNORE_RETURN_TYPES = 4; // SignatureCheckModeIgnoreReturnTypes
    STRICT_ARITY = 8; // SignatureCheckModeStrictArity
    STRICT_TOP_SIGNATURE = 0x10; // SignatureCheckModeStrictTopSignature
    CALLBACK = 3; // SignatureCheckModeCallback
});

flag_set!(MinArgumentCountFlags, u32 {
    NONE = 0; // MinArgumentCountFlagsNone
    VOID_IS_NON_OPTIONAL = 2; // MinArgumentCountFlagsVoidIsNonOptional
});

flag_set!(IntersectionState, u32 {
    NONE = 0; // IntersectionStateNone
    SOURCE = 1; // IntersectionStateSource
    TARGET = 2; // IntersectionStateTarget
});

flag_set!(RecursionFlags, u32 {
    NONE = 0; // RecursionFlagsNone
    SOURCE = 1; // RecursionFlagsSource
    TARGET = 2; // RecursionFlagsTarget
    BOTH = 3; // RecursionFlagsBoth
});

flag_set!(ExpandingFlags, u8 {
    NONE = 0; // ExpandingFlagsNone
    SOURCE = 1; // ExpandingFlagsSource
    TARGET = 2; // ExpandingFlagsTarget
    BOTH = 3; // ExpandingFlagsBoth
});

flag_set!(RelationComparisonResult, u32 {
    NONE = 0; // RelationComparisonResultNone
    SUCCEEDED = 1; // RelationComparisonResultSucceeded
    FAILED = 2; // RelationComparisonResultFailed
    REPORTS_UNMEASURABLE = 8; // RelationComparisonResultReportsUnmeasurable
    REPORTS_UNRELIABLE = 0x10; // RelationComparisonResultReportsUnreliable
    COMPLEXITY_OVERFLOW = 0x20; // RelationComparisonResultComplexityOverflow
    REPORTS_MASK = 0x18; // RelationComparisonResultReportsMask
    OVERFLOW = 0x20; // RelationComparisonResultOverflow
});

int_enum!(TypeMapperKind, i32 {
    UNKNOWN = 0; // TypeMapperKindUnknown
    SIMPLE = 1; // TypeMapperKindSimple
    ARRAY = 2; // TypeMapperKindArray
    MERGED = 3; // TypeMapperKindMerged
});

int_enum!(AssignmentKind, i32 {
    NONE = 0; // AssignmentKindNone
    DEFINITE = 1; // AssignmentKindDefinite
    COMPOUND = 2; // AssignmentKindCompound
});

int_enum!(PropertyNameNodeKind, i64 {
    IDENTIFIER = 0; // PropertyNameNodeKindIdentifier
    NUMERIC_LITERAL = 1; // PropertyNameNodeKindNumericLiteral
    STRING_LITERAL = 2; // PropertyNameNodeKindStringLiteral
});
