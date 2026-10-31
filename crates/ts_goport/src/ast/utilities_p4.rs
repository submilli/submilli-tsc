//! Port of typescript-go `internal/ast/utilities.go` lines 2729-3631.

use crate::prelude::*;
use std::borrow::Cow;

// Go: ast/utilities.go:2877 IsRequireCall
pub fn is_require_call(ast: &Ast, node: Node, require_string_literal_like_argument: bool) -> bool {
    if !is_call_expression(ast, node) {
        return false;
    }
    let call = node;
    if !is_identifier(ast, call.expression(ast)) || call.expression(ast).text(ast) != "require" {
        return false;
    }
    if call.arguments(ast).len() != 1 {
        return false;
    }
    !require_string_literal_like_argument || is_string_literal_like(ast, call.arguments(ast).get(0))
}

// Go: ast/utilities.go:2998 IsModuleExportsAccessExpression
pub fn is_module_exports_access_expression(ast: &Ast, node: Node) -> bool {
    if is_access_expression(ast, node) && is_module_identifier(ast, node.expression(ast)) {
        let name = get_element_or_property_access_name(ast, node);
        if name.is_some() {
            return name.text(ast) == "exports";
        }
    }
    false
}

// Go: ast/utilities.go:3029 IsTypeOnlyImportDeclaration
pub fn is_type_only_import_declaration(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ImportSpecifier => {
            node.is_type_only(ast) || node.parent(ast).parent(ast).is_type_only(ast)
        }
        SyntaxKind::NamespaceImport => node.parent(ast).is_type_only(ast),
        SyntaxKind::ImportClause | SyntaxKind::ImportEqualsDeclaration => node.is_type_only(ast),
        _ => false,
    }
}

// Go: ast/utilities.go:3041 isTypeOnlyExportDeclaration
pub fn is_type_only_export_declaration(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ExportSpecifier => {
            node.is_type_only(ast) || node.parent(ast).parent(ast).is_type_only(ast)
        }
        SyntaxKind::ExportDeclaration => {
            let d = node;
            d.is_type_only(ast)
                && d.module_specifier(ast).is_some()
                && d.export_clause(ast).is_nil()
        }
        SyntaxKind::NamespaceExport => node.parent(ast).is_type_only(ast),
        _ => false,
    }
}

// Go: ast/utilities.go:3054 IsTypeOnlyImportOrExportDeclaration
pub fn is_type_only_import_or_export_declaration(ast: &Ast, node: Node) -> bool {
    is_type_only_import_declaration(ast, node) || is_type_only_export_declaration(ast, node)
}

// Go: ast/utilities.go:3058 IsExclusivelyTypeOnlyImportOrExport
pub fn is_exclusively_type_only_import_or_export(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ExportDeclaration => {
            return node.is_type_only(ast);
        }
        SyntaxKind::ImportDeclaration => {
            let import_clause = node.import_clause(ast);
            if import_clause.is_some() {
                return import_clause.is_type_only(ast);
            }
        }
        SyntaxKind::JsDocImportTag => {
            let import_clause = node.import_clause(ast);
            if import_clause.is_some() {
                return import_clause.is_type_only(ast);
            }
        }
        _ => {}
    }
    false
}

// Go: ast/utilities.go:3074 GetClassLikeDeclarationOfSymbol
pub fn get_class_like_declaration_of_symbol(
    ast: &Ast,
    symbols: &SymbolArena,
    symbol: SymbolId,
) -> Node {
    symbols
        .sym(symbol)
        .declarations
        .iter()
        .copied()
        .find(|&d| is_class_like(ast, d))
        .unwrap_or(Node::NIL)
}

// Go: ast/utilities.go:3078 IsCallLikeExpression
pub fn is_call_like_expression(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::CallExpression
        | SyntaxKind::NewExpression
        | SyntaxKind::TaggedTemplateExpression
        | SyntaxKind::Decorator => true,
        SyntaxKind::BinaryExpression => {
            node.operator_token(ast).kind(ast) == SyntaxKind::InstanceOfKeyword
        }
        _ => false,
    }
}

// Go: ast/utilities.go:3097 IsCallLikeOrFunctionLikeExpression
pub fn is_call_like_or_function_like_expression(ast: &Ast, node: Node) -> bool {
    is_call_like_expression(ast, node) || is_function_expression_or_arrow_function(ast, node)
}

// Go: ast/utilities.go:3101 NodeHasKind
pub fn node_has_kind(ast: &Ast, node: Node, kind: SyntaxKind) -> bool {
    if node.is_nil() {
        return false;
    }
    node.kind(ast) == kind
}

// Go: ast/utilities.go:3108 IsContextualKeyword
pub fn is_contextual_keyword(token: SyntaxKind) -> bool {
    // PORT: compare discriminants; crate::astdata::SyntaxKind does not derive Ord.
    SyntaxKind::FIRST_CONTEXTUAL_KEYWORD as u16 <= token as u16
        && token as u16 <= SyntaxKind::LAST_CONTEXTUAL_KEYWORD as u16
}

// Go: ast/utilities.go:3112 IsThisInTypeQuery
pub fn is_this_in_type_query(ast: &Ast, node: Node) -> bool {
    if !is_this_identifier(ast, node) {
        return false;
    }
    // PERF: noderef1 G1. The parents are read through views (`NodeRef`).
    let mut node = NodeRef::new(ast, node);
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::QualifiedName && parent.node().left(ast) == node.node() {
        node = parent;
        parent = node.parent(ast);
    }
    parent.kind(ast) == SyntaxKind::TypeQuery
}

// Go: ast/utilities.go:3123 IsLet
// Gets whether a bound `VariableDeclaration` or `VariableDeclarationList` is part of a `let` declaration.
pub fn is_let(ast: &Ast, node: Node) -> bool {
    (get_combined_node_flags(ast, node) & NodeFlags::BLOCK_SCOPED) == NodeFlags::LET
}

// Go: ast/utilities.go:3127 IsClassMemberModifier
pub fn is_class_member_modifier(token: SyntaxKind) -> bool {
    is_parameter_property_modifier(token)
        || token == SyntaxKind::StaticKeyword
        || token == SyntaxKind::OverrideKeyword
        || token == SyntaxKind::AccessorKeyword
}

// Go: ast/utilities.go:3132 IsParameterPropertyModifier
pub fn is_parameter_property_modifier(kind: SyntaxKind) -> bool {
    modifier_to_flag(kind).intersects(ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
}

// Go: ast/utilities.go:3136 ForEachChildAndJSDoc
// PORT: Go `Visitor` (`func(*Node) bool`) -> `&mut dyn FnMut(Node) -> bool`.
// `visitNodes` is inlined as a loop over `node.js_doc(file)`.
pub fn for_each_child_and_js_doc(
    ast: &'static Ast,
    node: Node,
    source_file: Node,
    v: &mut dyn FnMut(Node) -> bool,
) -> bool {
    for js_doc in node.js_doc(ast, source_file).iter() {
        if v(js_doc) {
            return true;
        }
    }
    node.for_each_child(ast, v)
}

// Go: ast/utilities.go:3143 HasTypeArguments
pub fn has_type_arguments(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression
            | SyntaxKind::TypeReference
            | SyntaxKind::ExpressionWithTypeArguments
            | SyntaxKind::ImportType
            | SyntaxKind::TypeQuery
    )
}

// Go: ast/utilities.go:3153 IsTypeReferenceType
pub fn is_type_reference_type(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::TypeReference
        || node.kind(ast) == SyntaxKind::ExpressionWithTypeArguments
}

// Go: ast/utilities.go:3157 IsVariableLike
pub fn is_variable_like(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::BindingElement
            | SyntaxKind::EnumMember
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::VariableDeclaration
    )
}

// Go: ast/utilities.go:3166 HasInitializer
pub fn has_initializer(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::BindingElement
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::EnumMember
        | SyntaxKind::ForStatement
        | SyntaxKind::ForInStatement
        | SyntaxKind::ForOfStatement => node.initializer(ast).is_some(),
        _ => false,
    }
}

// Go: ast/utilities.go:3177 IsVariableParameterOrProperty
pub fn is_variable_parameter_or_property(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertySignature
            | SyntaxKind::PropertyDeclaration
    )
}

// PORT: Go `node.FunctionLikeData() != nil`. These are exactly the node kinds
// whose Go data embeds `FunctionLikeBase` (directly, through
// `FunctionLikeWithBodyBase`, `AccessorDeclarationBase` or
// `FunctionOrConstructorTypeNodeBase`). For them Go `node.Type()` returns
// `FunctionLikeData().Type`.
fn has_function_like_data_p4(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::FunctionDeclaration
            | SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature
            | SyntaxKind::Constructor
            | SyntaxKind::IndexSignature
            | SyntaxKind::MethodSignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::FunctionType
            | SyntaxKind::ConstructorType
            | SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::JsDocSignature
    )
}

// Go: ast/utilities.go:3186 GetTypeAnnotationNode
pub fn get_type_annotation_node(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::PropertySignature
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::TypePredicate
        | SyntaxKind::ParenthesizedType
        | SyntaxKind::TypeOperator
        | SyntaxKind::MappedType
        | SyntaxKind::TypeAssertionExpression
        | SyntaxKind::AsExpression
        | SyntaxKind::SatisfiesExpression
        | SyntaxKind::TypeAliasDeclaration
        | SyntaxKind::NamedTupleMember
        | SyntaxKind::OptionalType
        | SyntaxKind::RestType
        | SyntaxKind::TemplateLiteralTypeSpan
        | SyntaxKind::JsDocTypeExpression
        | SyntaxKind::JsDocParameterTag
        | SyntaxKind::JsDocPropertyTag
        | SyntaxKind::JsDocNullableType
        | SyntaxKind::JsDocNonNullableType
        | SyntaxKind::JsDocOptionalType => node.type_(ast),
        _ => {
            if has_function_like_data_p4(ast, node) {
                // Go: funcLike.Type
                return node.type_(ast);
            }
            Node::NIL
        }
    }
}

// Go: ast/utilities.go:3203 IsObjectTypeDeclaration
pub fn is_object_type_declaration(ast: &Ast, node: Node) -> bool {
    is_class_like(ast, node)
        || is_interface_declaration(ast, node)
        || is_type_literal_node(ast, node)
}

// Go: ast/utilities.go:3207 IsClassOrTypeElement
pub fn is_class_or_type_element(ast: &Ast, node: Node) -> bool {
    is_class_element(ast, node) || is_type_element(ast, node)
}

// Go: ast/utilities.go:3211 GetClassExtendsHeritageElement
pub fn get_class_extends_heritage_element(ast: &Ast, node: Node) -> Node {
    let heritage_elements = get_heritage_elements(ast, node, SyntaxKind::ExtendsKeyword);
    if heritage_elements.len() > 0 {
        return heritage_elements[0];
    }
    Node::NIL
}

// Go: ast/utilities.go:3219 IsTypeKeywordToken
pub fn is_type_keyword_token(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::TypeKeyword
}

// Go: ast/utilities.go:3224 IsJSDocSingleCommentNodeList
// See `IsJSDocSingleCommentNode`.
pub fn is_js_doc_single_comment_node_list(ast: &Ast, node_list: NodeList) -> bool {
    if node_list.is_nil() || node_list.nodes(ast).len() == 0 {
        return false;
    }
    let parent = node_list.nodes(ast).get(0).parent(ast);
    if parent.is_nil() {
        return false;
    }
    // PORT: Go compares `*NodeList` pointers (`nodeList == parent.CommentList()`).
    // A node belongs to exactly one list, so the lists are the same list iff
    // both are non-nil and share the same first node handle.
    is_js_doc_single_comment_node(ast, parent) && {
        let comment_list = parent.comment_list(ast);
        !comment_list.is_nil() && comment_list.nodes(ast).get(0) == node_list.nodes(ast).get(0)
    }
}

// Go: ast/utilities.go:3236 IsJSDocSingleCommentNodeComment
// See `IsJSDocSingleCommentNode`.
pub fn is_js_doc_single_comment_node_comment(ast: &Ast, node: Node) -> bool {
    if node.is_nil() || node.parent(ast).is_nil() {
        return false;
    }
    is_js_doc_single_comment_node(ast, node.parent(ast))
        && node == node.parent(ast).comment_list(ast).nodes(ast).get(0)
}

// Go: ast/utilities.go:3245 IsJSDocSingleCommentNode
// In Strada, if a JSDoc node has a single comment, that comment is represented as a string property
// as a simplification, and therefore that comment is not visited by `forEachChild`.
pub fn is_js_doc_single_comment_node(ast: &Ast, node: Node) -> bool {
    has_comment(node.kind(ast))
        && !node.comment_list(ast).is_nil()
        && node.comment_list(ast).nodes(ast).len() == 1
}

// Go: ast/utilities.go:3249 IsValidTypeOnlyAliasUseSite
pub fn is_valid_type_only_alias_use_site(ast: &Ast, use_site: Node) -> bool {
    use_site
        .flags(ast)
        .intersects(NodeFlags::AMBIENT | NodeFlags::JS_DOC)
        || is_part_of_type_query(ast, use_site)
        || is_identifier_in_non_emitting_heritage_clause(ast, use_site)
        || is_part_of_possibly_valid_type_or_abstract_computed_property_name(ast, use_site)
        || !(is_expression_node(ast, use_site)
            || is_shorthand_property_name_use_site(ast, use_site))
}

// Go: ast/utilities.go:3257 isIdentifierInNonEmittingHeritageClause
pub fn is_identifier_in_non_emitting_heritage_clause(ast: &Ast, node: Node) -> bool {
    if !is_identifier(ast, node) {
        return false;
    }
    let mut parent = node.parent(ast);
    while is_property_access_expression(ast, parent)
        || is_expression_with_type_arguments(ast, parent)
    {
        parent = parent.parent(ast);
    }
    is_heritage_clause(ast, parent)
        && (parent.token(ast) == SyntaxKind::ImplementsKeyword
            || is_interface_declaration(ast, parent.parent(ast)))
}

// Go: ast/utilities.go:3268 isPartOfPossiblyValidTypeOrAbstractComputedPropertyName
pub fn is_part_of_possibly_valid_type_or_abstract_computed_property_name(
    ast: &Ast,
    node: Node,
) -> bool {
    let mut node = node;
    while node_kind_is(
        ast,
        node,
        &[SyntaxKind::Identifier, SyntaxKind::PropertyAccessExpression],
    ) {
        node = node.parent(ast);
    }
    if node.kind(ast) != SyntaxKind::ComputedPropertyName {
        return false;
    }
    if has_syntactic_modifier(ast, node.parent(ast), ModifierFlags::ABSTRACT) {
        return true;
    }
    node_kind_is(
        ast,
        node.parent(ast).parent(ast),
        &[SyntaxKind::InterfaceDeclaration, SyntaxKind::TypeLiteral],
    )
}

// Go: ast/utilities.go:3281 isShorthandPropertyNameUseSite
pub fn is_shorthand_property_name_use_site(ast: &Ast, use_site: Node) -> bool {
    is_identifier(ast, use_site)
        && is_shorthand_property_assignment(ast, use_site.parent(ast))
        && use_site.parent(ast).name(ast) == use_site
}

// Go: ast/utilities.go:3285 GetPropertyNameForPropertyNameNode
pub fn get_property_name_for_property_name_node(ast: &Ast, name: Node) -> String {
    property_name_text(ast, name).into_owned()
}

// Go: ast/utilities.go:3285 GetPropertyNameForPropertyNameNode
// Same logic, but it does not allocate. Node texts are `&'static str`, so
// only the minus-signed numeric name (`[-1]`) needs a new String. Hot
// callers (getLiteralTypeFromPropertyName) use this to skip a String per call.
pub fn property_name_text(ast: &Ast, name: Node) -> Cow<'static, str> {
    match name.kind(ast) {
        SyntaxKind::Identifier
        | SyntaxKind::PrivateIdentifier
        | SyntaxKind::StringLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral
        | SyntaxKind::NumericLiteral
        | SyntaxKind::BigIntLiteral => {
            return Cow::Borrowed(name.text(ast));
        }
        SyntaxKind::ComputedPropertyName => {
            let name_expression = name.expression(ast);
            if is_string_or_numeric_literal_like(ast, name_expression) {
                return Cow::Borrowed(name_expression.text(ast));
            }
            if is_signed_numeric_literal(ast, name_expression) {
                let text = name_expression.operand(ast).text(ast);
                if name_expression.operator(ast) == SyntaxKind::MinusToken {
                    return Cow::Owned(format!("-{text}"));
                }
                return Cow::Borrowed(text);
            }
            return Cow::Borrowed(INTERNAL_SYMBOL_NAME_MISSING);
        }
        _ => {}
    }
    panic!("Unhandled case in getPropertyNameForPropertyNameNode")
}

// Go: ast/utilities.go:3311 IsEmittableImport
pub fn is_emittable_import(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ImportDeclaration => {
            node.import_clause(ast).is_some() && !node.import_clause(ast).is_type_only(ast)
        }
        SyntaxKind::ExportDeclaration | SyntaxKind::ImportEqualsDeclaration => {
            !node.is_type_only(ast)
        }
        SyntaxKind::CallExpression => is_import_call(ast, node),
        _ => false,
    }
}

// Go: ast/utilities.go:3354 IsStringTextContainingNode
pub fn is_string_text_containing_node(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::StringLiteral || is_template_literal_kind(node.kind(ast))
}

// Go: ast/utilities.go:3358 IsTemplateLiteralKind
pub fn is_template_literal_kind(kind: SyntaxKind) -> bool {
    // PORT: compare discriminants; crate::astdata::SyntaxKind does not derive Ord.
    SyntaxKind::FIRST_TEMPLATE_TOKEN as u16 <= kind as u16
        && kind as u16 <= SyntaxKind::LAST_TEMPLATE_TOKEN as u16
}

// Go: ast/utilities.go:3362 IsTemplateLiteralToken
pub fn is_template_literal_token(ast: &Ast, node: Node) -> bool {
    is_template_literal_kind(node.kind(ast))
}

// Go: ast/utilities.go:3366 GetExternalModuleImportEqualsDeclarationExpression
pub fn get_external_module_import_equals_declaration_expression(ast: &Ast, node: Node) -> Node {
    debug_assert!(is_external_module_import_equals_declaration(ast, node));
    node.module_reference(ast).expression(ast)
}

// Go: ast/utilities.go:3371 CreateModifiersFromModifierFlags
pub fn create_modifiers_from_modifier_flags(
    flags: ModifierFlags,
    create_modifier: &mut dyn FnMut(SyntaxKind) -> Node,
) -> Vec<Node> {
    let mut result: Vec<Node> = Vec::new();
    if flags.intersects(ModifierFlags::EXPORT) {
        result.push(create_modifier(SyntaxKind::ExportKeyword));
    }
    if flags.intersects(ModifierFlags::AMBIENT) {
        result.push(create_modifier(SyntaxKind::DeclareKeyword));
    }
    if flags.intersects(ModifierFlags::DEFAULT) {
        result.push(create_modifier(SyntaxKind::DefaultKeyword));
    }
    if flags.intersects(ModifierFlags::CONST) {
        result.push(create_modifier(SyntaxKind::ConstKeyword));
    }
    if flags.intersects(ModifierFlags::PUBLIC) {
        result.push(create_modifier(SyntaxKind::PublicKeyword));
    }
    if flags.intersects(ModifierFlags::PRIVATE) {
        result.push(create_modifier(SyntaxKind::PrivateKeyword));
    }
    if flags.intersects(ModifierFlags::PROTECTED) {
        result.push(create_modifier(SyntaxKind::ProtectedKeyword));
    }
    if flags.intersects(ModifierFlags::ABSTRACT) {
        result.push(create_modifier(SyntaxKind::AbstractKeyword));
    }
    if flags.intersects(ModifierFlags::STATIC) {
        result.push(create_modifier(SyntaxKind::StaticKeyword));
    }
    if flags.intersects(ModifierFlags::OVERRIDE) {
        result.push(create_modifier(SyntaxKind::OverrideKeyword));
    }
    if flags.intersects(ModifierFlags::READONLY) {
        result.push(create_modifier(SyntaxKind::ReadonlyKeyword));
    }
    if flags.intersects(ModifierFlags::ACCESSOR) {
        result.push(create_modifier(SyntaxKind::AccessorKeyword));
    }
    if flags.intersects(ModifierFlags::ASYNC) {
        result.push(create_modifier(SyntaxKind::AsyncKeyword));
    }
    if flags.intersects(ModifierFlags::IN) {
        result.push(create_modifier(SyntaxKind::InKeyword));
    }
    if flags.intersects(ModifierFlags::OUT) {
        result.push(create_modifier(SyntaxKind::OutKeyword));
    }
    result
}

// Go: ast/utilities.go:3421 GetThisParameter
pub fn get_this_parameter(ast: &Ast, signature: Node) -> Node {
    // callback tags do not currently support this parameters
    if signature.parameters(ast).len() != 0 {
        let this_parameter = signature.parameters(ast).get(0);
        if is_this_parameter(ast, this_parameter) {
            return this_parameter;
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:3432 ReplaceModifiers
pub fn replace_modifiers(
    ast: &Ast,
    factory: &NodeFactory,
    node: Node,
    modifier_array: ModifierList,
) -> Node {
    match node.kind(ast) {
        SyntaxKind::TypeParameter => {
            return factory.update_type_parameter_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.constraint(ast),
                node.expression(ast),
                node.default_type(ast),
            );
        }
        SyntaxKind::Parameter => {
            return factory.update_parameter_declaration(
                node,
                modifier_array,
                node.dot_dot_dot_token(ast),
                node.name(ast),
                node.question_token(ast),
                node.type_(ast),
                node.initializer(ast),
            );
        }
        SyntaxKind::ConstructorType => {
            return factory.update_constructor_type_node(
                node,
                modifier_array,
                node.type_parameter_list(ast),
                node.parameter_list(ast),
                node.type_(ast),
            );
        }
        SyntaxKind::PropertySignature => {
            return factory.update_property_signature_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.postfix_token(ast),
                node.type_(ast),
                node.initializer(ast),
            );
        }
        SyntaxKind::PropertyDeclaration => {
            return factory.update_property_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.postfix_token(ast),
                node.type_(ast),
                node.initializer(ast),
            );
        }
        SyntaxKind::MethodSignature => {
            return factory.update_method_signature_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.postfix_token(ast),
                node.type_parameter_list(ast),
                node.parameter_list(ast),
                node.type_(ast),
            );
        }
        SyntaxKind::MethodDeclaration => {
            return factory.update_method_declaration(
                node,
                modifier_array,
                node.asterisk_token(ast),
                node.name(ast),
                node.postfix_token(ast),
                node.type_parameter_list(ast),
                node.parameter_list(ast),
                node.type_(ast),
                node.body(ast),
            );
        }
        SyntaxKind::Constructor => {
            return factory.update_constructor_declaration(
                node,
                modifier_array,
                node.type_parameter_list(ast),
                node.parameter_list(ast),
                node.type_(ast),
                node.body(ast),
            );
        }
        SyntaxKind::GetAccessor => {
            return factory.update_get_accessor_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.type_parameter_list(ast),
                node.parameter_list(ast),
                node.type_(ast),
                node.body(ast),
            );
        }
        SyntaxKind::SetAccessor => {
            return factory.update_set_accessor_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.type_parameter_list(ast),
                node.parameter_list(ast),
                node.type_(ast),
                node.body(ast),
            );
        }
        SyntaxKind::IndexSignature => {
            return factory.update_index_signature_declaration(
                node,
                modifier_array,
                node.parameter_list(ast),
                node.type_(ast),
            );
        }
        SyntaxKind::FunctionExpression => {
            return factory.update_function_expression(
                node,
                modifier_array,
                node.asterisk_token(ast),
                node.name(ast),
                node.type_parameter_list(ast),
                node.parameter_list(ast),
                node.type_(ast),
                node.body(ast),
            );
        }
        SyntaxKind::ArrowFunction => {
            return factory.update_arrow_function(
                node,
                modifier_array,
                node.type_parameter_list(ast),
                node.parameter_list(ast),
                node.type_(ast),
                node.equals_greater_than_token(ast),
                node.body(ast),
            );
        }
        SyntaxKind::ClassExpression => {
            return factory.update_class_expression(
                node,
                modifier_array,
                node.name(ast),
                node.type_parameter_list(ast),
                node.heritage_clauses(ast),
                node.member_list(ast),
            );
        }
        SyntaxKind::VariableStatement => {
            return factory.update_variable_statement(
                node,
                modifier_array,
                node.declaration_list(ast),
            );
        }
        SyntaxKind::FunctionDeclaration => {
            return factory.update_function_declaration(
                node,
                modifier_array,
                node.asterisk_token(ast),
                node.name(ast),
                node.type_parameter_list(ast),
                node.parameter_list(ast),
                node.type_(ast),
                node.body(ast),
            );
        }
        SyntaxKind::ClassDeclaration => {
            return factory.update_class_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.type_parameter_list(ast),
                node.heritage_clauses(ast),
                node.member_list(ast),
            );
        }
        SyntaxKind::InterfaceDeclaration => {
            return factory.update_interface_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.type_parameter_list(ast),
                node.heritage_clauses(ast),
                node.member_list(ast),
            );
        }
        SyntaxKind::TypeAliasDeclaration => {
            return factory.update_type_alias_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.type_parameter_list(ast),
                node.type_(ast),
            );
        }
        SyntaxKind::EnumDeclaration => {
            return factory.update_enum_declaration(
                node,
                modifier_array,
                node.name(ast),
                node.member_list(ast),
            );
        }
        SyntaxKind::ModuleDeclaration => {
            return factory.update_module_declaration(
                node,
                modifier_array,
                node.keyword(ast),
                node.name(ast),
                node.attributes(ast),
                node.body(ast),
            );
        }
        SyntaxKind::ImportEqualsDeclaration => {
            return factory.update_import_equals_declaration(
                node,
                modifier_array,
                node.is_type_only(ast),
                node.name(ast),
                node.module_reference(ast),
            );
        }
        SyntaxKind::ImportDeclaration => {
            return factory.update_import_declaration(
                node,
                modifier_array,
                node.import_clause(ast),
                node.module_specifier(ast),
                node.attributes(ast),
            );
        }
        SyntaxKind::ExportAssignment => {
            return factory.update_export_assignment(
                node,
                modifier_array,
                node.is_export_equals(ast),
                node.expression(ast),
            );
        }
        SyntaxKind::ExportDeclaration => {
            return factory.update_export_declaration(
                node,
                modifier_array,
                node.is_type_only(ast),
                node.export_clause(ast),
                node.module_specifier(ast),
                node.attributes(ast),
            );
        }
        _ => {}
    }
    panic!(
        "Node that does not have modifiers tried to have modifier replaced: {}",
        node.kind(ast) as i32
    )
}

// Go: ast/utilities.go:3670 IsLateVisibilityPaintedStatement
pub fn is_late_visibility_painted_statement(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ImportDeclaration
            | SyntaxKind::ImportEqualsDeclaration
            | SyntaxKind::VariableStatement
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::EnumDeclaration
    )
}

// Go: ast/utilities.go:3689 IsExternalModuleAugmentation
pub fn is_external_module_augmentation(ast: &Ast, node: Node) -> bool {
    is_ambient_module(ast, node) && is_module_augmentation_external(ast, node)
}

// Go: ast/utilities.go:3693 GetSourceFileOfModule
pub fn get_source_file_of_module(ast: &Ast, symbols: &SymbolArena, module: SymbolId) -> Node {
    let mut declaration = symbols.sym(module).value_declaration;
    if declaration.is_nil() {
        declaration = get_non_augmentation_declaration(ast, symbols, module);
    }
    get_source_file_of_node(ast, declaration)
}

// Go: ast/utilities.go:3701 GetNonAugmentationDeclaration
pub fn get_non_augmentation_declaration(
    ast: &Ast,
    symbols: &SymbolArena,
    symbol: SymbolId,
) -> Node {
    symbols
        .sym(symbol)
        .declarations
        .iter()
        .copied()
        .find(|&d| {
            !is_external_module_augmentation(ast, d) && !is_global_scope_augmentation(ast, d)
        })
        .unwrap_or(Node::NIL)
}

// Go: ast/utilities.go:3707 IsTypeDeclaration
pub fn is_type_declaration(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::TypeParameter
        | SyntaxKind::ClassDeclaration
        | SyntaxKind::InterfaceDeclaration
        | SyntaxKind::TypeAliasDeclaration
        | SyntaxKind::EnumDeclaration => true,
        SyntaxKind::ImportClause => node.is_type_only(ast) && node.name(ast).is_some(),
        SyntaxKind::ImportSpecifier | SyntaxKind::ExportSpecifier => {
            node.parent(ast).parent(ast).is_type_only(ast)
        }
        _ => false,
    }
}

// Go: ast/utilities.go:3720 IsTypeDeclarationName
pub fn is_type_declaration_name(ast: &Ast, name: Node) -> bool {
    name.kind(ast) == SyntaxKind::Identifier
        && is_type_declaration(ast, name.parent(ast))
        && get_name_of_declaration(ast, name.parent(ast)) == name
}

// Go: ast/utilities.go:3726 IsRightSideOfPropertyAccess
pub fn is_right_side_of_property_access(ast: &Ast, node: Node) -> bool {
    node.parent(ast).kind(ast) == SyntaxKind::PropertyAccessExpression
        && node.parent(ast).name(ast) == node
}

// Go: ast/utilities.go:3730 IsArgumentExpressionOfElementAccess
pub fn is_argument_expression_of_element_access(ast: &Ast, node: Node) -> bool {
    node.parent(ast).is_some()
        && node.parent(ast).kind(ast) == SyntaxKind::ElementAccessExpression
        && node.parent(ast).argument_expression(ast) == node
}

// Go: ast/utilities.go:3734 ClimbPastPropertyAccess
pub fn climb_past_property_access(ast: &Ast, node: Node) -> Node {
    if is_right_side_of_property_access(ast, node) {
        return node.parent(ast);
    }
    node
}

// Go: ast/utilities.go:3741 climbPastPropertyOrElementAccess
pub fn climb_past_property_or_element_access(ast: &Ast, node: Node) -> Node {
    if is_right_side_of_property_access(ast, node)
        || is_argument_expression_of_element_access(ast, node)
    {
        return node.parent(ast);
    }
    node
}

// Go: ast/utilities.go:3748 selectExpressionOfCallOrNewExpressionOrDecorator
pub fn select_expression_of_call_or_new_expression_or_decorator(ast: &Ast, node: Node) -> Node {
    if is_call_expression(ast, node) || is_new_expression(ast, node) || is_decorator(ast, node) {
        return node.expression(ast);
    }
    Node::NIL
}

// Go: ast/utilities.go:3755 selectTagOfTaggedTemplateExpression
pub fn select_tag_of_tagged_template_expression(ast: &Ast, node: Node) -> Node {
    if is_tagged_template_expression(ast, node) {
        return node.tag(ast);
    }
    Node::NIL
}

// Go: ast/utilities.go:3769 IsCallExpressionTarget
pub fn is_call_expression_target(
    ast: &Ast,
    node: Node,
    include_element_access: bool,
    skip_past_outer_expressions: bool,
) -> bool {
    is_callee_worker(
        ast,
        node,
        is_call_expression,
        select_expression_of_call_or_new_expression_or_decorator,
        include_element_access,
        skip_past_outer_expressions,
    )
}
