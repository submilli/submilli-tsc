//! The flag and enum types of the AST, the scanner, the parser and the
//! symbol and flow data that the binder fills, as `flag_set!` and `int_enum!`
//! types. Their readers own what each flag means. It re-exports the core
//! crate's `flags`, so `crate::flags::` names both.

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

pub use submilli_tsc_core::flags::*;
use submilli_tsc_core::{flag_set, int_enum};

flag_set!(CheckFlags, u32 {
    NONE = 0; // CheckFlagsNone
    INSTANTIATED = 1; // CheckFlagsInstantiated
    SYNTHETIC_PROPERTY = 2; // CheckFlagsSyntheticProperty
    SYNTHETIC_METHOD = 4; // CheckFlagsSyntheticMethod
    READONLY = 8; // CheckFlagsReadonly
    READ_PARTIAL = 0x10; // CheckFlagsReadPartial
    WRITE_PARTIAL = 0x20; // CheckFlagsWritePartial
    HAS_NON_UNIFORM_TYPE = 0x40; // CheckFlagsHasNonUniformType
    HAS_LITERAL_TYPE = 0x80; // CheckFlagsHasLiteralType
    CONTAINS_PUBLIC = 0x100; // CheckFlagsContainsPublic
    CONTAINS_PROTECTED = 0x200; // CheckFlagsContainsProtected
    CONTAINS_PRIVATE = 0x400; // CheckFlagsContainsPrivate
    CONTAINS_WRITE_PUBLIC = 0x800; // CheckFlagsContainsWritePublic
    CONTAINS_WRITE_PROTECTED = 0x1000; // CheckFlagsContainsWriteProtected
    CONTAINS_WRITE_PRIVATE = 0x2000; // CheckFlagsContainsWritePrivate
    CONTAINS_STATIC = 0x4000; // CheckFlagsContainsStatic
    LATE = 0x8000; // CheckFlagsLate
    REVERSE_MAPPED = 0x10000; // CheckFlagsReverseMapped
    OPTIONAL_PARAMETER = 0x20000; // CheckFlagsOptionalParameter
    REST_PARAMETER = 0x40000; // CheckFlagsRestParameter
    DEFERRED_TYPE = 0x80000; // CheckFlagsDeferredType
    HAS_NEVER_TYPE = 0x100000; // CheckFlagsHasNeverType
    MAPPED = 0x200000; // CheckFlagsMapped
    STRIP_OPTIONAL = 0x400000; // CheckFlagsStripOptional
    UNRESOLVED = 0x800000; // CheckFlagsUnresolved
    IS_DISCRIMINANT_COMPUTED = 0x1000000; // CheckFlagsIsDiscriminantComputed
    IS_DISCRIMINANT = 0x2000000; // CheckFlagsIsDiscriminant
    INDEX_SYMBOL = 0x4000000; // CheckFlagsIndexSymbol
    SYNTHETIC = 6; // CheckFlagsSynthetic
    NON_UNIFORM_AND_LITERAL = 0xc0; // CheckFlagsNonUniformAndLiteral
    PARTIAL = 0x30; // CheckFlagsPartial
});

flag_set!(FlowFlags, u32 {
    UNREACHABLE = 1; // FlowFlagsUnreachable
    START = 2; // FlowFlagsStart
    BRANCH_LABEL = 4; // FlowFlagsBranchLabel
    LOOP_LABEL = 8; // FlowFlagsLoopLabel
    ASSIGNMENT = 0x10; // FlowFlagsAssignment
    TRUE_CONDITION = 0x20; // FlowFlagsTrueCondition
    FALSE_CONDITION = 0x40; // FlowFlagsFalseCondition
    SWITCH_CLAUSE = 0x80; // FlowFlagsSwitchClause
    ARRAY_MUTATION = 0x100; // FlowFlagsArrayMutation
    CALL = 0x200; // FlowFlagsCall
    REDUCE_LABEL = 0x400; // FlowFlagsReduceLabel
    REFERENCED = 0x800; // FlowFlagsReferenced
    SHARED = 0x1000; // FlowFlagsShared
    // SUBMILLI INTERVENTION (O-136): a call node of the binder that is a
    // write of a property the pin makes no flow node for
    // (`Binder::note_write`, `submilli` mode only), whose node is the
    // written target; Go: ast/flow.go:FlowFlags
    SUBMILLI_WRITE = 0x2000;
    // SUBMILLI INTERVENTION (O-187): the writes of a `switch`'s tests
    // (`submilli` mode only, `Binder::bind_switch_statement`): alone, the
    // holder of the identifiers a `switch`'s tests assign (its node the
    // case block, its antecedent the holder of the `switch` whose test
    // holds it, its antecedents those writes and the holders of the
    // `switch`es in its tests), which no flow reaches; with `ASSIGNMENT`,
    // a node past which a variable a test assigns has its declared type
    // (its node the case block, its antecedents the holder and the count
    // of the holder's entries it covers, `u64::MAX` for all); Go:
    // ast/flow.go:FlowFlags
    SUBMILLI_CASE_WRITES = 0x4000;
    // SUBMILLI INTERVENTION (O-205): a condition node of the binder for a
    // way of the left operand of its node that the pin's flow lacks
    // (`Binder::add_left_way`, `submilli` mode only): with
    // `FALSE_CONDITION`, of a `??=` whose left side is falsy, not nullish;
    // with `TRUE_CONDITION`, of an `a && b` whose value is a falsy `a` that
    // is there, where a chain reads its member (O-206); Go:
    // ast/flow.go:FlowFlags
    SUBMILLI_LEFT_WAY = 0x8000;
    LABEL = 0xc; // FlowFlagsLabel
    CONDITION = 0x60; // FlowFlagsCondition
});

flag_set!(FunctionFlags, u32 {
    NORMAL = 0; // FunctionFlagsNormal
    GENERATOR = 1; // FunctionFlagsGenerator
    ASYNC = 2; // FunctionFlagsAsync
    INVALID = 4; // FunctionFlagsInvalid
    ASYNC_GENERATOR = 3; // FunctionFlagsAsyncGenerator
});

flag_set!(ModifierFlags, u32 {
    NONE = 0; // ModifierFlagsNone
    PUBLIC = 1; // ModifierFlagsPublic
    PRIVATE = 2; // ModifierFlagsPrivate
    PROTECTED = 4; // ModifierFlagsProtected
    READONLY = 8; // ModifierFlagsReadonly
    OVERRIDE = 0x10; // ModifierFlagsOverride
    EXPORT = 0x20; // ModifierFlagsExport
    ABSTRACT = 0x40; // ModifierFlagsAbstract
    AMBIENT = 0x80; // ModifierFlagsAmbient
    STATIC = 0x100; // ModifierFlagsStatic
    ACCESSOR = 0x200; // ModifierFlagsAccessor
    ASYNC = 0x400; // ModifierFlagsAsync
    DEFAULT = 0x800; // ModifierFlagsDefault
    CONST = 0x1000; // ModifierFlagsConst
    IN = 0x2000; // ModifierFlagsIn
    OUT = 0x4000; // ModifierFlagsOut
    DECORATOR = 0x8000; // ModifierFlagsDecorator
    DEPRECATED = 0x10000; // ModifierFlagsDeprecated
    JS_DOC_PUBLIC = 0x800000; // ModifierFlagsJSDocPublic
    JS_DOC_PRIVATE = 0x1000000; // ModifierFlagsJSDocPrivate
    JS_DOC_PROTECTED = 0x2000000; // ModifierFlagsJSDocProtected
    JS_DOC_READONLY = 0x4000000; // ModifierFlagsJSDocReadonly
    JS_DOC_OVERRIDE = 0x8000000; // ModifierFlagsJSDocOverride
    HAS_COMPUTED_JS_DOC_MODIFIERS = 0x10000000; // ModifierFlagsHasComputedJSDocModifiers
    HAS_COMPUTED_FLAGS = 0x20000000; // ModifierFlagsHasComputedFlags
    SYNTACTIC_OR_JS_DOC_MODIFIERS = 0x1f; // ModifierFlagsSyntacticOrJSDocModifiers
    SYNTACTIC_ONLY_MODIFIERS = 0xffe0; // ModifierFlagsSyntacticOnlyModifiers
    SYNTACTIC_MODIFIERS = 0xffff; // ModifierFlagsSyntacticModifiers
    JS_DOC_CACHE_ONLY_MODIFIERS = 0xf800000; // ModifierFlagsJSDocCacheOnlyModifiers
    JS_DOC_ONLY_MODIFIERS = 0x10000; // ModifierFlagsJSDocOnlyModifiers
    NON_CACHE_ONLY_MODIFIERS = 0x1ffff; // ModifierFlagsNonCacheOnlyModifiers
    ACCESSIBILITY_MODIFIER = 7; // ModifierFlagsAccessibilityModifier
    PARAMETER_PROPERTY_MODIFIER = 0x1f; // ModifierFlagsParameterPropertyModifier
    NON_PUBLIC_ACCESSIBILITY_MODIFIER = 6; // ModifierFlagsNonPublicAccessibilityModifier
    TYPE_SCRIPT_MODIFIER = 0x70df; // ModifierFlagsTypeScriptModifier
    EXPORT_DEFAULT = 0x820; // ModifierFlagsExportDefault
    ALL = 0x1ffff; // ModifierFlagsAll
    MODIFIER = 0x17fff; // ModifierFlagsModifier
});

flag_set!(NodeFlags, u32 {
    NONE = 0; // NodeFlagsNone
    LET = 1; // NodeFlagsLet
    CONST = 2; // NodeFlagsConst
    USING = 4; // NodeFlagsUsing
    REPARSED = 8; // NodeFlagsReparsed
    SYNTHESIZED = 0x10; // NodeFlagsSynthesized
    OPTIONAL_CHAIN = 0x20; // NodeFlagsOptionalChain
    EXPORT_CONTEXT = 0x40; // NodeFlagsExportContext
    CONTAINS_THIS = 0x80; // NodeFlagsContainsThis
    HAS_IMPLICIT_RETURN = 0x100; // NodeFlagsHasImplicitReturn
    HAS_EXPLICIT_RETURN = 0x200; // NodeFlagsHasExplicitReturn
    DISALLOW_IN_CONTEXT = 0x400; // NodeFlagsDisallowInContext
    YIELD_CONTEXT = 0x800; // NodeFlagsYieldContext
    DECORATOR_CONTEXT = 0x1000; // NodeFlagsDecoratorContext
    AWAIT_CONTEXT = 0x2000; // NodeFlagsAwaitContext
    DISALLOW_CONDITIONAL_TYPES_CONTEXT = 0x4000; // NodeFlagsDisallowConditionalTypesContext
    THIS_NODE_HAS_ERROR = 0x8000; // NodeFlagsThisNodeHasError
    THIS_NODE_OR_ANY_SUB_NODES_HAS_ERROR = 0x20000; // NodeFlagsThisNodeOrAnySubNodesHasError
    HAS_ASYNC_FUNCTIONS = 0x40000; // NodeFlagsHasAsyncFunctions
    POSSIBLY_CONTAINS_DYNAMIC_IMPORT = 0x80000; // NodeFlagsPossiblyContainsDynamicImport
    POSSIBLY_CONTAINS_IMPORT_META = 0x100000; // NodeFlagsPossiblyContainsImportMeta
    HAS_JS_DOC = 0x200000; // NodeFlagsHasJSDoc
    JS_DOC = 0x400000; // NodeFlagsJSDoc
    AMBIENT = 0x800000; // NodeFlagsAmbient
    IN_WITH_STATEMENT = 0x1000000; // NodeFlagsInWithStatement
    JSON_FILE = 0x2000000; // NodeFlagsJsonFile
    POSSIBLY_CONTAINS_DEPRECATED_TAG = 0x4000000; // NodeFlagsPossiblyContainsDeprecatedTag
    UNREACHABLE = 0x8000000; // NodeFlagsUnreachable
    BLOCK_SCOPED = 7; // NodeFlagsBlockScoped
    CONSTANT = 6; // NodeFlagsConstant
    AWAIT_USING = 6; // NodeFlagsAwaitUsing
    REACHABILITY_CHECK_FLAGS = 0x300; // NodeFlagsReachabilityCheckFlags
    REACHABILITY_AND_EMIT_FLAGS = 0x40300; // NodeFlagsReachabilityAndEmitFlags
    CONTEXT_FLAGS = 0x1817c00; // NodeFlagsContextFlags
    TYPE_EXCLUDES_FLAGS = 0x2800; // NodeFlagsTypeExcludesFlags
    PERMANENTLY_SET_INCREMENTAL_FLAGS = 0x180000; // NodeFlagsPermanentlySetIncrementalFlags
    IDENTIFIER_HAS_EXTENDED_UNICODE_ESCAPE = 0x80; // NodeFlagsIdentifierHasExtendedUnicodeEscape
    IDENTIFIER_IS_IN_JS_DOC_NAMESPACE = 0x40000; // NodeFlagsIdentifierIsInJSDocNamespace
    NESTED_NAMESPACE = 0x20; // NodeFlagsNestedNamespace
});

flag_set!(SubtreeFacts, u32 {
    SUBTREE_CONTAINS_TYPE_SCRIPT = 1; // SubtreeContainsTypeScript
    SUBTREE_CONTAINS_USING = 8; // SubtreeContainsUsing
    SUBTREE_CONTAINS_CLASS_STATIC_BLOCKS = 0x10; // SubtreeContainsClassStaticBlocks
    SUBTREE_CONTAINS_ES_CLASS_FIELDS = 0x20; // SubtreeContainsESClassFields
    SUBTREE_CONTAINS_LOGICAL_ASSIGNMENTS = 0x40; // SubtreeContainsLogicalAssignments
    SUBTREE_CONTAINS_NULLISH_COALESCING = 0x80; // SubtreeContainsNullishCoalescing
    SUBTREE_CONTAINS_OPTIONAL_CHAINING = 0x100; // SubtreeContainsOptionalChaining
    SUBTREE_CONTAINS_MISSING_CATCH_CLAUSE_VARIABLE = 0x200; // SubtreeContainsMissingCatchClauseVariable
    SUBTREE_CONTAINS_ES_OBJECT_REST_OR_SPREAD = 0x400; // SubtreeContainsESObjectRestOrSpread
    SUBTREE_CONTAINS_FOR_AWAIT_OR_ASYNC_GENERATOR = 0x800; // SubtreeContainsForAwaitOrAsyncGenerator
    SUBTREE_CONTAINS_ANY_AWAIT = 0x1000; // SubtreeContainsAnyAwait
    SUBTREE_CONTAINS_EXPONENTIATION_OPERATOR = 0x2000; // SubtreeContainsExponentiationOperator
    SUBTREE_CONTAINS_LEXICAL_THIS = 0x4000; // SubtreeContainsLexicalThis
    SUBTREE_CONTAINS_LEXICAL_SUPER = 0x8000; // SubtreeContainsLexicalSuper
    SUBTREE_CONTAINS_REST_OR_SPREAD = 0x10000; // SubtreeContainsRestOrSpread
    SUBTREE_CONTAINS_OBJECT_REST_OR_SPREAD = 0x20000; // SubtreeContainsObjectRestOrSpread
    SUBTREE_CONTAINS_AWAIT = 0x40000; // SubtreeContainsAwait
    SUBTREE_CONTAINS_DYNAMIC_IMPORT = 0x80000; // SubtreeContainsDynamicImport
    SUBTREE_CONTAINS_CLASS_FIELDS = 0x100000; // SubtreeContainsClassFields
    SUBTREE_CONTAINS_IDENTIFIER = 0x400000; // SubtreeContainsIdentifier
    SUBTREE_CONTAINS_PRIVATE_IDENTIFIER_IN_EXPRESSION = 0x800000; // SubtreeContainsPrivateIdentifierInExpression
    SUBTREE_CONTAINS_INVALID_TEMPLATE_ESCAPE = 0x1000000; // SubtreeContainsInvalidTemplateEscape
    COMPUTED = 0x2000000; // SubtreeFactsComputed
    NONE = 0; // SubtreeFactsNone
});

flag_set!(SymbolFlags, u32 {
    NONE = 0; // SymbolFlagsNone
    FUNCTION_SCOPED_VARIABLE = 1; // SymbolFlagsFunctionScopedVariable
    BLOCK_SCOPED_VARIABLE = 2; // SymbolFlagsBlockScopedVariable
    PROPERTY = 4; // SymbolFlagsProperty
    ENUM_MEMBER = 8; // SymbolFlagsEnumMember
    FUNCTION = 0x10; // SymbolFlagsFunction
    CLASS = 0x20; // SymbolFlagsClass
    INTERFACE = 0x40; // SymbolFlagsInterface
    CONST_ENUM = 0x80; // SymbolFlagsConstEnum
    REGULAR_ENUM = 0x100; // SymbolFlagsRegularEnum
    VALUE_MODULE = 0x200; // SymbolFlagsValueModule
    NAMESPACE_MODULE = 0x400; // SymbolFlagsNamespaceModule
    TYPE_LITERAL = 0x800; // SymbolFlagsTypeLiteral
    OBJECT_LITERAL = 0x1000; // SymbolFlagsObjectLiteral
    METHOD = 0x2000; // SymbolFlagsMethod
    CONSTRUCTOR = 0x4000; // SymbolFlagsConstructor
    GET_ACCESSOR = 0x8000; // SymbolFlagsGetAccessor
    SET_ACCESSOR = 0x10000; // SymbolFlagsSetAccessor
    SIGNATURE = 0x20000; // SymbolFlagsSignature
    TYPE_PARAMETER = 0x40000; // SymbolFlagsTypeParameter
    TYPE_ALIAS = 0x80000; // SymbolFlagsTypeAlias
    EXPORT_VALUE = 0x100000; // SymbolFlagsExportValue
    ALIAS = 0x200000; // SymbolFlagsAlias
    PROTOTYPE = 0x400000; // SymbolFlagsPrototype
    EXPORT_STAR = 0x800000; // SymbolFlagsExportStar
    OPTIONAL = 0x1000000; // SymbolFlagsOptional
    TRANSIENT = 0x2000000; // SymbolFlagsTransient
    ASSIGNMENT = 0x4000000; // SymbolFlagsAssignment
    CONST_ENUM_ONLY_MODULE = 0x10000000; // SymbolFlagsConstEnumOnlyModule
    GLOBAL_LOOKUP = 0x40000000; // SymbolFlagsGlobalLookup
    ALL = 0x3fffffff; // SymbolFlagsAll
    ENUM = 0x180; // SymbolFlagsEnum
    VARIABLE = 3; // SymbolFlagsVariable
    VALUE = 0x1b3bf; // SymbolFlagsValue
    TYPE = 0xc09e8; // SymbolFlagsType
    NAMESPACE = 0x780; // SymbolFlagsNamespace
    MODULE = 0x600; // SymbolFlagsModule
    ACCESSOR = 0x18000; // SymbolFlagsAccessor
    FUNCTION_SCOPED_VARIABLE_EXCLUDES = 0x1b3be; // SymbolFlagsFunctionScopedVariableExcludes
    BLOCK_SCOPED_VARIABLE_EXCLUDES = 0x1b3bf; // SymbolFlagsBlockScopedVariableExcludes
    PARAMETER_EXCLUDES = 0x1b3bf; // SymbolFlagsParameterExcludes
    PROPERTY_EXCLUDES = 0x33bb; // SymbolFlagsPropertyExcludes
    ENUM_MEMBER_EXCLUDES = 0xdbbff; // SymbolFlagsEnumMemberExcludes
    FUNCTION_EXCLUDES = 0x1b18f; // SymbolFlagsFunctionExcludes
    CLASS_EXCLUDES = 0xdb9af; // SymbolFlagsClassExcludes
    INTERFACE_EXCLUDES = 0xc0988; // SymbolFlagsInterfaceExcludes
    REGULAR_ENUM_EXCLUDES = 0xdb8ff; // SymbolFlagsRegularEnumExcludes
    CONST_ENUM_EXCLUDES = 0xdbb7f; // SymbolFlagsConstEnumExcludes
    VALUE_MODULE_EXCLUDES = 0x1b08f; // SymbolFlagsValueModuleExcludes
    NAMESPACE_MODULE_EXCLUDES = 0; // SymbolFlagsNamespaceModuleExcludes
    METHOD_EXCLUDES = 0x193bf; // SymbolFlagsMethodExcludes
    GET_ACCESSOR_EXCLUDES = 0xb3bb; // SymbolFlagsGetAccessorExcludes
    SET_ACCESSOR_EXCLUDES = 0x133bb; // SymbolFlagsSetAccessorExcludes
    ACCESSOR_EXCLUDES = 0x1b3bb; // SymbolFlagsAccessorExcludes
    TYPE_PARAMETER_EXCLUDES = 0x809e8; // SymbolFlagsTypeParameterExcludes
    TYPE_ALIAS_EXCLUDES = 0xc09e8; // SymbolFlagsTypeAliasExcludes
    ALIAS_EXCLUDES = 0x200000; // SymbolFlagsAliasExcludes
    MODULE_MEMBER = 0x2807f3; // SymbolFlagsModuleMember
    EXPORT_HAS_LOCAL = 0x3b0; // SymbolFlagsExportHasLocal
    BLOCK_SCOPED = 0x1a2; // SymbolFlagsBlockScoped
    PROPERTY_OR_ACCESSOR = 0x18004; // SymbolFlagsPropertyOrAccessor
    CLASS_MEMBER = 0x1a004; // SymbolFlagsClassMember
    EXPORT_SUPPORTS_DEFAULT_MODIFIER = 0x70; // SymbolFlagsExportSupportsDefaultModifier
    EXPORT_DOES_NOT_SUPPORT_DEFAULT_MODIFIER = 0xffffff8f; // SymbolFlagsExportDoesNotSupportDefaultModifier
    LATE_BINDING_CONTAINER = 0x1870; // SymbolFlagsLateBindingContainer
});

flag_set!(TokenFlags, i32 {
    NONE = 0; // TokenFlagsNone
    PRECEDING_LINE_BREAK = 1; // TokenFlagsPrecedingLineBreak
    PRECEDING_JS_DOC_COMMENT = 2; // TokenFlagsPrecedingJSDocComment
    UNTERMINATED = 4; // TokenFlagsUnterminated
    EXTENDED_UNICODE_ESCAPE = 8; // TokenFlagsExtendedUnicodeEscape
    SCIENTIFIC = 16; // TokenFlagsScientific
    OCTAL = 32; // TokenFlagsOctal
    HEX_SPECIFIER = 64; // TokenFlagsHexSpecifier
    BINARY_SPECIFIER = 128; // TokenFlagsBinarySpecifier
    OCTAL_SPECIFIER = 256; // TokenFlagsOctalSpecifier
    CONTAINS_SEPARATOR = 512; // TokenFlagsContainsSeparator
    UNICODE_ESCAPE = 1024; // TokenFlagsUnicodeEscape
    CONTAINS_INVALID_ESCAPE = 2048; // TokenFlagsContainsInvalidEscape
    HEX_ESCAPE = 4096; // TokenFlagsHexEscape
    CONTAINS_LEADING_ZERO = 8192; // TokenFlagsContainsLeadingZero
    CONTAINS_INVALID_SEPARATOR = 16384; // TokenFlagsContainsInvalidSeparator
    PRECEDING_JS_DOC_LEADING_ASTERISKS = 32768; // TokenFlagsPrecedingJSDocLeadingAsterisks
    SINGLE_QUOTE = 65536; // TokenFlagsSingleQuote
    PRECEDING_JS_DOC_WITH_DEPRECATED = 131072; // TokenFlagsPrecedingJSDocWithDeprecated
    PRECEDING_JS_DOC_WITH_SEE_OR_LINK = 262144; // TokenFlagsPrecedingJSDocWithSeeOrLink
    BINARY_OR_OCTAL_SPECIFIER = 384; // TokenFlagsBinaryOrOctalSpecifier
    WITH_SPECIFIER = 448; // TokenFlagsWithSpecifier
    STRING_LITERAL_FLAGS = 72716; // TokenFlagsStringLiteralFlags
    NUMERIC_LITERAL_FLAGS = 25584; // TokenFlagsNumericLiteralFlags
    TEMPLATE_LITERAL_LIKE_FLAGS = 7180; // TokenFlagsTemplateLiteralLikeFlags
    REGULAR_EXPRESSION_LITERAL_FLAGS = 4; // TokenFlagsRegularExpressionLiteralFlags
    IS_INVALID = 26656; // TokenFlagsIsInvalid
});

flag_set!(OuterExpressionKinds, u16 {
    OEK_PARENTHESES = 1; // OEKParentheses
    OEK_TYPE_ASSERTIONS = 2; // OEKTypeAssertions
    OEK_NON_NULL_ASSERTIONS = 4; // OEKNonNullAssertions
    OEK_PARTIALLY_EMITTED_EXPRESSIONS = 8; // OEKPartiallyEmittedExpressions
    OEK_EXPRESSIONS_WITH_TYPE_ARGUMENTS = 0x10; // OEKExpressionsWithTypeArguments
    OEK_SATISFIES = 0x20; // OEKSatisfies
    OEK_ASSIGNMENTS = 0x80; // OEKAssignments
    OEK_COMMA = 0x100; // OEKComma
});

int_enum!(FindAncestorResult, i32 {
    FIND_ANCESTOR_FALSE = 0; // FindAncestorFalse
    FIND_ANCESTOR_TRUE = 1; // FindAncestorTrue
    FIND_ANCESTOR_QUIT = 2; // FindAncestorQuit
});

int_enum!(JSDeclarationKind, i64 {
    NONE = 0; // JSDeclarationKindNone
    PROPERTY = 4; // JSDeclarationKindProperty
});

flag_set!(SemanticMeaning, i32 {
    NONE = 0; // SemanticMeaningNone
    VALUE = 1; // SemanticMeaningValue
    TYPE = 2; // SemanticMeaningType
    NAMESPACE = 4; // SemanticMeaningNamespace
    ALL = 7; // SemanticMeaningAll
});

int_enum!(ModuleInstanceState, i32 {
    UNKNOWN = 0; // ModuleInstanceStateUnknown
    NON_INSTANTIATED = 1; // ModuleInstanceStateNonInstantiated
    INSTANTIATED = 2; // ModuleInstanceStateInstantiated
    CONST_ENUM_ONLY = 3; // ModuleInstanceStateConstEnumOnly
});

int_enum!(AccessKind, i32 {
    READ = 0; // AccessKindRead
    WRITE = 1; // AccessKindWrite
    READ_WRITE = 2; // AccessKindReadWrite
});

int_enum!(CommentDirectiveKind, i32 {
    UNKNOWN = 0; // CommentDirectiveKindUnknown
    EXPECT_ERROR = 1; // CommentDirectiveKindExpectError
    IGNORE = 2; // CommentDirectiveKindIgnore
});

int_enum!(OperatorPrecedence, i64 {
    COMMA = 0; // OperatorPrecedenceComma
    SPREAD = 1; // OperatorPrecedenceSpread
    YIELD = 2; // OperatorPrecedenceYield
    ASSIGNMENT = 3; // OperatorPrecedenceAssignment
    CONDITIONAL = 4; // OperatorPrecedenceConditional
    LOGICAL_OR = 5; // OperatorPrecedenceLogicalOR
    LOGICAL_AND = 6; // OperatorPrecedenceLogicalAND
    BITWISE_OR = 7; // OperatorPrecedenceBitwiseOR
    BITWISE_XOR = 8; // OperatorPrecedenceBitwiseXOR
    BITWISE_AND = 9; // OperatorPrecedenceBitwiseAND
    EQUALITY = 10; // OperatorPrecedenceEquality
    RELATIONAL = 11; // OperatorPrecedenceRelational
    SHIFT = 12; // OperatorPrecedenceShift
    ADDITIVE = 13; // OperatorPrecedenceAdditive
    MULTIPLICATIVE = 14; // OperatorPrecedenceMultiplicative
    EXPONENTIATION = 15; // OperatorPrecedenceExponentiation
    UNARY = 16; // OperatorPrecedenceUnary
    UPDATE = 17; // OperatorPrecedenceUpdate
    LEFT_HAND_SIDE = 18; // OperatorPrecedenceLeftHandSide
    OPTIONAL_CHAIN = 19; // OperatorPrecedenceOptionalChain
    MEMBER = 20; // OperatorPrecedenceMember
    PRIMARY = 21; // OperatorPrecedencePrimary
    PARENTHESES = 22; // OperatorPrecedenceParentheses
    LOWEST = 0; // OperatorPrecedenceLowest
    HIGHEST = 22; // OperatorPrecedenceHighest
    DISALLOW_COMMA = 2; // OperatorPrecedenceDisallowComma
    COALESCE = 5; // OperatorPrecedenceCoalesce
    INVALID = -1; // OperatorPrecedenceInvalid
});

flag_set!(OperatorPrecedenceFlags, i64 {
    NONE = 0; // OperatorPrecedenceFlagsNone
    NEW_WITHOUT_ARGUMENTS = 1; // OperatorPrecedenceFlagsNewWithoutArguments
    OPTIONAL_CHAIN = 2; // OperatorPrecedenceFlagsOptionalChain
});

int_enum!(TypePrecedence, i32 {
    CONDITIONAL = 0; // TypePrecedenceConditional
    JS_DOC = 1; // TypePrecedenceJSDoc
    FUNCTION = 2; // TypePrecedenceFunction
    UNION = 3; // TypePrecedenceUnion
    INTERSECTION = 4; // TypePrecedenceIntersection
    TYPE_OPERATOR = 5; // TypePrecedenceTypeOperator
    POSTFIX = 6; // TypePrecedencePostfix
    NON_ARRAY = 7; // TypePrecedenceNonArray
    LOWEST = 0; // TypePrecedenceLowest
    HIGHEST = 7; // TypePrecedenceHighest
});

flag_set!(ParseFlags, u32 {
    NONE = 0; // ParseFlagsNone
    YIELD = 1; // ParseFlagsYield
    AWAIT = 2; // ParseFlagsAwait
    TYPE = 4; // ParseFlagsType
    IGNORE_MISSING_OPEN_BRACE = 0x10; // ParseFlagsIgnoreMissingOpenBrace
    JS_DOC = 0x20; // ParseFlagsJSDoc
});
