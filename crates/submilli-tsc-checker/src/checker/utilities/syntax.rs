//! Syntax helpers that only the checker uses.
//!
//! PORT: Several Go `checker` package functions have the same
//! snake name as an exported `ast` function
//! (`ast.IsBinaryOperator`, `ast.IsEmptyObjectLiteral`,
//! `ast.EntityNameToString`, ...). Both modules are glob-exported through the
//! prelude, so a second `pub fn` with the same name would make every use
//! ambiguous. Those checker functions get a `checker_` prefix.

use crate::jsnum::PseudoBigInt;
use crate::prelude::*;
use std::cell::Cell;

// Go: checker/utilities.go:22 NewDiagnosticForNode
pub fn new_diagnostic_for_node(
    ast: &Ast,
    node: Node,
    message: &'static crate::diagnostics::Message,
    args: Vec<String>,
) -> Diagnostic {
    let mut file = Node::NIL;
    let mut loc = TextRange::new(0, 0);
    if node.is_some() {
        file = get_source_file_of_node(ast, node);
        loc = get_error_range_for_node(ast, file, node);
    }
    new_diagnostic(file, loc, message, args)
}

// Go: checker/utilities.go:32 NewDiagnosticChainForNode
pub fn new_diagnostic_chain_for_node(
    ast: &Ast,
    chain: Option<Diagnostic>,
    node: Node,
    message: &'static crate::diagnostics::Message,
    args: Vec<String>,
) -> Diagnostic {
    if chain.is_some() {
        return new_diagnostic_chain(chain, message, args);
    }
    new_diagnostic_for_node(ast, node, message, args)
}

// Go: checker/utilities.go:39 findInMap
// PORT: Go returns the zero value of V when nothing matches; here `V::default()`.
pub fn find_in_map<K, V: Default + Clone>(
    m: &FxHashMap<K, V>,
    mut predicate: impl FnMut(&V) -> bool,
) -> V {
    for value in m.values() {
        if predicate(value) {
            return value.clone();
        }
    }
    V::default()
}

// Go: checker/utilities.go:48 tokenIsIdentifierOrKeyword
pub fn token_is_identifier_or_keyword(token: SyntaxKind) -> bool {
    (token as u16) >= (SyntaxKind::Identifier as u16)
}

// Go: checker/utilities.go:56 hasOverrideModifier
pub fn has_override_modifier(ast: &Ast, node: Node) -> bool {
    has_syntactic_modifier(ast, node, ModifierFlags::OVERRIDE)
}

// Go: checker/utilities.go:60 hasAsyncModifier
pub fn has_async_modifier(ast: &Ast, node: Node) -> bool {
    has_syntactic_modifier(ast, node, ModifierFlags::ASYNC)
}

// Go: checker/utilities.go:64 getSelectedModifierFlags
pub fn get_selected_modifier_flags(ast: &Ast, node: Node, flags: ModifierFlags) -> ModifierFlags {
    node.modifier_flags(ast) & flags
}

// Go: checker/utilities.go:68 hasReadonlyModifier
pub fn has_readonly_modifier(ast: &Ast, node: Node) -> bool {
    has_modifier(ast, node, ModifierFlags::READONLY)
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:72 isStaticPrivateIdentifierProperty
    pub fn is_static_private_identifier_property(&self, s: SymbolId) -> bool {
        let sym = self.sym(s);
        // PERF: the binder names the symbol of a private-identifier class
        // element `INTERNAL_SYMBOL_NAME_PREFIX` + "#..." (or
        // `INTERNAL_SYMBOL_NAME_MISSING` outside a class, or "default" when
        // the element has a `default` modifier, see `declare_symbol`).
        // Checker copies (instantiated, transient, merged, union and spread
        // properties) keep the name of a symbol that has that value
        // declaration. Any other name gives false without a declaration load.
        // PERF: effect P7-2. Both tests read only the name id: the id holds
        // the internal bit, and "default" has a fixed id.
        if !sym.name.is_internal() && !sym.name.is_default_symbol_name() {
            return false;
        }
        let value_declaration = sym.value_declaration;
        value_declaration.is_some()
            && is_private_identifier_class_element_declaration(self.ast, value_declaration)
            && is_static(self.ast, value_declaration)
    }
}

// Go: checker/utilities.go:76 isEmptyObjectLiteral
// PORT: renamed; `is_empty_object_literal` is `ast.IsEmptyObjectLiteral` (same body).
pub fn checker_is_empty_object_literal(ast: &Ast, expression: Node) -> bool {
    is_object_literal_expression(ast, expression) && expression.properties(ast).len() == 0
}

// PORT: Go `type AssignmentKind int32` with its consts is `flags::AssignmentKind`
// (`AssignmentKind::NONE`, `DEFINITE`, `COMPOUND`). Go `AssignmentTarget` is a
// `*ast.Node` alias, so it is `Node`.

// Go: checker/utilities.go:90 getAssignmentTargetKind
// PERF: deferbody1. Inline with the first step of `get_assignment_target`:
// most calls end there with no target, with no call. The kind of a target
// is read out of line.
#[inline(always)]
pub fn get_assignment_target_kind(ast: &Ast, node: Node) -> AssignmentKind {
    let target = get_assignment_target(ast, node);
    if target.is_nil() {
        return AssignmentKind::NONE;
    }
    assignment_kind_of_target(ast, target)
}

/// `getAssignmentTargetKind` of a non-nil assignment target.
#[inline(never)]
fn assignment_kind_of_target(ast: &Ast, target: Node) -> AssignmentKind {
    match target.kind(ast) {
        SyntaxKind::BinaryExpression => {
            let binary_operator = target.operator_token(ast).kind(ast);
            if binary_operator == SyntaxKind::EqualsToken
                || is_logical_or_coalescing_assignment_operator(binary_operator)
            {
                return AssignmentKind::DEFINITE;
            }
            return AssignmentKind::COMPOUND;
        }
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
            return AssignmentKind::COMPOUND;
        }
        SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement => {
            return AssignmentKind::DEFINITE;
        }
        _ => {}
    }
    panic!("Unhandled case in getAssignmentTargetKind")
}

// Go: checker/utilities.go:110 isDeleteTarget
pub fn is_delete_target(ast: &Ast, node: Node) -> bool {
    if !is_access_expression(ast, node) {
        return false;
    }
    let node = walk_up_parenthesized_expressions(ast, node.parent(ast));
    node.is_some() && node.kind(ast) == SyntaxKind::DeleteExpression
}

// Go: checker/utilities.go:118 isInCompoundLikeAssignment
pub fn is_in_compound_like_assignment(ast: &Ast, node: Node) -> bool {
    let target = get_assignment_target(ast, node);
    target.is_some()
        && is_assignment_expression(ast, target, true /*excludeCompoundAssignment*/)
        && is_compound_like_assignment(ast, target)
}

// Go: checker/utilities.go:123 isCompoundLikeAssignment
pub fn is_compound_like_assignment(ast: &Ast, assignment: Node) -> bool {
    let right = skip_parentheses(ast, assignment.right(ast));
    right.kind(ast) == SyntaxKind::BinaryExpression
        && checker_is_shift_operator_or_higher(right.operator_token(ast).kind(ast))
}

// Go: checker/utilities.go:128 isConstTypeReference
// PORT: renamed; `is_const_type_reference` is `ast.IsConstTypeReference` (same body).
pub fn checker_is_const_type_reference(ast: &Ast, node: Node) -> bool {
    is_type_reference_node(ast, node)
        && node.type_arguments(ast).len() == 0
        && is_identifier(ast, node.type_name(ast))
        && node.type_name(ast).text(ast) == "const"
}

// Go: checker/utilities.go:134 isConstTypeReferenceName
// isConstTypeReferenceName reports whether node is the `const` type name of a `const`
// assertion (`x as const` / `<const>x`), which must not be resolved as a real name.
pub fn is_const_type_reference_name(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && is_identifier(ast, node)
        && node.parent(ast).is_some()
        && is_const_type_reference(ast, node.parent(ast))
        && node.parent(ast).parent(ast).is_some()
        && is_assertion_expression(ast, node.parent(ast).parent(ast))
}

// Go: checker/utilities.go:144 isExportAssignmentExpressionName
// isExportAssignmentExpressionName reports whether node is (the root entity name of) the
// expression of an `export =` / `export default` assignment. Referencing a namespace or
// type-only name there is legal, and checkExportAssignment decides whether it is an error,
// so checkIdentifier must not report a value-usage error for it.
pub fn is_export_assignment_expression_name(ast: &Ast, node: Node) -> bool {
    if node.is_nil() {
        return false;
    }
    let mut current = node;
    while current.parent(ast).is_some()
        && is_property_access_or_qualified_name(ast, current.parent(ast))
    {
        current = current.parent(ast);
    }
    current.parent(ast).is_some()
        && is_export_assignment(ast, current.parent(ast))
        && current.parent(ast).expression(ast) == current
}

// Go: checker/utilities.go:155 GetSingleVariableOfVariableStatement
pub fn get_single_variable_of_variable_statement(ast: &Ast, node: Node) -> Node {
    if !is_variable_statement(ast, node) {
        return Node::NIL;
    }
    let declarations = node.declaration_list(ast).declarations(ast).nodes(ast);
    if declarations.is_empty() {
        return Node::NIL;
    }
    declarations.get(0)
}

// Go: checker/utilities.go:162 isTypeReferenceIdentifier
pub fn is_type_reference_identifier(ast: &Ast, mut node: Node) -> bool {
    while node.parent(ast).kind(ast) == SyntaxKind::QualifiedName {
        node = node.parent(ast);
    }
    is_type_reference_node(ast, node.parent(ast))
}

// Go: checker/utilities.go:169 IsInTypeQuery
pub fn is_in_type_query(ast: &Ast, node: Node) -> bool {
    // TypeScript 1.0 spec (April 2014): 3.6.3
    // A type query consists of the keyword typeof followed by an expression.
    // The expression is restricted to a single identifier or a sequence of identifiers separated by periods
    find_ancestor_or_quit(ast, node, |n: Node| match n.kind(ast) {
        SyntaxKind::TypeQuery => FindAncestorResult::FIND_ANCESTOR_TRUE,
        SyntaxKind::Identifier | SyntaxKind::QualifiedName => {
            FindAncestorResult::FIND_ANCESTOR_FALSE
        }
        _ => FindAncestorResult::FIND_ANCESTOR_QUIT,
    })
    .is_some()
}

// Go: checker/utilities.go:184 canHaveLocals
pub fn can_have_locals(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ArrowFunction
            | SyntaxKind::Block
            | SyntaxKind::CallSignature
            | SyntaxKind::CaseBlock
            | SyntaxKind::CatchClause
            | SyntaxKind::ClassStaticBlockDeclaration
            | SyntaxKind::ConditionalType
            | SyntaxKind::Constructor
            | SyntaxKind::ConstructorType
            | SyntaxKind::ConstructSignature
            | SyntaxKind::ForStatement
            | SyntaxKind::ForInStatement
            | SyntaxKind::ForOfStatement
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::FunctionType
            | SyntaxKind::GetAccessor
            | SyntaxKind::IndexSignature
            | SyntaxKind::JsDocSignature
            | SyntaxKind::MappedType
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::SetAccessor
            | SyntaxKind::SourceFile
            | SyntaxKind::TypeAliasDeclaration
    )
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:198 isShorthandAmbientModuleSymbol
    pub fn is_shorthand_ambient_module_symbol(&self, module_symbol: SymbolId) -> bool {
        is_shorthand_ambient_module(self.ast, self.sym(module_symbol).value_declaration)
    }
}

// Go: checker/utilities.go:202 isShorthandAmbientModule
pub fn is_shorthand_ambient_module(ast: &Ast, node: Node) -> bool {
    // The only kind of module that can be missing a body is a shorthand ambient module.
    node.is_some() && node.kind(ast) == SyntaxKind::ModuleDeclaration && node.body(ast).is_nil()
}

// Go: checker/utilities.go:207 getAliasDeclarationFromName
pub fn get_alias_declaration_from_name(ast: &Ast, node: Node) -> Node {
    match node.parent(ast).kind(ast) {
        SyntaxKind::ImportClause
        | SyntaxKind::ImportSpecifier
        | SyntaxKind::NamespaceImport
        | SyntaxKind::ExportSpecifier
        | SyntaxKind::ExportAssignment
        | SyntaxKind::ImportEqualsDeclaration
        | SyntaxKind::NamespaceExport => node.parent(ast),
        SyntaxKind::QualifiedName => get_alias_declaration_from_name(ast, node.parent(ast)),
        _ => Node::NIL,
    }
}

// Go: checker/utilities.go:218 entityNameToString
// PORT: renamed; `entity_name_to_string` is `ast.EntityNameToString(name, getTextOfNode)`.
pub fn checker_entity_name_to_string(ast: &Ast, name: Node) -> String {
    entity_name_to_string(ast, name, Some(&|n| get_text_of_node(ast, n)))
}

// Go: checker/utilities.go:222 getContainingQualifiedNameNode
pub fn get_containing_qualified_name_node(ast: &Ast, mut node: Node) -> Node {
    while is_qualified_name(ast, node.parent(ast)) {
        node = node.parent(ast);
    }
    node
}

// Go: checker/utilities.go:229 isSideEffectImport
pub fn is_side_effect_import(ast: &Ast, node: Node) -> bool {
    let ancestor = find_ancestor(ast, node, |n| is_import_declaration(ast, n));
    ancestor.is_some() && ancestor.import_clause(ast).is_nil()
}

// Go: checker/utilities.go:241 isRightSideOfAccessExpression
pub fn is_right_side_of_access_expression(ast: &Ast, node: Node) -> bool {
    node.parent(ast).is_some()
        && (is_property_access_expression(ast, node.parent(ast))
            && node.parent(ast).name(ast) == node
            || is_element_access_expression(ast, node.parent(ast))
                && node.parent(ast).argument_expression(ast) == node)
}

// Go: checker/utilities.go:246 isTopLevelInExternalModuleAugmentation
pub fn is_top_level_in_external_module_augmentation(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && node.parent(ast).is_some()
        && is_module_block(ast, node.parent(ast))
        && is_external_module_augmentation(ast, node.parent(ast).parent(ast))
}

// Go: checker/utilities.go:250 isSyntacticDefault
pub fn is_syntactic_default(ast: &Ast, node: Node) -> bool {
    (is_export_assignment(ast, node) && !node.is_export_equals(ast))
        || has_syntactic_modifier(ast, node, ModifierFlags::DEFAULT)
        || is_export_specifier(ast, node)
        || is_namespace_export(ast, node)
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:257 hasExportAssignmentSymbol
    pub fn has_export_assignment_symbol(&self, module_symbol: SymbolId) -> bool {
        self.symbols
            .get(self.sym(module_symbol).exports, &Name::EXPORT_EQUALS)
            .is_some()
    }
}

// Go: checker/utilities.go:261 isTypeAlias
pub fn is_type_alias(ast: &Ast, node: Node) -> bool {
    is_type_alias_declaration(ast, node)
}

// Go: checker/utilities.go:265 hasOnlyExpressionInitializer
pub fn has_only_expression_initializer(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::BindingElement
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::EnumMember
    )
}

// Go: checker/utilities.go:273 hasDotDotDotToken
pub fn has_dot_dot_dot_token(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::Parameter => node.dot_dot_dot_token(ast).is_some(),
        SyntaxKind::BindingElement => node.dot_dot_dot_token(ast).is_some(),
        SyntaxKind::NamedTupleMember => node.dot_dot_dot_token(ast).is_some(),
        _ => false,
    }
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:287 IsTypeAny
    pub fn is_type_any(&self, t: TypeId) -> bool {
        t.is_some() && self.ty(t).flags.intersects(TypeFlags::ANY)
    }
}

// Go: checker/utilities.go:291 isJSDocOptionalParameter
pub fn is_js_doc_optional_parameter(node: Node) -> bool {
    false // !!!
}

// Go: checker/utilities.go:295 isExclamationToken
pub fn is_exclamation_token(ast: &Ast, node: Node) -> bool {
    node.is_some() && node.kind(ast) == SyntaxKind::ExclamationToken
}

// Go: checker/utilities.go:299 isOptionalDeclaration
pub fn is_optional_declaration(ast: &Ast, declaration: Node) -> bool {
    has_question_token(ast, declaration)
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:303 isOptionalParameter
    pub fn is_optional_parameter(&mut self, node: Node) -> bool {
        // !!! TODO: JSDoc support
        if is_parameter_declaration(self.ast, node) && node.question_token(self.ast).is_some() {
            return true;
        }
        if !is_parameter_declaration(self.ast, node) {
            return false;
        }
        if node.initializer(self.ast).is_some() {
            let signature = self.get_signature_from_declaration(node.parent(self.ast));
            let parameter_index = find_parameter_index(self.ast, node);
            debug_assert!(parameter_index >= 0);
            // Only consider syntactic or instantiated parameters as optional, not `void` parameters as this function is used
            // in grammar checks and checking for `void` too early results in parameter types widening too early
            // and causes some noImplicitAny errors to be lost.
            return parameter_index
                >= self.get_min_argument_count_ex(
                    signature,
                    MinArgumentCountFlags::VOID_IS_NON_OPTIONAL,
                );
        }
        let iife = get_immediately_invoked_function_expression(self.ast, node.parent(self.ast));
        if iife.is_some() {
            let parameter_index = find_parameter_index(self.ast, node);
            return node.type_(self.ast).is_nil()
                && node.dot_dot_dot_token(self.ast).is_nil()
                && parameter_index >= self.get_effective_call_arguments(iife).len() as i32;
        }
        false
    }
}

// PORT: Go `core.FindIndex(node.Parent.Parameters(), func(p) bool { return p == node })`
// used twice in isOptionalParameter. Returns -1 when not found, like Go.
fn find_parameter_index(ast: &Ast, node: Node) -> i32 {
    let parameters = node.parent(ast).parameters(ast);
    for i in 0..parameters.len() {
        if parameters.get(i) == node {
            return i as i32;
        }
    }
    -1
}

// Go: checker/utilities.go:330 isEmptyArrayLiteral
// PORT: renamed; `is_empty_array_literal` is `ast.IsEmptyArrayLiteral` (same body).
pub fn checker_is_empty_array_literal(ast: &Ast, expression: Node) -> bool {
    is_array_literal_expression(ast, expression) && expression.elements(ast).len() == 0
}

// Go: checker/utilities.go:334 declarationBelongsToPrivateAmbientMember
// PORT: Go also has a `Checker` method with this name (checker.go:18465,
// ported in `checker/types/of_symbols.rs`); methods and free functions do not clash in Rust.
pub fn declaration_belongs_to_private_ambient_member(ast: &Ast, declaration: Node) -> bool {
    let root = get_root_declaration(ast, declaration);
    let mut member_declaration = root;
    if root.kind(ast) == SyntaxKind::Parameter {
        member_declaration = root.parent(ast);
    }
    is_private_within_ambient(ast, member_declaration)
}

// Go: checker/utilities.go:343 isPrivateWithinAmbient
pub fn is_private_within_ambient(ast: &Ast, node: Node) -> bool {
    (has_modifier(ast, node, ModifierFlags::PRIVATE)
        || is_private_identifier_class_element_declaration(ast, node))
        && !node.parser_flags(ast, NodeFlags::AMBIENT).is_empty()
}

// Go: checker/utilities.go:347 isTypeAssertion
// PORT: renamed; `is_type_assertion` is `ast.IsTypeAssertion`, which only
// checks for `KindTypeAssertionExpression`. This checker function differs:
// it skips parentheses and accepts any assertion expression.
pub fn checker_is_type_assertion(ast: &Ast, node: Node) -> bool {
    is_assertion_expression(ast, skip_parentheses(ast, node))
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:771 getDeclarationModifierFlagsFromSymbol
    pub fn get_declaration_modifier_flags_from_symbol(&self, s: SymbolId) -> ModifierFlags {
        self.get_declaration_modifier_flags_from_symbol_ex(s, false /*isWrite*/)
    }

    // Go: checker/utilities.go:775 getDeclarationModifierFlagsFromSymbolEx
    pub fn get_declaration_modifier_flags_from_symbol_ex(
        &self,
        s: SymbolId,
        is_write: bool,
    ) -> ModifierFlags {
        let sym = self.sym(s);
        if sym.check_flags.intersects(CheckFlags::SYNTHETIC) {
            let check_flags = sym.check_flags;
            let mut access_modifier = ModifierFlags::NONE;
            if !is_write && check_flags.intersects(CheckFlags::CONTAINS_PUBLIC)
                || is_write && check_flags.intersects(CheckFlags::CONTAINS_WRITE_PUBLIC)
            {
                access_modifier = ModifierFlags::PUBLIC;
            } else if !is_write && check_flags.intersects(CheckFlags::CONTAINS_PROTECTED)
                || is_write && check_flags.intersects(CheckFlags::CONTAINS_WRITE_PROTECTED)
            {
                access_modifier = ModifierFlags::PROTECTED;
            } else if !is_write && check_flags.intersects(CheckFlags::CONTAINS_PRIVATE)
                || is_write && check_flags.intersects(CheckFlags::CONTAINS_WRITE_PRIVATE)
            {
                access_modifier = ModifierFlags::PRIVATE;
            }
            if check_flags.intersects(CheckFlags::CONTAINS_STATIC) {
                return access_modifier | ModifierFlags::STATIC;
            }
            return access_modifier;
        }
        if sym.value_declaration.is_some() {
            let mut declaration = Node::NIL;
            if is_write {
                declaration = sym
                    .declarations
                    .iter()
                    .copied()
                    .find(|&d| is_set_accessor_declaration(self.ast, d))
                    .unwrap_or(Node::NIL);
            }
            if declaration.is_nil() && sym.flags.intersects(SymbolFlags::GET_ACCESSOR) {
                declaration = sym
                    .declarations
                    .iter()
                    .copied()
                    .find(|&d| is_get_accessor_declaration(self.ast, d))
                    .unwrap_or(Node::NIL);
            }
            if declaration.is_nil() {
                declaration = sym.value_declaration;
            }
            let flags = get_combined_modifier_flags(self.ast, declaration);
            if sym.parent.is_some() && self.sym(sym.parent).flags.intersects(SymbolFlags::CLASS) {
                return flags;
            }
            return flags.without(ModifierFlags::ACCESSIBILITY_MODIFIER);
        }
        if sym.flags.intersects(SymbolFlags::PROTOTYPE) {
            return ModifierFlags::PUBLIC | ModifierFlags::STATIC;
        }
        ModifierFlags::NONE
    }
}

// PORT: the operator predicates below are renamed with a `checker_` prefix.
// `ast/fields.rs` already exports `is_exponentiation_operator`, ...,
// `is_binary_operator` (Go `ast.IsXxxOperator`, generated from the same kind
// sets), so the unprefixed names would be ambiguous through the prelude.

// Go: checker/utilities.go:2002 quotedAndCommaSeparated
pub fn quoted_and_comma_separated(items: &[String]) -> String {
    items
        .iter()
        .map(|item| format!("'{item}'"))
        .collect::<Vec<_>>()
        .join(", ")
}

// Go: checker/utilities.go:814 isExponentiationOperator
pub fn checker_is_exponentiation_operator(kind: SyntaxKind) -> bool {
    kind == SyntaxKind::AsteriskAsteriskToken
}

// Go: checker/utilities.go:818 isMultiplicativeOperator
pub fn checker_is_multiplicative_operator(kind: SyntaxKind) -> bool {
    kind == SyntaxKind::AsteriskToken
        || kind == SyntaxKind::SlashToken
        || kind == SyntaxKind::PercentToken
}

// Go: checker/utilities.go:822 isMultiplicativeOperatorOrHigher
pub fn checker_is_multiplicative_operator_or_higher(kind: SyntaxKind) -> bool {
    checker_is_exponentiation_operator(kind) || checker_is_multiplicative_operator(kind)
}

// Go: checker/utilities.go:826 isAdditiveOperator
pub fn checker_is_additive_operator(kind: SyntaxKind) -> bool {
    kind == SyntaxKind::PlusToken || kind == SyntaxKind::MinusToken
}

// Go: checker/utilities.go:830 isAdditiveOperatorOrHigher
pub fn checker_is_additive_operator_or_higher(kind: SyntaxKind) -> bool {
    checker_is_additive_operator(kind) || checker_is_multiplicative_operator_or_higher(kind)
}

// Go: checker/utilities.go:834 isShiftOperator
pub fn checker_is_shift_operator(kind: SyntaxKind) -> bool {
    kind == SyntaxKind::LessThanLessThanToken
        || kind == SyntaxKind::GreaterThanGreaterThanToken
        || kind == SyntaxKind::GreaterThanGreaterThanGreaterThanToken
}

// Go: checker/utilities.go:839 isShiftOperatorOrHigher
pub fn checker_is_shift_operator_or_higher(kind: SyntaxKind) -> bool {
    checker_is_shift_operator(kind) || checker_is_additive_operator_or_higher(kind)
}

// Go: checker/utilities.go:843 isRelationalOperator
pub fn checker_is_relational_operator(kind: SyntaxKind) -> bool {
    kind == SyntaxKind::LessThanToken
        || kind == SyntaxKind::LessThanEqualsToken
        || kind == SyntaxKind::GreaterThanToken
        || kind == SyntaxKind::GreaterThanEqualsToken
        || kind == SyntaxKind::InstanceOfKeyword
        || kind == SyntaxKind::InKeyword
}

// Go: checker/utilities.go:848 isRelationalOperatorOrHigher
pub fn checker_is_relational_operator_or_higher(kind: SyntaxKind) -> bool {
    checker_is_relational_operator(kind) || checker_is_shift_operator_or_higher(kind)
}

// Go: checker/utilities.go:852 isEqualityOperator
pub fn checker_is_equality_operator(kind: SyntaxKind) -> bool {
    kind == SyntaxKind::EqualsEqualsToken
        || kind == SyntaxKind::EqualsEqualsEqualsToken
        || kind == SyntaxKind::ExclamationEqualsToken
        || kind == SyntaxKind::ExclamationEqualsEqualsToken
}

// Go: checker/utilities.go:857 isEqualityOperatorOrHigher
pub fn checker_is_equality_operator_or_higher(kind: SyntaxKind) -> bool {
    checker_is_equality_operator(kind) || checker_is_relational_operator_or_higher(kind)
}

// Go: checker/utilities.go:861 isBitwiseOperator
pub fn checker_is_bitwise_operator(kind: SyntaxKind) -> bool {
    kind == SyntaxKind::AmpersandToken
        || kind == SyntaxKind::BarToken
        || kind == SyntaxKind::CaretToken
}

// Go: checker/utilities.go:865 isBitwiseOperatorOrHigher
pub fn checker_is_bitwise_operator_or_higher(kind: SyntaxKind) -> bool {
    checker_is_bitwise_operator(kind) || checker_is_equality_operator_or_higher(kind)
}

// Go: checker/utilities.go:869 isLogicalOperatorOrHigher
pub fn checker_is_logical_operator_or_higher(kind: SyntaxKind) -> bool {
    is_logical_binary_operator(kind) || checker_is_bitwise_operator_or_higher(kind)
}

// Go: checker/utilities.go:873 isAssignmentOperatorOrHigher
pub fn checker_is_assignment_operator_or_higher(kind: SyntaxKind) -> bool {
    kind == SyntaxKind::QuestionQuestionToken
        || checker_is_logical_operator_or_higher(kind)
        || is_assignment_operator(kind)
}

// Go: checker/utilities.go:877 isBinaryOperator
pub fn checker_is_binary_operator(kind: SyntaxKind) -> bool {
    checker_is_assignment_operator_or_higher(kind) || kind == SyntaxKind::CommaToken
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:881 isObjectLiteralType
    pub fn is_object_literal_type(&self, t: TypeId) -> bool {
        self.ty(t)
            .object_flags
            .intersects(ObjectFlags::OBJECT_LITERAL)
    }
}

// Go: checker/utilities.go:885 isDeclarationReadonly
pub fn is_declaration_readonly(ast: &Ast, declaration: Node) -> bool {
    get_combined_modifier_flags(ast, declaration).intersects(ModifierFlags::READONLY)
        && !is_parameter_property_declaration(ast, declaration, declaration.parent(ast))
}

// Go: checker/utilities.go:987 getContainingFunctionOrClassStaticBlock
pub fn get_containing_function_or_class_static_block(ast: &Ast, node: Node) -> Node {
    find_ancestor(ast, node.parent(ast), |n| {
        is_function_like_or_class_static_block_declaration(ast, n)
    })
}

// Go: checker/utilities.go:991 isNodeDescendantOf
// PORT: renamed; `is_node_descendant_of` is `ast.IsNodeDescendantOf` (same body).
pub fn checker_is_node_descendant_of(ast: &Ast, mut node: Node, ancestor: Node) -> bool {
    while node.is_some() {
        if node == ancestor {
            return true;
        }
        node = node.parent(ast);
    }
    false
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1001 isTypeUsableAsPropertyName
    pub fn is_type_usable_as_property_name(&self, t: TypeId) -> bool {
        self.ty(t)
            .flags
            .intersects(TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE)
    }

    // Go: checker/utilities.go:1008 getPropertyNameFromType
    /**
     * Gets the symbolic name for a member from its type.
     */
    pub fn get_property_name_from_type(&self, t: TypeId) -> String {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::STRING_LITERAL) {
            return literal_string_value(ty).to_string();
        }
        if ty.flags.intersects(TypeFlags::NUMBER_LITERAL) {
            return literal_number_value(ty).to_string();
        }
        if ty.flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL) {
            return ty.as_unique_es_symbol_type().name.clone();
        }
        panic!("Unhandled case in getPropertyNameFromType")
    }
}

// Go: checker/utilities.go:1020 isNumericLiteralName
pub fn is_numeric_literal_name(name: &str) -> bool {
    // The intent of numeric names is that
    //     - they are names with text in a numeric form, and that
    //     - setting properties/indexing with them is always equivalent to doing so with the numeric literal 'numLit',
    //         acquired by applying the abstract 'ToNumber' operation on the name's text.
    //
    // The subtlety is in the latter portion, as we cannot reliably say that anything that looks like a numeric literal is a numeric name.
    // In fact, it is the case that the text of the name must be equal to 'ToString(numLit)' for this to hold.
    //
    // Consider the property name '"0xF00D"'. When one indexes with '0xF00D', they are actually indexing with the value of 'ToString(0xF00D)'
    // according to the ECMAScript specification, so it is actually as if the user indexed with the string '"61453"'.
    // Thus, the text of all numeric literals equivalent to '61543' such as '0xF00D', '0xf00D', '0170015', etc. are not valid numeric names
    // because their 'ToString' representation is not equal to their original text.
    // This is motivated by ECMA-262 sections 9.3.1, 9.8.1, 11.1.5, and 11.2.1.
    //
    // Here, we test whether 'ToString(ToNumber(name))' is exactly equal to 'name'.
    // The '+' prefix operator is equivalent here to applying the abstract ToNumber operation.
    // Applying the 'toString()' method on a number gives us the abstract ToString operation on a number.
    //
    // Note that this accepts the values 'Infinity', '-Infinity', and 'NaN', and that this is intentional.
    // This is desired behavior, because when indexing with them as numeric entities, you are indexing
    // with the strings '"Infinity"', '"-Infinity"', and '"NaN"' respectively.
    crate::jsnum::from_string(name).to_string() == name
}

// Go: checker/utilities.go:1045 isThisProperty
pub fn is_this_property(ast: &Ast, node: Node) -> bool {
    (is_property_access_expression(ast, node) || is_element_access_expression(ast, node))
        && node.expression(ast).kind(ast) == SyntaxKind::ThisKeyword
}

// Go: checker/utilities.go:1049 isValidNumberString
pub fn is_valid_number_string(s: &str, round_trip_only: bool) -> bool {
    if s.is_empty() {
        return false;
    }
    let n = crate::jsnum::from_string(s);
    !n.is_nan() && !n.is_infinite() && (!round_trip_only || n.to_string() == s)
}

// Go: checker/utilities.go:1057 isValidBigIntString
pub fn is_valid_big_int_string(ast: &Ast, s: &str, round_trip_only: bool) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut scanner = crate::frontend::scanner::new_scanner(&ast.names);
    scanner.set_skip_trivia(false);
    let success = Rc::new(Cell::new(true));
    let success_in_callback = success.clone();
    scanner.set_on_error(Some(Box::new(
        move |_diagnostic: &'static crate::diagnostics::Message,
              _start: i32,
              _length: i32,
              _args: Vec<String>| {
            success_in_callback.set(false);
        },
    )));
    let text = format!("{s}n");
    scanner.set_text(&text);
    let mut result = scanner.scan();
    let negative = result == SyntaxKind::MinusToken;
    if negative {
        result = scanner.scan();
    }
    let flags = scanner.token_flags();
    // validate that
    // * scanning proceeded without error
    // * a bigint can be scanned, and that when it is scanned, it is
    // * the full length of the input string (so the scanner is one character beyond the augmented input length)
    // * it does not contain a numeric separator (the `BigInt` constructor does not accept a numeric separator in its input)
    success.get()
        && result == SyntaxKind::BigIntLiteral
        && scanner.token_end() == s.len() as i32 + 1
        && !flags.intersects(TokenFlags::CONTAINS_SEPARATOR)
        // (A value is written in decimal, whatever the radix of `s`: one of another
        // is not read, which takes the square of its length.)
        && (!round_trip_only
            || !flags.intersects(TokenFlags::WITH_SPECIFIER)
                && s == pseudo_big_int_to_string(&PseudoBigInt::new(
                &crate::jsnum::parse_pseudo_big_int(scanner.token_value()),
                negative,
            )))
}

// Go: checker/utilities.go:1083 isValidESSymbolDeclaration
pub fn is_valid_es_symbol_declaration(ast: &Ast, node: Node) -> bool {
    if is_variable_declaration(ast, node) {
        return is_var_const(ast, node)
            && is_identifier(ast, node.name(ast))
            && is_variable_declaration_in_variable_statement(ast, node);
    }
    if is_property_declaration(ast, node) {
        return has_readonly_modifier(ast, node) && has_static_modifier(ast, node);
    }
    is_property_signature_declaration(ast, node) && has_readonly_modifier(ast, node)
}

// Go: checker/utilities.go:1093 isVariableDeclarationInVariableStatement
pub fn is_variable_declaration_in_variable_statement(ast: &Ast, node: Node) -> bool {
    is_variable_declaration_list(ast, node.parent(ast))
        && is_variable_statement(ast, node.parent(ast).parent(ast))
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1097 IsKnownSymbol
    // PERF: intern1 fix 2. A name that is not internal is not late bound,
    // with no text read.
    pub fn is_known_symbol(&self, symbol: SymbolId) -> bool {
        let name = &self.sym(symbol).name;
        name.is_internal() && is_late_bound_name(self.ast.names.text(name))
    }

    // Go: checker/utilities.go:1101 IsPrivateIdentifierSymbol
    pub fn is_private_identifier_symbol(&self, symbol: SymbolId) -> bool {
        if symbol.is_nil() {
            return false;
        }
        self.ast
            .names
            .text(&self.sym(symbol).name)
            .starts_with(&format!("{INTERNAL_SYMBOL_NAME_PREFIX}#"))
    }
}

// Go: checker/utilities.go:1108 isLateBoundName
// PORT: Go checks `name[0] == '\xfe' && name[1] == '@'`. The byte 0xFE is
// INTERNAL_SYMBOL_NAME_PREFIX in the port form (see `ast::misc`), so this
// checks for that prefix followed by the byte '@'.
pub fn is_late_bound_name(name: &str) -> bool {
    match name.strip_prefix(INTERNAL_SYMBOL_NAME_PREFIX) {
        Some(rest) => !rest.is_empty() && rest.as_bytes()[0] == b'@',
        None => false,
    }
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1112 isObjectOrArrayLiteralType
    pub fn is_object_or_array_literal_type(&self, t: TypeId) -> bool {
        self.ty(t)
            .object_flags
            .intersects(ObjectFlags::OBJECT_LITERAL | ObjectFlags::ARRAY_LITERAL)
    }
    // Go: checker/utilities.go:1135 isThisTypeParameter
    pub fn is_this_type_parameter(&self, t: TypeId) -> bool {
        let ty = self.ty(t);
        ty.flags.intersects(TypeFlags::TYPE_PARAMETER) && ty.as_type_parameter().is_this_type
    }
}

// Go: checker/utilities.go:1139 isClassInstanceProperty
pub fn is_class_instance_property(ast: &Ast, node: Node) -> bool {
    node.parent(ast).is_some()
        && is_class_like(ast, node.parent(ast))
        && is_property_declaration(ast, node)
        && !has_accessor_modifier(ast, node)
}

// Go: checker/utilities.go:1148 isThisInitializedObjectBindingExpression
pub fn is_this_initialized_object_binding_expression(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && (is_shorthand_property_assignment(ast, node) || is_property_assignment(ast, node))
        && is_binary_expression(ast, node.parent(ast).parent(ast))
        && node.parent(ast).parent(ast).operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && node.parent(ast).parent(ast).right(ast).kind(ast) == SyntaxKind::ThisKeyword
}

// Go: checker/utilities.go:1154 isThisInitializedDeclaration
pub fn is_this_initialized_declaration(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && is_variable_declaration(ast, node)
        && node.initializer(ast).is_some()
        && node.initializer(ast).kind(ast) == SyntaxKind::ThisKeyword
}

// Go: checker/utilities.go:1158 isInfinityOrNaNString
pub fn is_infinity_or_nan_string(name: &str) -> bool {
    name == "Infinity" || name == "-Infinity" || name == "NaN"
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1162 isConstantVariable
    pub fn is_constant_variable(&mut self, symbol: SymbolId) -> bool {
        self.sym(symbol).flags.intersects(SymbolFlags::VARIABLE)
            && self
                .get_declaration_node_flags_from_symbol(symbol)
                .intersects(NodeFlags::CONSTANT)
    }

    // Go: checker/utilities.go:1166 isParameterOrMutableLocalVariable
    pub fn is_parameter_or_mutable_local_variable(&self, symbol: SymbolId) -> bool {
        // Return true if symbol is a parameter, a catch clause variable, or a mutable local variable
        let value_declaration = self.sym(symbol).value_declaration;
        if value_declaration.is_some() {
            let declaration = get_root_declaration(self.ast, value_declaration);
            return declaration.is_some()
                && (is_parameter_declaration(self.ast, declaration)
                    || is_variable_declaration(self.ast, declaration)
                        && (is_catch_clause(self.ast, declaration.parent(self.ast))
                            || self.is_mutable_local_variable_declaration(declaration)));
        }
        false
    }

    // Go: checker/utilities.go:1175 isMutableLocalVariableDeclaration
    pub fn is_mutable_local_variable_declaration(&self, declaration: Node) -> bool {
        // Return true if symbol is a non-exported and non-global `let` variable
        !declaration
            .parent(self.ast)
            .parser_flags(self.ast, NodeFlags::LET)
            .is_empty()
            && !(get_combined_modifier_flags(self.ast, declaration)
                .intersects(ModifierFlags::EXPORT)
                || declaration.parent(self.ast).parent(self.ast).kind(self.ast)
                    == SyntaxKind::VariableStatement
                    && is_global_source_file(
                        self.ast,
                        declaration
                            .parent(self.ast)
                            .parent(self.ast)
                            .parent(self.ast),
                    ))
    }
}

// Go: checker/utilities.go:1180 isInAmbientOrTypeNode
// PERF: U4 (CH7), as `Checker::is_in_ambient_or_type_node`.
pub fn is_in_ambient_or_type_node(ast: &Ast, node: Node) -> bool {
    !node.parser_flags(ast, NodeFlags::AMBIENT).is_empty()
        || find_ancestor_with_kind(ast, node, |_, kind| {
            matches!(
                kind,
                SyntaxKind::InterfaceDeclaration
                    | SyntaxKind::TypeAliasDeclaration
                    | SyntaxKind::TypeLiteral
            )
        })
        .is_some()
}

// Go: checker/utilities.go:1186 isLiteralExpressionOfObject
pub fn is_literal_expression_of_object(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::RegularExpressionLiteral
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ClassExpression
    )
}

// Go: checker/utilities.go:1195 canHaveFlowNode
// PORT: Go `node.FlowNodeData() != nil`. That is non-nil exactly for node
// kinds whose Go data struct embeds `FlowNodeBase` (directly or through
// StatementBase, IterationStatementBase or AccessorDeclarationBase, see
// ast/ast_generated.go), so this lists those kinds.
pub fn can_have_flow_node(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        // IterationStatementBase
        SyntaxKind::DoStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::ForStatement
            // StatementBase
            | SyntaxKind::ForInStatement
            | SyntaxKind::ForOfStatement
            | SyntaxKind::EmptyStatement
            | SyntaxKind::IfStatement
            | SyntaxKind::BreakStatement
            | SyntaxKind::ContinueStatement
            | SyntaxKind::ReturnStatement
            | SyntaxKind::WithStatement
            | SyntaxKind::SwitchStatement
            | SyntaxKind::ThrowStatement
            | SyntaxKind::TryStatement
            | SyntaxKind::DebuggerStatement
            | SyntaxKind::LabeledStatement
            | SyntaxKind::ExpressionStatement
            | SyntaxKind::Block
            | SyntaxKind::VariableStatement
            | SyntaxKind::MissingDeclaration
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::ModuleBlock
            | SyntaxKind::NotEmittedStatement
            | SyntaxKind::ImportDeclaration
            | SyntaxKind::ExportAssignment
            | SyntaxKind::NamespaceExportDeclaration
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::ImportEqualsDeclaration
            | SyntaxKind::ExportDeclaration
            // AccessorDeclarationBase
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            // Other FlowNodeBase embedders
            | SyntaxKind::Identifier
            | SyntaxKind::QualifiedName
            | SyntaxKind::BindingElement
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::MetaProperty
            // KeywordExpression
            | SyntaxKind::NullKeyword
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::ThisKeyword
            | SyntaxKind::SuperKeyword
            | SyntaxKind::ImportKeyword
    )
}

// Go: checker/utilities.go:1199 isNonNullAccess
pub fn is_non_null_access(ast: &Ast, node: Node) -> bool {
    is_access_expression(ast, node) && is_non_null_expression(ast, node.expression(ast))
}

// Go: checker/utilities.go:1203 getBindingElementPropertyName
pub fn get_binding_element_property_name(ast: &Ast, node: Node) -> Node {
    node.property_name_or_name(ast)
}

// Go: checker/utilities.go:1207 isCallChain
pub fn is_call_chain(ast: &Ast, node: Node) -> bool {
    is_call_expression(ast, node) && !node.parser_flags(ast, NodeFlags::OPTIONAL_CHAIN).is_empty()
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1211 callLikeExpressionMayHaveTypeArguments
    pub fn call_like_expression_may_have_type_arguments(&self, node: Node) -> bool {
        is_call_or_new_expression(self.ast, node) || is_tagged_template_expression(self.ast, node)
    }
}

// Go: checker/utilities.go:1215 isSuperCall
// PORT: identical to `ast.IsSuperCall`, which is already the public
// `is_super_call` in `crate::ast`. A second public item with the same name
// would make the prelude glob ambiguous, so this copy stays private and
// checker callers resolve to the identical ast function.
#[allow(dead_code)]
fn is_super_call(ast: &Ast, n: Node) -> bool {
    is_call_expression(ast, n) && n.expression(ast).kind(ast) == SyntaxKind::SuperKeyword
}

// Go: checker/utilities.go:1219 getMembersOfDeclaration
pub fn get_members_of_declaration(ast: &Ast, node: Node) -> Vec<Node> {
    match node.kind(ast) {
        SyntaxKind::InterfaceDeclaration
        | SyntaxKind::ClassDeclaration
        | SyntaxKind::ClassExpression
        | SyntaxKind::TypeLiteral => node.members(ast).to_vec(),
        SyntaxKind::ObjectLiteralExpression => node.properties(ast).to_vec(),
        _ => Vec::new(),
    }
}

// Go: checker/utilities.go:1229 isInRightSideOfImportOrExportAssignment
// PERF: noderef1 G1. The parents are read through views (`NodeRef`): one
// block lookup for the node, none for a parent in its store.
pub fn is_in_right_side_of_import_or_export_assignment(ast: &Ast, node: Node) -> bool {
    is_in_right_side_of_import_or_export_assignment_ref(ast, NodeRef::new(ast, node))
}

/// `is_in_right_side_of_import_or_export_assignment` on the view of the
/// node.
pub fn is_in_right_side_of_import_or_export_assignment_ref<'a>(
    ast: &'a Ast,
    mut node: NodeRef<'a>,
) -> bool {
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::QualifiedName {
        node = parent;
        parent = node.parent(ast);
    }

    match parent.kind(ast) {
        SyntaxKind::ImportEqualsDeclaration => parent.node().module_reference(ast) == node.node(),
        SyntaxKind::ExportAssignment => parent.expression(ast) == node.node(),
        _ => false,
    }
}

// Go: checker/utilities.go:1242 getContainingObjectLiteral
pub fn get_containing_object_literal(ast: &Ast, f: Node) -> Node {
    if (f.kind(ast) == SyntaxKind::MethodDeclaration
        || f.kind(ast) == SyntaxKind::GetAccessor
        || f.kind(ast) == SyntaxKind::SetAccessor)
        && f.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
    {
        return f.parent(ast);
    } else if f.kind(ast) == SyntaxKind::FunctionExpression
        && f.parent(ast).kind(ast) == SyntaxKind::PropertyAssignment
    {
        return f.parent(ast).parent(ast);
    }
    Node::NIL
}

/// `is_import_type_qualifier_part` on the view of the node.
pub fn is_import_type_qualifier_part_ref<'a>(ast: &'a Ast, mut node: NodeRef<'a>) -> Node {
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::QualifiedName {
        node = parent;
        parent = parent.parent(ast);
    }

    if parent.is_some()
        && parent.kind(ast) == SyntaxKind::ImportType
        && parent.node().qualifier(ast) == node.node()
    {
        return parent.node();
    }

    Node::NIL
}

// Go: checker/utilities.go:1267 isInNameOfExpressionWithTypeArgumentsOrHeritageTypeReference
pub fn is_in_name_of_expression_with_type_arguments_or_heritage_type_reference(
    ast: &Ast,
    node: Node,
) -> bool {
    is_in_name_of_expression_with_type_arguments_or_heritage_type_reference_ref(
        ast,
        NodeRef::new(ast, node),
    )
}

/// `is_in_name_of_expression_with_type_arguments_or_heritage_type_reference`
/// on the view of the node.
pub fn is_in_name_of_expression_with_type_arguments_or_heritage_type_reference_ref<'a>(
    ast: &'a Ast,
    mut node: NodeRef<'a>,
) -> bool {
    let mut parent = node.parent(ast);
    while matches!(
        parent.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::QualifiedName
    ) {
        node = parent;
        parent = node.parent(ast);
    }

    parent.kind(ast) == SyntaxKind::ExpressionWithTypeArguments
        || is_name_of_heritage_clause_type_reference_ref(ast, node)
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1276 getIndexSymbolFromSymbolTable
    pub fn get_index_symbol_from_symbol_table(&self, symbol_table: SymbolTable) -> SymbolId {
        self.symbols.get(symbol_table, &Name::INTERNAL_INDEX)
    }
}

// Go: checker/utilities.go:1282 expressionResultIsUnused
// Indicates whether the result of an `Expression` will be unused.
// NOTE: This requires a node with a valid `parent` pointer.
pub fn expression_result_is_unused(ast: &Ast, mut node: Node) -> bool {
    loop {
        let parent = node.parent(ast);
        // walk up parenthesized expressions, but keep a pointer to the top-most parenthesized expression
        if is_parenthesized_expression(ast, parent) {
            node = parent;
            continue;
        }
        // result is unused in an expression statement, `void` expression, or the initializer or incrementer of a `for` loop
        if is_expression_statement(ast, parent)
            || is_void_expression(ast, parent)
            || is_for_statement(ast, parent)
                && (parent.initializer(ast) == node || parent.incrementor(ast) == node)
        {
            return true;
        }
        if is_binary_expression(ast, parent)
            && parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
        {
            // left side of comma is always unused
            if node == parent.left(ast) {
                return true;
            }
            // right side of comma is unused if parent is unused
            node = parent;
            continue;
        }
        return false;
    }
}

// Go: checker/utilities.go:1307 pseudoBigIntToString
pub fn pseudo_big_int_to_string(value: &PseudoBigInt) -> String {
    value.to_string()
}

// Go: checker/utilities.go:1311 getSuperContainer
// PORT: identical to `ast.GetSuperContainer`, which is already the public
// `get_super_container` in `crate::ast`. This copy stays private to keep the
// prelude glob unambiguous; checker callers resolve to the identical ast
// function.
#[allow(dead_code)]
fn get_super_container(ast: &Ast, mut node: Node, stop_on_functions: bool) -> Node {
    loop {
        node = node.parent(ast);
        if node.is_nil() {
            return Node::NIL;
        }
        match node.kind(ast) {
            SyntaxKind::ComputedPropertyName => {
                node = node.parent(ast);
            }
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction => {
                if !stop_on_functions {
                    continue;
                }
                // Go `fallthrough` into the return case.
                return node;
            }
            SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::Constructor
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::ClassStaticBlockDeclaration => {
                return node;
            }
            SyntaxKind::Decorator => {
                // Decorators are always applied outside of the body of a class or method.
                if is_parameter_declaration(ast, node.parent(ast))
                    && is_class_element(ast, node.parent(ast).parent(ast))
                {
                    // If the decorator's parent is a Parameter, we resolve the this container from
                    // the grandparent class declaration.
                    node = node.parent(ast).parent(ast);
                } else if is_class_element(ast, node.parent(ast)) {
                    // If the decorator's parent is a class element, we resolve the 'this' container
                    // from the parent class declaration.
                    node = node.parent(ast);
                }
            }
            _ => {}
        }
    }
}

// Go: checker/utilities.go:1343 forEachYieldExpression
// PERF: deferbody1. Go reads `node.Kind` as a field in the switch, in
// `IsFunctionLike` and in `IsPartOfTypeNode`. Here each read was a block
// lookup, so the walk reads the node's view and kind once and passes them on
// (`is_part_of_type_node_of`). The walk and its order are Go's.
pub fn for_each_yield_expression(
    ast: &Ast,
    body: Node,
    visitor: &mut dyn FnMut(Node) -> bool,
) -> bool {
    fn traverse(ast: &Ast, node: Node, visitor: &mut dyn FnMut(Node) -> bool) -> bool {
        let view = NodeRef::new(ast, node);
        let kind = view.kind(ast);
        match kind {
            SyntaxKind::YieldExpression => {
                if visitor(node) {
                    return true;
                }
                let operand = node.expression(ast);
                if operand.is_nil() {
                    return false;
                }
                return traverse(ast, operand, visitor);
            }
            SyntaxKind::EnumDeclaration
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::TypeAliasDeclaration => {
                // These are not allowed inside a generator now, but eventually they may be allowed
                // as local types. Regardless, skip them to avoid the work.
            }
            // PERF: deferbody1. A token (identifiers, literals, keywords and
            // punctuation) has no children: Go `ForEachChild` has no case for
            // its kind (ast_generated.go:8693) and returns false, and a token
            // is not function-like. Go gets false through `IsPartOfTypeNode`,
            // which reads the parent of an identifier, and then the empty
            // child walk; here the walk returns false at once. Those reads
            // have no effect.
            _ if kind.is_token() => {}
            _ => {
                // PORT: Go `IsFunctionLike` also tests `node != nil`; the kind
                // read above has already failed for nil, as Go's switch does.
                if is_function_like_kind(kind) {
                    if node.name(ast).is_some() && is_computed_property_name(ast, node.name(ast)) {
                        // Note that we will not include methods/accessors of a class because they would require
                        // first descending into the class. This is by design.
                        return traverse(ast, node.name(ast).expression(ast), visitor);
                    }
                } else if !is_part_of_type_node_of(ast, view, kind) {
                    // This is the general case, which should include mostly expressions and statements.
                    // Also includes NodeArrays.
                    return node
                        .for_each_child(ast, &mut |child: Node| traverse(ast, child, visitor));
                }
            }
        }
        false
    }
    traverse(ast, body, visitor)
}

// Go: checker/utilities.go:1377 getEnclosingContainer
pub fn get_enclosing_container(ast: &Ast, node: Node) -> Node {
    find_ancestor(ast, node.parent(ast), |n: Node| {
        get_container_flags(ast, n).intersects(ContainerFlags::IS_CONTAINER)
    })
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1383 getDeclarationsOfKind
    pub fn get_declarations_of_kind(&self, symbol: SymbolId, kind: SyntaxKind) -> Vec<Node> {
        self.sym(symbol)
            .declarations
            .iter()
            .copied()
            .filter(|d| d.kind(self.ast) == kind)
            .collect()
    }
}

// Go: checker/utilities.go:1387 hasType
pub fn has_type(ast: &Ast, node: Node) -> bool {
    node.type_(ast).is_some()
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1391 getNonRestParameterCount
    pub fn get_non_rest_parameter_count(&self, sig: SignatureId) -> i32 {
        self.sig(sig).parameters.len() as i32
            - if self.signature_has_rest_parameter(sig) {
                1
            } else {
                0
            }
    }
}

// Go: checker/utilities.go:1395 minAndMax
pub fn min_and_max<T: Copy>(slice: &[T], mut get_value: impl FnMut(T) -> i32) -> (i32, i32) {
    let mut min_value = 0;
    let mut max_value = 0;
    for (i, &element) in slice.iter().enumerate() {
        let value = get_value(element);
        if i == 0 {
            min_value = value;
            max_value = value;
        } else {
            min_value = min_value.min(value);
            max_value = max_value.max(value);
        }
    }
    (min_value, max_value)
}

// Go: checker/utilities.go:1410 FeatureMapEntry
#[derive(Clone, Debug)]
pub struct FeatureMapEntry {
    pub lib: &'static str,
    pub props: Vec<&'static str>,
}

// Go: checker/utilities.go:1415 getFeatureMap
// PORT: Go `sync.OnceValue` becomes a `OnceLock`. The map keys and entry
// order are copied from Go.
pub fn get_feature_map() -> &'static FxHashMap<&'static str, Vec<FeatureMapEntry>> {
    static FEATURE_MAP: std::sync::OnceLock<FxHashMap<&'static str, Vec<FeatureMapEntry>>> =
        std::sync::OnceLock::new();
    FEATURE_MAP.get_or_init(|| {
        fn entry(lib: &'static str, props: &[&'static str]) -> FeatureMapEntry {
            FeatureMapEntry {
                lib,
                props: props.to_vec(),
            }
        }
        let entries: Vec<(&'static str, Vec<FeatureMapEntry>)> = vec![
            (
                "Array",
                vec![
                    entry(
                        "es2015",
                        &[
                            "find",
                            "findIndex",
                            "fill",
                            "copyWithin",
                            "entries",
                            "keys",
                            "values",
                        ],
                    ),
                    entry("es2016", &["includes"]),
                    entry("es2019", &["flat", "flatMap"]),
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            ("Iterator", vec![entry("es2015", &[])]),
            ("IteratorConstructor", vec![entry("es2026", &["concat"])]),
            ("RawJSON", vec![entry("es2026", &[])]),
            ("JSON", vec![entry("es2026", &["isRawJSON", "rawJSON"])]),
            ("AsyncIterator", vec![entry("es2015", &[])]),
            (
                "ArrayBuffer",
                vec![entry(
                    "es2024",
                    &[
                        "maxByteLength",
                        "resizable",
                        "resize",
                        "detached",
                        "transfer",
                        "transferToFixedLength",
                    ],
                )],
            ),
            (
                "Atomics",
                vec![
                    entry(
                        "es2017",
                        &[
                            "add",
                            "and",
                            "compareExchange",
                            "exchange",
                            "isLockFree",
                            "load",
                            "or",
                            "store",
                            "sub",
                            "wait",
                            "notify",
                            "xor",
                        ],
                    ),
                    entry("es2024", &["waitAsync"]),
                ],
            ),
            (
                "SharedArrayBuffer",
                vec![
                    entry("es2017", &["byteLength", "slice"]),
                    entry("es2024", &["growable", "maxByteLength", "grow"]),
                ],
            ),
            ("AsyncIterable", vec![entry("es2018", &[])]),
            ("AsyncIterableIterator", vec![entry("es2018", &[])]),
            ("AsyncGenerator", vec![entry("es2018", &[])]),
            ("AsyncGeneratorFunction", vec![entry("es2018", &[])]),
            (
                "RegExp",
                vec![
                    entry("es2015", &["flags", "sticky", "unicode"]),
                    entry("es2018", &["dotAll"]),
                    entry("es2024", &["unicodeSets"]),
                ],
            ),
            ("RegExpConstructor", vec![entry("es2025", &["escape"])]),
            (
                "Reflect",
                vec![entry(
                    "es2015",
                    &[
                        "apply",
                        "construct",
                        "defineProperty",
                        "deleteProperty",
                        "get",
                        "getOwnPropertyDescriptor",
                        "getPrototypeOf",
                        "has",
                        "isExtensible",
                        "ownKeys",
                        "preventExtensions",
                        "set",
                        "setPrototypeOf",
                    ],
                )],
            ),
            (
                "ArrayConstructor",
                vec![
                    entry("es2015", &["from", "of"]),
                    entry("es2026", &["fromAsync"]),
                ],
            ),
            (
                "ObjectConstructor",
                vec![
                    entry(
                        "es2015",
                        &[
                            "assign",
                            "getOwnPropertySymbols",
                            "keys",
                            "is",
                            "setPrototypeOf",
                        ],
                    ),
                    entry(
                        "es2017",
                        &["values", "entries", "getOwnPropertyDescriptors"],
                    ),
                    entry("es2019", &["fromEntries"]),
                    entry("es2022", &["hasOwn"]),
                    entry("es2024", &["groupBy"]),
                ],
            ),
            (
                "NumberConstructor",
                vec![entry(
                    "es2015",
                    &[
                        "isFinite",
                        "isInteger",
                        "isNaN",
                        "isSafeInteger",
                        "parseFloat",
                        "parseInt",
                    ],
                )],
            ),
            (
                "Math",
                vec![
                    entry(
                        "es2015",
                        &[
                            "clz32", "imul", "sign", "log10", "log2", "log1p", "expm1", "cosh",
                            "sinh", "tanh", "acosh", "asinh", "atanh", "hypot", "trunc", "fround",
                            "cbrt",
                        ],
                    ),
                    entry("es2025", &["f16round"]),
                    entry("es2026", &["sumPrecise"]),
                ],
            ),
            (
                "Map",
                vec![
                    entry("es2015", &["entries", "keys", "values"]),
                    entry("es2026", &["getOrInsert", "getOrInsertComputed"]),
                ],
            ),
            ("MapConstructor", vec![entry("es2024", &["groupBy"])]),
            (
                "Set",
                vec![
                    entry("es2015", &["entries", "keys", "values"]),
                    entry(
                        "es2025",
                        &[
                            "union",
                            "intersection",
                            "difference",
                            "symmetricDifference",
                            "isSubsetOf",
                            "isSupersetOf",
                            "isDisjointFrom",
                        ],
                    ),
                ],
            ),
            (
                "PromiseConstructor",
                vec![
                    entry("es2015", &["all", "race", "reject", "resolve"]),
                    entry("es2020", &["allSettled"]),
                    entry("es2021", &["any"]),
                    entry("es2024", &["withResolvers"]),
                    entry("es2025", &["try"]),
                ],
            ),
            (
                "Symbol",
                vec![
                    entry("es2015", &["for", "keyFor"]),
                    entry("es2019", &["description"]),
                ],
            ),
            (
                "WeakMap",
                vec![
                    entry("es2015", &[]),
                    entry("es2026", &["getOrInsert", "getOrInsertComputed"]),
                ],
            ),
            ("WeakSet", vec![entry("es2015", &[])]),
            (
                "String",
                vec![
                    entry(
                        "es2015",
                        &[
                            "codePointAt",
                            "includes",
                            "endsWith",
                            "normalize",
                            "repeat",
                            "startsWith",
                            "anchor",
                            "big",
                            "blink",
                            "bold",
                            "fixed",
                            "fontcolor",
                            "fontsize",
                            "italics",
                            "link",
                            "small",
                            "strike",
                            "sub",
                            "sup",
                        ],
                    ),
                    entry("es2017", &["padStart", "padEnd"]),
                    entry("es2019", &["trimStart", "trimEnd", "trimLeft", "trimRight"]),
                    entry("es2020", &["matchAll"]),
                    entry("es2021", &["replaceAll"]),
                    entry("es2022", &["at"]),
                    entry("es2024", &["isWellFormed", "toWellFormed"]),
                ],
            ),
            (
                "StringConstructor",
                vec![entry("es2015", &["fromCodePoint", "raw"])],
            ),
            ("DateTimeFormat", vec![entry("es2017", &["formatToParts"])]),
            (
                "Promise",
                vec![entry("es2015", &[]), entry("es2018", &["finally"])],
            ),
            ("RegExpMatchArray", vec![entry("es2018", &["groups"])]),
            ("RegExpExecArray", vec![entry("es2018", &["groups"])]),
            (
                "Intl",
                vec![
                    entry("es2018", &["PluralRules"]),
                    entry("es2020", &["RelativeTimeFormat", "Locale", "DisplayNames"]),
                    entry("es2021", &["ListFormat", "DateTimeFormat"]),
                    entry("es2022", &["Segmenter"]),
                    entry("es2025", &["DurationFormat"]),
                ],
            ),
            ("NumberFormat", vec![entry("es2018", &["formatToParts"])]),
            (
                "SymbolConstructor",
                vec![
                    entry("es2020", &["matchAll"]),
                    entry("esnext", &["metadata", "dispose", "asyncDispose"]),
                ],
            ),
            (
                "DataView",
                vec![
                    entry(
                        "es2020",
                        &["setBigInt64", "setBigUint64", "getBigInt64", "getBigUint64"],
                    ),
                    entry("es2025", &["setFloat16", "getFloat16"]),
                ],
            ),
            ("BigInt", vec![entry("es2020", &[])]),
            (
                "RelativeTimeFormat",
                vec![entry(
                    "es2020",
                    &["format", "formatToParts", "resolvedOptions"],
                )],
            ),
            (
                "Int8Array",
                vec![
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            (
                "Uint8Array",
                vec![
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                    entry(
                        "es2026",
                        &["toBase64", "setFromBase64", "toHex", "setFromHex"],
                    ),
                ],
            ),
            (
                "Uint8ClampedArray",
                vec![
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            (
                "Int16Array",
                vec![
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            (
                "Uint16Array",
                vec![
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            (
                "Int32Array",
                vec![
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            (
                "Uint32Array",
                vec![
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            ("Float16Array", vec![entry("es2025", &[])]),
            (
                "Float32Array",
                vec![
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            (
                "Float64Array",
                vec![
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            (
                "BigInt64Array",
                vec![
                    entry("es2020", &[]),
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            (
                "BigUint64Array",
                vec![
                    entry("es2020", &[]),
                    entry("es2022", &["at"]),
                    entry(
                        "es2023",
                        &[
                            "findLastIndex",
                            "findLast",
                            "toReversed",
                            "toSorted",
                            "toSpliced",
                            "with",
                        ],
                    ),
                ],
            ),
            ("Error", vec![entry("es2022", &["cause"])]),
            ("ErrorConstructor", vec![entry("es2026", &["isError"])]),
            (
                "Uint8ArrayConstructor",
                vec![entry("es2026", &["fromBase64", "fromHex"])],
            ),
            ("DisposableStack", vec![entry("esnext", &[])]),
            ("AsyncDisposableStack", vec![entry("esnext", &[])]),
            ("Date", vec![entry("esnext", &["toTemporalInstant"])]),
        ];
        entries.into_iter().collect()
    })
}

// Go: checker/utilities.go:1688 rangeOfTypeParameters
pub fn range_of_type_parameters(
    ast: &Ast,
    source_file: Node,
    type_parameters: NodeList,
) -> TextRange {
    let text = source_file_text(ast, source_file);
    TextRange::new(
        type_parameters.pos(ast) - 1,
        (text.len() as i32).min(skip_trivia(&text, type_parameters.end(ast)) + 1),
    )
}

// Go: checker/utilities.go:1692 tryGetPropertyAccessOrIdentifierToString
// PORT: Go `entityNameToString` here is the checker package function
// (utilities.go), which is `ast.EntityNameToString(name, scanner.GetTextOfNode)`.
// The ast version is called directly with the same text getter.
pub fn try_get_property_access_or_identifier_to_string(ast: &Ast, expr: Node) -> String {
    if is_property_access_expression(ast, expr) {
        let base_str = try_get_property_access_or_identifier_to_string(ast, expr.expression(ast));
        if !base_str.is_empty() {
            return base_str
                + "."
                + &crate::ast::entity_name_to_string(
                    ast,
                    expr.name(ast),
                    Some(&|n| get_text_of_node(ast, n)),
                );
        }
    } else if is_element_access_expression(ast, expr) {
        let base_str = try_get_property_access_or_identifier_to_string(ast, expr.expression(ast));
        if !base_str.is_empty() && is_property_name(ast, expr.argument_expression(ast)) {
            return base_str
                + "."
                + &get_property_name_for_property_name_node(ast, expr.argument_expression(ast));
        }
    } else if is_identifier(ast, expr) {
        return expr.text(ast).to_string();
    }
    String::new()
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1712 allDeclarationsInSameSourceFile
    pub fn all_declarations_in_same_source_file(&self, symbol: SymbolId) -> bool {
        let declarations = &self.sym(symbol).declarations;
        if declarations.len() > 1 {
            let mut source_file = Node::NIL;
            for (i, &d) in declarations.iter().enumerate() {
                if i == 0 {
                    source_file = get_source_file_of_node(self.ast, d);
                } else if get_source_file_of_node(self.ast, d) != source_file {
                    return false;
                }
            }
        }
        true
    }

    // Go: checker/utilities.go:1726 containsNonMissingUndefinedType
    pub fn contains_non_missing_undefined_type(&self, t: TypeId) -> bool {
        let candidate = if self.ty(t).flags.intersects(TypeFlags::UNION) {
            self.ty(t).types()[0]
        } else {
            t
        };
        self.ty(candidate).flags.intersects(TypeFlags::UNDEFINED) && candidate != self.missing_type
    }
}

// Go: checker/utilities.go:1736 getAnyImportSyntax
pub fn get_any_import_syntax(ast: &Ast, node: Node) -> Node {
    let import_node = match node.kind(ast) {
        SyntaxKind::ImportEqualsDeclaration => node,
        SyntaxKind::ImportClause => node.parent(ast),
        SyntaxKind::NamespaceImport => node.parent(ast).parent(ast),
        SyntaxKind::ImportSpecifier => node.parent(ast).parent(ast).parent(ast),
        _ => return Node::NIL,
    };
    import_node
}

// Go: checker/utilities.go:1756 isReservedMemberName
// A reserved member name consists of the byte 0xFE (which is an invalid UTF-8 encoding) followed by one or more
// characters where the first character is not '@' or '#'. The '@' character indicates that the name is denoted by
// a well known ES Symbol instance and the '#' character indicates that the name is a PrivateIdentifier.
// PORT: the byte 0xFE is INTERNAL_SYMBOL_NAME_PREFIX in the port form (see
// `ast::misc`), so "name[0]" is that prefix and "name[1]" is the first byte
// after it.
pub fn is_reserved_member_name(name: &str) -> bool {
    match name.strip_prefix(INTERNAL_SYMBOL_NAME_PREFIX) {
        Some(rest) => !rest.is_empty() && rest.as_bytes()[0] != b'@' && rest.as_bytes()[0] != b'#',
        None => false,
    }
}

// Go: checker/utilities.go:1760 introducesArgumentsExoticObject
pub fn introduces_arguments_exotic_object(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::Constructor
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
    )
}

impl<'a> Checker<'a> {
    // Go: checker/utilities.go:1769 symbolsToArray
    // PORT: Go ranges over a map (random order). The port returns the
    // symbols in table insertion order.
    pub fn symbols_to_array(&self, symbols: SymbolTable) -> Vec<SymbolId> {
        let mut result = Vec::new();
        for (id, symbol) in self.symbols.entries(symbols) {
            if !is_reserved_member_name(self.ast.names.text(&id)) {
                result.push(symbol);
            }
        }
        result
    }

    // Go: checker/utilities.go:1779 SkipAlias
    pub fn skip_alias(&mut self, symbol: SymbolId) -> SymbolId {
        if self.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
            return self.get_aliased_symbol(symbol);
        }
        symbol
    }

    // Go: checker/utilities.go:1787 IsExternalModuleSymbol
    // True if the symbol is for an external module, as opposed to a namespace.
    pub fn is_external_module_symbol(&self, module_symbol: SymbolId) -> bool {
        self.sym(module_symbol).is_external_module(self.ast)
    }

    // PORT: Go `isCanceled` and `checkNotCanceled` (utilities.go:1791,
    // :1795) read the context of a check, which another goroutine can
    // cancel; they went with the threads (DEL-006). A check is never
    // canceled, so every site runs as with an uncanceled context.

    // Go: checker/utilities.go:1801 getPackagesMap
    // PORT: the Go field is a nil-able map. The Rust field is a plain
    // `KeyedHashMap`, so an empty map means "not computed yet". An empty computed
    // map is recomputed to the same empty result, so behavior is the same.
    // Go builds the map from the program's resolutions with the same body as
    // `Program.GetPackagesMap`; here it is a copy of the program's map.
    pub fn get_packages_map(&mut self) -> &submilli_tsc_core::hashing::KeyedHashMap<String, bool> {
        if self.packages_map.is_empty() {
            self.packages_map = submilli_tsc_core::hashing::KeyedHashMap::clone(
                &crate::program::get_packages_map(self.program),
            );
        }
        &self.packages_map
    }

    // Go: checker/utilities.go:1816 typesPackageExists
    pub fn types_package_exists(&mut self, package_name: &str) -> bool {
        let packages_map = self.get_packages_map();
        packages_map.contains_key(&tspath_up2::get_types_package_name(package_name))
    }

    // Go: checker/utilities.go:1822 packageBundlesTypes
    pub fn package_bundles_types(&mut self, package_name: &str) -> bool {
        let packages_map = self.get_packages_map();
        packages_map.get(package_name).copied().unwrap_or(false)
    }
}

// Go: checker/utilities.go:1828 ValueToString
// PORT: Go takes `any` and panics on other types. `LiteralValue` is closed
// over the four handled types, so the panic case cannot happen.
pub fn value_to_string(value: &LiteralValue) -> String {
    match value {
        LiteralValue::String(value) => {
            format!("\"{}\"", escape_string(value, QuoteChar::DOUBLE_QUOTE))
        }
        LiteralValue::Number(value) => value.to_string(),
        LiteralValue::Bool(value) => if *value { "true" } else { "false" }.to_string(),
        LiteralValue::PseudoBigInt(value) => format!("{value}n"),
    }
}

// Go: checker/utilities.go:1842 nodeStartsNewLexicalEnvironment
pub fn node_starts_new_lexical_environment(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::Constructor
            | SyntaxKind::FunctionExpression
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::SourceFile
    )
}

// Go: checker/utilities.go:1909 DiagnosticDetails
// DiagnosticDetails holds a resolved diagnostic message and its arguments,
// used for sharing diagnostic chain computation between the checker and incremental builder.
// PORT: Go `Args []any` holds only strings here, so the port uses
// `Vec<String>`, the argument type of `new_diagnostic_for_node`.
#[derive(Clone, Debug)]
pub struct DiagnosticDetails {
    pub message: &'static crate::diagnostics::Message,
    pub args: Vec<String>,
}

// Go: checker/utilities.go:1918 CreateModuleNotFoundChain
// CreateModuleNotFoundChain computes the diagnostic message and arguments for a module-not-found
// error chain entry. This is shared between the checker (initial diagnostic creation) and the
// incremental builder (repopulation of cached diagnostics).
// Mirrors createModuleNotFoundChain in the TypeScript compiler's utilities.ts.
/// Go `CreateModuleNotFoundChain`, which reads the packages map from
/// `packages_map`, called only when the map is needed.
// PERF: chkport1 item 3. The checker passes its own memo
// (`Checker::get_packages_map`, Go `c.packagesMap`). Others pass the
// program's map (`program::get_packages_map`, made once per program).
pub fn create_module_not_found_chain_with<
    M: std::borrow::Borrow<submilli_tsc_core::hashing::KeyedHashMap<String, bool>>,
>(
    program: &Program,
    file: Node,
    module_reference: &str,
    mode: ResolutionMode,
    package_name: &str,
    packages_map: impl FnOnce() -> M,
) -> DiagnosticDetails {
    let mut package_name = package_name.to_string();
    let resolved_module = get_resolved_module(program, file, module_reference, mode);

    if let Some(resolved_module) = resolved_module
        .as_deref()
        .filter(|m| !m.alternate_result.is_empty())
    {
        if resolved_module
            .alternate_result
            .contains("/node_modules/@types/")
        {
            package_name = format!(
                "@types/{}",
                tspath_up2::mangle_scoped_package_name(&package_name)
            );
        }
        return DiagnosticDetails {
            message: diag::There_are_types_at_0_but_this_result_could_not_be_resolved_when_respecting_package_json_exports_The_1_library_may_need_to_update_its_package_json_or_typings,
            args: vec![resolved_module.alternate_result.to_string(), package_name],
        };
    }

    let packages_map = packages_map();
    let packages_map = packages_map.borrow();
    if packages_map.contains_key(&tspath_up2::get_types_package_name(&package_name)) {
        let mangled = tspath_up2::mangle_scoped_package_name(&package_name);
        return DiagnosticDetails {
            message: diag::If_the_0_package_actually_exposes_this_module_consider_sending_a_pull_request_to_amend_https_Colon_Slash_Slashgithub_com_SlashDefinitelyTyped_SlashDefinitelyTyped_Slashtree_Slashmaster_Slashtypes_Slash_1,
            args: vec![package_name, mangled],
        };
    }
    if packages_map.get(&package_name).copied().unwrap_or(false) {
        return DiagnosticDetails {
            message: diag::If_the_0_package_actually_exposes_this_module_try_adding_a_new_declaration_d_ts_file_containing_declare_module_1,
            args: vec![package_name, module_reference.to_string()],
        };
    }
    DiagnosticDetails {
        message: diag::Try_npm_i_save_dev_types_Slash_1_if_it_exists_or_add_a_new_declaration_d_ts_file_containing_declare_module_0,
        args: vec![module_reference.to_string(), tspath_up2::mangle_scoped_package_name(&package_name)],
    }
}

// Go: checker/utilities.go:1993 GetSetAccessorValueParameter
pub fn get_set_accessor_value_parameter(ast: &Ast, accessor: Node) -> Node {
    let parameters = accessor.parameters(ast);
    if !parameters.is_empty() {
        let has_this = parameters.len() == 2 && is_this_parameter(ast, parameters.get(0));
        return parameters.get(if has_this { 1 } else { 0 });
    }
    Node::NIL
}

// PORT: private ports of the Go `module.MangleScopedPackageName` /
// `module.GetTypesPackageName` helpers used above. No shared Rust port of them exists in this crate.
mod tspath_up2 {
    // Go: module/util.go:65 MangleScopedPackageName
    pub fn mangle_scoped_package_name(package_name: &str) -> String {
        if package_name.as_bytes().first() == Some(&b'@') {
            let Some(idx) = package_name.find('/') else {
                return package_name.to_string();
            };
            return format!("{}__{}", &package_name[1..idx], &package_name[idx + 1..]);
        }
        package_name.to_string()
    }

    // Go: module/util.go:84 GetTypesPackageName
    pub fn get_types_package_name(package_name: &str) -> String {
        format!("@types/{}", mangle_scoped_package_name(package_name))
    }
}
