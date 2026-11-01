//! Go `internal/ast/utilities.go` lines 1806-2728.

use crate::gostd::slices::go_ptr_slice_grow;
use crate::prelude::*;

// Go: ast/utilities.go:1913 GetSuperContainer
pub fn get_super_container(ast: &Ast, node: Node, stop_on_functions: bool) -> Node {
    let mut node = node.parent(ast);
    while node.is_some() {
        match node.kind(ast) {
            SyntaxKind::ComputedPropertyName => {
                node = node.parent(ast);
            }
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction => {
                if stop_on_functions {
                    return node;
                }
                // Go `continue`: falls through to the loop post statement.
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
                if node.parent(ast).kind(ast) == SyntaxKind::Parameter
                    && is_class_element(ast, node.parent(ast).parent(ast))
                {
                    // If the decorator's parent is a ParameterDeclaration, we resolve the this container from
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
        node = node.parent(ast);
    }
    Node::NIL
}

// Go: ast/utilities.go:1941 GetImmediatelyInvokedFunctionExpression
pub fn get_immediately_invoked_function_expression(ast: &Ast, fn_: Node) -> Node {
    if is_function_expression_or_arrow_function(ast, fn_) {
        let mut prev = fn_;
        let mut parent = fn_.parent(ast);
        while is_parenthesized_expression(ast, parent) {
            prev = parent;
            parent = parent.parent(ast);
        }
        if is_call_expression(ast, parent) && parent.expression(ast) == prev {
            return parent;
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:1956 IsEnumConst
pub fn is_enum_const(ast: &Ast, node: Node) -> bool {
    get_combined_modifier_flags(ast, node).intersects(ModifierFlags::CONST)
}

// Go: ast/utilities.go:1960 ExpressionIsAlias
pub fn expression_is_alias(ast: &Ast, node: Node) -> bool {
    is_entity_name_expression(ast, node) || is_class_expression(ast, node)
}

// Go: ast/utilities.go:1964 IsInstanceOfExpression
pub fn is_instance_of_expression(ast: &Ast, node: Node) -> bool {
    is_binary_expression(ast, node)
        && node.operator_token(ast).kind(ast) == SyntaxKind::InstanceOfKeyword
}

// Go: ast/utilities.go:1968 IsAnyImportOrReExport
pub fn is_any_import_or_re_export(ast: &Ast, node: Node) -> bool {
    is_any_import_syntax(ast, node) || is_export_declaration(ast, node)
}

// Go: ast/utilities.go:1979 IsAnyImportSyntax
pub fn is_any_import_syntax(ast: &Ast, node: Node) -> bool {
    node_kind_is(
        ast,
        node,
        &[
            SyntaxKind::ImportDeclaration,
            SyntaxKind::ImportEqualsDeclaration,
        ],
    )
}

// Go: ast/utilities.go:1983 IsJsonSourceFile
pub fn is_json_source_file(ast: &Ast, file: Node) -> bool {
    with_source_file_info(ast, file, |info| info.script_kind == ScriptKind::JSON)
}

// Go: ast/utilities.go:1987 IsInJsonFile
pub fn is_in_json_file(ast: &Ast, node: Node) -> bool {
    node.flags(ast).intersects(NodeFlags::JSON_FILE)
}

// Go: ast/utilities.go:1991 GetExternalModuleName
pub fn get_external_module_name(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration => {
            return node.module_specifier(ast);
        }
        SyntaxKind::ImportEqualsDeclaration => {
            if node.module_reference(ast).kind(ast) == SyntaxKind::ExternalModuleReference {
                return node.module_reference(ast).expression(ast);
            }
            return Node::NIL;
        }
        SyntaxKind::ImportType => {
            return get_import_type_node_literal(ast, node);
        }
        SyntaxKind::CallExpression => {
            // Go core.FirstOrNil(node.Arguments())
            let args = node.arguments(ast);
            if args.is_empty() {
                return Node::NIL;
            }
            return args.get(0);
        }
        SyntaxKind::ModuleDeclaration => {
            if is_string_literal(ast, node.name(ast)) {
                return node.name(ast);
            }
            return Node::NIL;
        }
        _ => {}
    }
    panic!("Unhandled case in getExternalModuleName")
}

// Go: ast/utilities.go:2013 HasImportAttributes (ts#63931)
pub fn has_import_attributes(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration | SyntaxKind::ImportType
    )
}

// Go: ast/utilities.go:2021 GetImportAttributes
pub fn get_import_attributes(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::ImportDeclaration => {
            return node.attributes(ast);
        }
        SyntaxKind::ExportDeclaration => {
            return node.attributes(ast);
        }
        SyntaxKind::ImportType => {
            return node.attributes(ast);
        }
        _ => {}
    }
    panic!(
        "Unhandled case in getImportAttributes: {:?}",
        node.kind(ast)
    )
}

// Go: ast/utilities.go:2033 getImportTypeNodeLiteral
pub fn get_import_type_node_literal(ast: &Ast, node: Node) -> Node {
    if is_import_type_node(ast, node) {
        let argument = node.argument(ast);
        if is_literal_type_node(ast, argument) {
            let literal = argument.literal(ast);
            if is_string_literal(ast, literal) {
                return literal;
            }
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:2046 IsExpressionNode
pub fn is_expression_node(ast: &Ast, node: Node) -> bool {
    is_expression_node_ref(ast, NodeRef::new(ast, node))
}

/// The kind test of Go `IsJSDocLinkLike` (`is_js_doc_link_like`).
#[inline]
fn is_js_doc_link_like_kind(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::JsDocLink | SyntaxKind::JsDocLinkCode | SyntaxKind::JsDocLinkPlain
    )
}

/// `is_expression_node` on the view of the node.
// PERF: noderef1 G1. The node and its parents are read through views
// (`NodeRef`): one block lookup per node, not one per field read.
pub fn is_expression_node_ref(ast: &Ast, node: NodeRef) -> bool {
    match node.kind(ast) {
        SyntaxKind::SuperKeyword
        | SyntaxKind::NullKeyword
        | SyntaxKind::TrueKeyword
        | SyntaxKind::FalseKeyword
        | SyntaxKind::RegularExpressionLiteral
        | SyntaxKind::ArrayLiteralExpression
        | SyntaxKind::ObjectLiteralExpression
        | SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ElementAccessExpression
        | SyntaxKind::CallExpression
        | SyntaxKind::NewExpression
        | SyntaxKind::TaggedTemplateExpression
        | SyntaxKind::AsExpression
        | SyntaxKind::TypeAssertionExpression
        | SyntaxKind::SatisfiesExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::ParenthesizedExpression
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ClassExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::VoidExpression
        | SyntaxKind::DeleteExpression
        | SyntaxKind::TypeOfExpression
        | SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::BinaryExpression
        | SyntaxKind::ConditionalExpression
        | SyntaxKind::SpreadElement
        | SyntaxKind::TemplateExpression
        | SyntaxKind::OmittedExpression
        | SyntaxKind::YieldExpression
        | SyntaxKind::AwaitExpression => true,
        SyntaxKind::MetaProperty => {
            // `import.<phase>` in `import.<phase>(...)` is not an expression
            let parent = node.parent(ast);
            !is_import_call(ast, parent.node()) || parent.expression(ast) != node.node()
        }
        SyntaxKind::ExpressionWithTypeArguments => {
            node.parent(ast).kind(ast) != SyntaxKind::HeritageClause
        }
        SyntaxKind::QualifiedName => {
            let mut node = node;
            let mut parent = node.parent(ast);
            while parent.kind(ast) == SyntaxKind::QualifiedName {
                node = parent;
                parent = node.parent(ast);
            }
            let parent_kind = parent.kind(ast);
            parent_kind == SyntaxKind::TypeQuery
                || is_js_doc_link_like_kind(parent_kind)
                || parent_kind == SyntaxKind::JsDocNameReference
        }
        SyntaxKind::PrivateIdentifier => {
            let parent = node.parent(ast);
            parent.kind(ast) == SyntaxKind::BinaryExpression
                && parent.node().left(ast) == node.node()
                && parent.node().operator_token(ast).kind(ast) == SyntaxKind::InKeyword
        }
        SyntaxKind::Identifier => {
            let parent = node.parent(ast);
            let parent_kind = parent.kind(ast);
            if parent_kind == SyntaxKind::TypeQuery
                || is_js_doc_link_like_kind(parent_kind)
                || parent_kind == SyntaxKind::JsDocNameReference
            {
                return true;
            }
            // Go `fallthrough` into the literal case.
            is_in_expression_context_of(ast, node.node(), parent)
        }
        SyntaxKind::NumericLiteral
        | SyntaxKind::BigIntLiteral
        | SyntaxKind::StringLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral
        | SyntaxKind::ThisKeyword => {
            is_in_expression_context_of(ast, node.node(), node.parent(ast))
        }
        _ => false,
    }
}

// Go: ast/utilities.go:2081 IsInExpressionContext
pub fn is_in_expression_context(ast: &Ast, node: Node) -> bool {
    is_in_expression_context_of(ast, node, NodeRef::new(ast, node).parent(ast))
}

/// `is_in_expression_context(node)`, where `parent` is the view of the
/// parent of `node`.
pub fn is_in_expression_context_of(ast: &Ast, node: Node, parent: NodeRef) -> bool {
    match parent.kind(ast) {
        SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::PropertySignature
        | SyntaxKind::EnumMember
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::BindingElement => parent.initializer(ast) == node,
        SyntaxKind::ExpressionStatement
        | SyntaxKind::IfStatement
        | SyntaxKind::DoStatement
        | SyntaxKind::WhileStatement
        | SyntaxKind::ReturnStatement
        | SyntaxKind::WithStatement
        | SyntaxKind::SwitchStatement
        | SyntaxKind::CaseClause
        | SyntaxKind::DefaultClause
        | SyntaxKind::ThrowStatement
        | SyntaxKind::TypeAssertionExpression
        | SyntaxKind::AsExpression
        | SyntaxKind::TemplateSpan
        | SyntaxKind::ComputedPropertyName
        | SyntaxKind::SatisfiesExpression => parent.expression(ast) == node,
        SyntaxKind::ForStatement => {
            let initializer = parent.initializer(ast);
            initializer == node && initializer.kind(ast) != SyntaxKind::VariableDeclarationList
                || parent.node().condition(ast) == node
                || parent.node().incrementor(ast) == node
        }
        SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement => {
            let initializer = parent.initializer(ast);
            initializer == node && initializer.kind(ast) != SyntaxKind::VariableDeclarationList
                || parent.expression(ast) == node
        }
        SyntaxKind::Decorator | SyntaxKind::SpreadAssignment => true,
        SyntaxKind::ExpressionWithTypeArguments => {
            parent.expression(ast) == node && !is_part_of_type_node(ast, parent.node())
        }
        SyntaxKind::ShorthandPropertyAssignment => {
            parent.node().object_assignment_initializer(ast) == node
        }
        SyntaxKind::FunctionExpression | SyntaxKind::ClassExpression => {
            // The name of a function or class expression is a declaration name, not an expression.
            parent.name(ast) != node
        }
        _ => is_expression_node_ref(ast, parent),
    }
}

// Go: ast/utilities.go:2110 IsPartOfTypeNode
// PERF: noderef1 G2. The node and its parents are read through views
// (`NodeRef`): one block lookup for the node, none for a parent in its
// store.
pub fn is_part_of_type_node(ast: &Ast, node: Node) -> bool {
    let node = NodeRef::new(ast, node);
    is_part_of_type_node_of(ast, node, node.kind(ast))
}

/// `is_part_of_type_node` of the view `node` whose kind `kind` the caller
/// has read already.
// PERF: deferbody1. `for_each_yield_expression` reads the kind of each node
// it walks; Go `IsPartOfTypeNode` reads the same `node.Kind` field again,
// which here was one more block lookup and kind load per node.
pub fn is_part_of_type_node_of(ast: &Ast, node: NodeRef, kind: SyntaxKind) -> bool {
    debug_assert_eq!(kind, node.kind(ast));
    if (kind as u16) >= (SyntaxKind::FIRST_TYPE_NODE as u16)
        && (kind as u16) <= (SyntaxKind::LAST_TYPE_NODE as u16)
    {
        return true;
    }
    match kind {
        SyntaxKind::AnyKeyword
        | SyntaxKind::UnknownKeyword
        | SyntaxKind::NumberKeyword
        | SyntaxKind::BigIntKeyword
        | SyntaxKind::StringKeyword
        | SyntaxKind::BooleanKeyword
        | SyntaxKind::SymbolKeyword
        | SyntaxKind::ObjectKeyword
        | SyntaxKind::UndefinedKeyword
        | SyntaxKind::NullKeyword
        | SyntaxKind::NeverKeyword => {
            return true;
        }
        SyntaxKind::VoidKeyword => {
            return node.parent(ast).kind(ast) != SyntaxKind::VoidExpression;
        }
        SyntaxKind::ExpressionWithTypeArguments => {
            return is_part_of_type_expression_with_type_arguments(ast, node.node());
        }
        SyntaxKind::TypeParameter => {
            return matches!(
                node.parent(ast).kind(ast),
                SyntaxKind::MappedType | SyntaxKind::InferType
            );
        }
        SyntaxKind::Identifier => {
            let parent = node.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::QualifiedName if parent.node().right(ast) == node.node() => {
                    return is_part_of_type_node_in_parent_of(
                        ast,
                        parent.node(),
                        parent.parent(ast),
                    );
                }
                SyntaxKind::PropertyAccessExpression if parent.name(ast) == node.node() => {
                    return is_part_of_type_node_in_parent_of(
                        ast,
                        parent.node(),
                        parent.parent(ast),
                    );
                }
                _ => {}
            }
            return is_part_of_type_node_in_parent_of(ast, node.node(), parent);
        }
        SyntaxKind::QualifiedName
        | SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ThisKeyword => {
            return is_part_of_type_node_in_parent_of(ast, node.node(), node.parent(ast));
        }
        _ => {}
    }
    false
}

// Go: ast/utilities.go:2141 isPartOfTypeNodeInParent
pub fn is_part_of_type_node_in_parent(ast: &Ast, node: Node) -> bool {
    is_part_of_type_node_in_parent_of(ast, node, NodeRef::new(ast, node).parent(ast))
}

/// `is_part_of_type_node_in_parent(node)`, where `parent` is the view of
/// the parent of `node`.
fn is_part_of_type_node_in_parent_of(ast: &Ast, node: Node, parent: NodeRef) -> bool {
    let parent_kind = parent.kind(ast);
    if parent_kind == SyntaxKind::TypeQuery {
        return false;
    }
    if parent_kind == SyntaxKind::ImportType {
        return !parent.node().is_type_of(ast);
    }

    // Do not recursively call isPartOfTypeNode on the parent. In the example:
    //
    //     let a: A.B.C;
    //
    // Calling isPartOfTypeNode would consider the qualified name A.B a type node.
    // Only C and A.B.C are type nodes.
    if (parent_kind as u16) >= (SyntaxKind::FIRST_TYPE_NODE as u16)
        && (parent_kind as u16) <= (SyntaxKind::LAST_TYPE_NODE as u16)
    {
        return true;
    }
    match parent_kind {
        SyntaxKind::ExpressionWithTypeArguments => {
            return is_part_of_type_expression_with_type_arguments(ast, parent.node());
        }
        SyntaxKind::TypeParameter => {
            return node == parent.node().constraint(ast);
        }
        SyntaxKind::VariableDeclaration
        | SyntaxKind::Parameter
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::PropertySignature
        | SyntaxKind::FunctionDeclaration
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::Constructor
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::MethodSignature
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor
        | SyntaxKind::CallSignature
        | SyntaxKind::ConstructSignature
        | SyntaxKind::IndexSignature
        | SyntaxKind::TypeAssertionExpression => {
            return node == parent.type_(ast);
        }
        SyntaxKind::CallExpression
        | SyntaxKind::NewExpression
        | SyntaxKind::TaggedTemplateExpression => {
            // PERF: deferbody1. Go `slices.Contains` reads the list in place;
            // `to_vec` made a heap copy of it for each test.
            return parent.node().type_arguments(ast).iter().any(|a| a == node);
        }
        _ => {}
    }
    false
}

// Go: ast/utilities.go:2175 isPartOfTypeExpressionWithTypeArguments
pub fn is_part_of_type_expression_with_type_arguments(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    is_heritage_clause(ast, parent)
        && (!is_class_like(ast, parent.parent(ast))
            || parent.token(ast) == SyntaxKind::ImplementsKeyword)
        || is_js_doc_implements_tag(ast, parent)
        || is_js_doc_augments_tag(ast, parent)
}

// Go: ast/utilities.go:2182 IsJSDocLinkLike
pub fn is_js_doc_link_like(ast: &Ast, node: Node) -> bool {
    node_kind_is(
        ast,
        node,
        &[
            SyntaxKind::JsDocLink,
            SyntaxKind::JsDocLinkCode,
            SyntaxKind::JsDocLinkPlain,
        ],
    )
}

// Go: ast/utilities.go:2186 IsJSDocTag
pub fn is_js_doc_tag(ast: &Ast, node: Node) -> bool {
    (node.kind(ast) as u16) >= (SyntaxKind::FIRST_JS_DOC_TAG_NODE as u16)
        && (node.kind(ast) as u16) <= (SyntaxKind::LAST_JS_DOC_TAG_NODE as u16)
}

// Go: ast/utilities.go:2190 IsSuperCall
pub fn is_super_call(ast: &Ast, node: Node) -> bool {
    is_call_expression(ast, node) && node.expression(ast).kind(ast) == SyntaxKind::SuperKeyword
}

// Go: ast/utilities.go:2194 IsImportCall
// PERF: portonly1 item 5. Go reads `node.Kind`, `Expression()` and `e.Kind`
// as fields. Here the call's kind and expression come from one view of the
// node (`NodeRef`: the kinds and child columns), and `e`'s kind is read once:
// `IsImportPhaseMetaProperty` is false at once unless `e` is a MetaProperty
// (`is_import_meta_property` tests that first).
pub fn is_import_call(ast: &Ast, node: Node) -> bool {
    let node = NodeRef::new(ast, node);
    if node.kind(ast) != SyntaxKind::CallExpression {
        return false;
    }
    let e = node.expression(ast);
    match e.kind(ast) {
        SyntaxKind::ImportKeyword => true,
        SyntaxKind::MetaProperty => is_import_phase_meta_property(ast, e),
        _ => false,
    }
}

// Go: ast/utilities.go:2202 IsImportPhaseMetaProperty (ts#63915)
pub fn is_import_phase_meta_property(ast: &Ast, node: Node) -> bool {
    is_import_defer_meta_property(ast, node) || is_import_source_meta_property(ast, node)
}

// Go: ast/utilities.go:2206 IsImportDeferMetaProperty (ts#63915)
pub fn is_import_defer_meta_property(ast: &Ast, node: Node) -> bool {
    is_import_meta_property(ast, node, "defer")
}

// Go: ast/utilities.go:2210 IsImportSourceMetaProperty (ts#63915)
pub fn is_import_source_meta_property(ast: &Ast, node: Node) -> bool {
    is_import_meta_property(ast, node, "source")
}

// Go: ast/utilities.go:2214 isImportMetaProperty (ts#63915)
fn is_import_meta_property(ast: &Ast, node: Node, name: &str) -> bool {
    is_meta_property(ast, node)
        && node.keyword_token(ast) == SyntaxKind::ImportKeyword
        && node.name(ast).text(ast) == name
}

// Go: ast/utilities.go:2218 IsSourcePhaseImport (ts#63915)
pub fn is_source_phase_import(ast: &Ast, node: Node) -> bool {
    if is_import_declaration(ast, node) {
        let clause = node.import_clause(ast);
        return clause.is_some() && clause.phase_modifier(ast) == SyntaxKind::SourceKeyword;
    }
    is_source_phase_import_call(ast, node)
}

// Go: ast/utilities.go:2226 IsSourcePhaseImportCall (ts#63915)
pub fn is_source_phase_import_call(ast: &Ast, node: Node) -> bool {
    is_call_expression(ast, node) && is_import_source_meta_property(ast, node.expression(ast))
}

// Go: ast/utilities.go:2230 IsComputedNonLiteralName
pub fn is_computed_non_literal_name(ast: &Ast, name: Node) -> bool {
    is_computed_property_name(ast, name)
        && !is_string_or_numeric_literal_like(ast, name.expression(ast))
}

// Go: ast/utilities.go:2234 IsQuestionToken
pub fn is_question_token(ast: &Ast, node: Node) -> bool {
    node.is_some() && node.kind(ast) == SyntaxKind::QuestionToken
}

// PORT: Go `getTextOfNode func(*Node) string` may be nil, so it is an Option.
// Go: ast/utilities.go:2238 EntityNameToString
pub fn entity_name_to_string(
    ast: &Ast,
    name: Node,
    get_text_of_node: Option<&dyn Fn(Node) -> String>,
) -> String {
    match name.kind(ast) {
        SyntaxKind::ThisKeyword => {
            return "this".to_string();
        }
        SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier => match get_text_of_node {
            Some(f) if !node_is_synthesized(ast, name) => return f(name),
            _ => return name.text(ast).to_string(),
        },
        SyntaxKind::QualifiedName => {
            return entity_name_to_string(ast, name.left(ast), get_text_of_node)
                + "."
                + &entity_name_to_string(ast, name.right(ast), get_text_of_node);
        }
        SyntaxKind::PropertyAccessExpression => {
            return entity_name_to_string(ast, name.expression(ast), get_text_of_node)
                + "."
                + &entity_name_to_string(ast, name.name(ast), get_text_of_node);
        }
        _ => {}
    }
    panic!("Unhandled case in EntityNameToString")
}

// Go: ast/utilities.go:2257 GetTextOfPropertyName
pub fn get_text_of_property_name(ast: &Ast, name: Node) -> String {
    let (text, _) = try_get_text_of_property_name(ast, name);
    text
}

// Go: ast/utilities.go:2262 TryGetTextOfPropertyName
// PORT: this returns an owned copy. `try_get_property_name_text` is the
// same with no copy.
pub fn try_get_text_of_property_name(ast: &Ast, name: Node) -> (String, bool) {
    match try_get_property_name_text(ast, name) {
        Some(text) => (text.into_owned(), true),
        None => (String::new(), false),
    }
}

// Go: ast/utilities.go:2262 TryGetTextOfPropertyName
// PORT: Go returns the node's string with no copy. This borrows the
// node text in the same way. `None` is Go's `"", false`.
// PERF: pathsdiag1. `for_each_property_assignment` reads the name of each
// property it passes. An owned copy for each one was one malloc and free
// per step of the O(N^2) `paths` diagnostics (Bun 0137).
pub fn try_get_property_name_text(ast: &Ast, name: Node) -> Option<std::borrow::Cow<'_, str>> {
    match name.kind(ast) {
        SyntaxKind::Identifier
        | SyntaxKind::PrivateIdentifier
        | SyntaxKind::StringLiteral
        | SyntaxKind::NumericLiteral
        | SyntaxKind::BigIntLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral => Some(name.text(ast).into()),
        SyntaxKind::ComputedPropertyName => {
            is_string_or_numeric_literal_like(ast, name.expression(ast))
                .then(|| name.expression(ast).text(ast).into())
        }
        _ => None,
    }
}

// Go: ast/utilities.go:2277 IsJSDocNode
pub fn is_js_doc_node(ast: &Ast, node: Node) -> bool {
    (node.kind(ast) as u16) >= (SyntaxKind::FIRST_JS_DOC_NODE as u16)
        && (node.kind(ast) as u16) <= (SyntaxKind::LAST_JS_DOC_NODE as u16)
}

// Go: ast/utilities.go:2281 IsNonWhitespaceToken
pub fn is_non_whitespace_token(ast: &Ast, node: Node) -> bool {
    is_token_kind(node.kind(ast))
}

// Go: ast/utilities.go:2289 GetNewTargetContainer
pub fn get_new_target_container(ast: &Ast, node: Node) -> Node {
    let container = get_this_container(
        ast, node, false, /*includeArrowFunctions*/
        false, /*includeClassComputedPropertyName*/
    );
    if container.is_some() {
        match container.kind(ast) {
            SyntaxKind::Constructor
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression => {
                return container;
            }
            _ => {}
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:2300 GetEnclosingBlockScopeContainer
// PERF: checkid1. Each node and its parent are read through views
// (`find_ancestor_ref`); the parent is read only for a `Block`, the one
// kind whose test reads it. Same tests as `is_block_scope`.
pub fn get_enclosing_block_scope_container(ast: &Ast, node: Node) -> Node {
    find_ancestor_ref(ast, node.parent(ast), |current: NodeRef| {
        is_block_scope_kind(current.kind(ast), || {
            current.parent(ast).kind_or_unknown(ast)
        })
    })
}

// Go: ast/utilities.go:2306 IsBlockScope
// Kept as the port of the Go function. Its one Go caller,
// GetEnclosingBlockScopeContainer (utilities.go:2300), is ported above and
// runs the same tests by kind (`is_block_scope_kind`), so no crate code
// calls this form since checkid1.
pub fn is_block_scope(ast: &Ast, node: Node, parent_node: Node) -> bool {
    is_block_scope_kind(node.kind(ast), || {
        if parent_node.is_nil() {
            SyntaxKind::Unknown
        } else {
            parent_node.kind(ast)
        }
    })
}

/// `is_block_scope` of a node of kind `kind`. `parent_kind` gives the kind
/// of its parent (`SyntaxKind::Unknown` for nil); it is called only for a
/// `Block`.
#[inline]
fn is_block_scope_kind(kind: SyntaxKind, parent_kind: impl FnOnce() -> SyntaxKind) -> bool {
    match kind {
        SyntaxKind::SourceFile
        | SyntaxKind::CaseBlock
        | SyntaxKind::CatchClause
        | SyntaxKind::ModuleDeclaration
        | SyntaxKind::ForStatement
        | SyntaxKind::ForInStatement
        | SyntaxKind::ForOfStatement
        | SyntaxKind::Constructor
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor
        | SyntaxKind::FunctionDeclaration
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::ClassStaticBlockDeclaration => {
            return true;
        }
        SyntaxKind::Block => {
            // function block is not considered block-scope container
            // see comment in binder.ts: bind(...), case for SyntaxKind.Block
            // `is_function_like_or_class_static_block_declaration(parent)`
            // on the parent's kind: a nil parent (`Unknown`) is neither.
            let parent_kind = parent_kind();
            return !(is_function_like_kind(parent_kind)
                || parent_kind == SyntaxKind::ClassStaticBlockDeclaration);
        }
        _ => {}
    }
    false
}

// Go type SemanticMeaning (ast/utilities.go:2172) lives in crate::flags.

// Go: ast/utilities.go:2330 GetMeaningFromDeclaration
pub fn get_meaning_from_declaration(ast: &Ast, node: Node) -> SemanticMeaning {
    match node.kind(ast) {
        SyntaxKind::VariableDeclaration => {
            return SemanticMeaning::VALUE;
        }
        SyntaxKind::Parameter
        | SyntaxKind::BindingElement
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::PropertySignature
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::ShorthandPropertyAssignment
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::MethodSignature
        | SyntaxKind::Constructor
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor
        | SyntaxKind::FunctionDeclaration
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::CatchClause => {
            return SemanticMeaning::VALUE;
        }

        SyntaxKind::TypeParameter
        | SyntaxKind::InterfaceDeclaration
        | SyntaxKind::TypeAliasDeclaration
        | SyntaxKind::TypeLiteral => {
            return SemanticMeaning::TYPE;
        }
        SyntaxKind::EnumMember | SyntaxKind::ClassDeclaration => {
            return SemanticMeaning::VALUE | SemanticMeaning::TYPE;
        }

        SyntaxKind::ModuleDeclaration => {
            if is_ambient_module(ast, node) {
                return SemanticMeaning::NAMESPACE | SemanticMeaning::VALUE;
            } else if get_module_instance_state(ast, node) == ModuleInstanceState::INSTANTIATED {
                return SemanticMeaning::NAMESPACE | SemanticMeaning::VALUE;
            } else {
                return SemanticMeaning::NAMESPACE;
            }
        }

        SyntaxKind::EnumDeclaration
        | SyntaxKind::NamedImports
        | SyntaxKind::ImportSpecifier
        | SyntaxKind::ImportEqualsDeclaration
        | SyntaxKind::ImportDeclaration
        | SyntaxKind::ExportAssignment
        | SyntaxKind::ExportDeclaration => {
            return SemanticMeaning::ALL;
        }

        // An external module can be a Value
        SyntaxKind::SourceFile => {
            return SemanticMeaning::NAMESPACE | SemanticMeaning::VALUE;
        }
        _ => {}
    }

    SemanticMeaning::ALL
}

// Go: ast/utilities.go:2388 IsPropertyAccessOrQualifiedName
pub fn is_property_access_or_qualified_name(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::PropertyAccessExpression
        || node.kind(ast) == SyntaxKind::QualifiedName
}

// Go: ast/utilities.go:2392 IsLabelName
pub fn is_label_name(ast: &Ast, node: Node) -> bool {
    is_label_of_labeled_statement(ast, node) || is_jump_statement_target(ast, node)
}

// Go: ast/utilities.go:2396 IsLabelOfLabeledStatement
pub fn is_label_of_labeled_statement(ast: &Ast, node: Node) -> bool {
    if !is_identifier(ast, node) {
        return false;
    }
    if !is_labeled_statement(ast, node.parent(ast)) {
        return false;
    }
    node == node.parent(ast).label(ast)
}

// Go: ast/utilities.go:2406 IsJumpStatementTarget
pub fn is_jump_statement_target(ast: &Ast, node: Node) -> bool {
    if !is_identifier(ast, node) {
        return false;
    }
    if !is_break_or_continue_statement(ast, node.parent(ast)) {
        return false;
    }
    node == node.parent(ast).label(ast)
}

// Go: ast/utilities.go:2416 IsBreakOrContinueStatement
pub fn is_break_or_continue_statement(ast: &Ast, node: Node) -> bool {
    node_kind_is(
        ast,
        node,
        &[SyntaxKind::BreakStatement, SyntaxKind::ContinueStatement],
    )
}

// GetModuleInstanceState is used during binding as well as in transformations and tests, and therefore may be invoked
// with a node that does not yet have its `Parent` pointer set. In this case, an `ancestors` represents a stack of
// virtual `Parent` pointers that can be used to walk up the tree. Since `getModuleInstanceStateForAliasTarget` may
// potentially walk up out of the provided `Node`, merely setting the parent pointers for a given `ModuleDeclaration`
// prior to invoking `GetModuleInstanceState` is not sufficient. It is, however, necessary that the `Parent` pointers
// for all ancestors of the `Node` provided to `GetModuleInstanceState` have been set.

// A Go `[]*Node` value of the `ancestors` stack, as a slice header: `len` entries from slot `start` of the
// call's `ModuleInstanceWalk`, in a backing array of capacity `cap`. `NIL` is Go's nil slice.
#[derive(Clone, Copy)]
struct Ancestors {
    start: u32,
    len: u32,
    cap: u32,
}

impl Ancestors {
    const NIL: Self = Self {
        start: 0,
        len: 0,
        cap: 0,
    };
}

// The state of one GetModuleInstanceState call: Go's `visited` map and the backing arrays of its `ancestors`
// slices.
// PORT: Go `append` writes into the backing array while the capacity allows, and `ancestors[:n]` keeps the
// capacity. So a push after a pop writes over entries that an outer frame still holds, and that frame's next
// getModuleInstanceStateForAliasTarget walk reads them: it can then search blocks that are not ancestors of
// the specifier, and the state differs from the real scope in both directions. The port keeps Go's arrays and
// capacities so that each walk reads what Go reads. `visited` is keyed by the Node handle instead of Go
// `NodeId` (same identity).
#[derive(Default)]
struct ModuleInstanceWalk {
    visited: FxHashMap<Node, ModuleInstanceState>,
    // The slots of all live backing arrays, one array after the other.
    slots: Vec<Node>,
}

impl ModuleInstanceWalk {
    // Push a virtual parent pointer onto `ancestors` and return it.
    // PORT: Go `append(ancestors, parent)`. `stack_store` is true while the calling frame's 32-byte stack store
    // for this append is unused: for an append that does not escape, Go 1.27 gives the first append to an
    // empty slice in a frame that store (cap 4) instead of calling growslice (cmd/compile ssagen
    // `(*state).append`).
    // Go: ast/utilities.go:2428 pushAncestor
    #[inline]
    fn push_ancestor(
        &mut self,
        ancestors: Ancestors,
        parent: Node,
        stack_store: &mut bool,
    ) -> Ancestors {
        let Ancestors { start, len, cap } = ancestors;
        if len < cap {
            self.slots[(start + len) as usize] = parent;
            return Ancestors {
                start,
                len: len + 1,
                cap,
            };
        }
        self.grow_ancestors(ancestors, parent, stack_store)
    }

    // The `append` of push_ancestor to a full slice: a new backing array at the end of `slots`.
    #[inline(never)]
    fn grow_ancestors(
        &mut self,
        ancestors: Ancestors,
        parent: Node,
        stack_store: &mut bool,
    ) -> Ancestors {
        let Ancestors { start, len, cap } = ancestors;
        let new_cap = if len == 0 && std::mem::take(stack_store) {
            4
        } else {
            go_ptr_slice_grow(cap as usize, len as usize + 1)
        };
        let new_start = self.slots.len();
        let old = start as usize..(start + len) as usize;
        self.slots.extend_from_within(old);
        self.slots.push(parent);
        self.slots.resize(new_start + new_cap, Node::NIL);
        Ancestors {
            start: new_start as u32,
            len: len + 1,
            cap: new_cap as u32,
        }
    }

    // If a virtual `Parent` exists on the stack, returns the previous stack entry and the virtual `Parent`.
    // Otherwise, we return `nil` and the value of `node.Parent`.
    // Go: ast/utilities.go:2434 popAncestor
    #[inline]
    fn pop_ancestor(&self, ast: &Ast, ancestors: Ancestors, node: Node) -> (Ancestors, Node) {
        if ancestors.len == 0 {
            return (Ancestors::NIL, node.parent(ast));
        }
        let len = ancestors.len - 1;
        let parent = self.slots[(ancestors.start + len) as usize];
        (Ancestors { len, ..ancestors }, parent)
    }
}

// Go type ModuleInstanceState (ast/utilities.go:2294) lives in crate::flags.

thread_local! {
    // PERF: the `slots` buffer of the last GetModuleInstanceState call on this thread, empty, kept for the
    // next call so that a call does not grow a new buffer from nothing. A call takes it out, so a nested
    // call gets a new one.
    static WALK_SLOTS: std::cell::Cell<Vec<Node>> = const { std::cell::Cell::new(Vec::new()) };
}

// The largest `slots` capacity that WALK_SLOTS keeps (512 KiB). A larger buffer is freed after its call.
const MAX_KEPT_WALK_SLOTS: usize = 1 << 16;

// Go: ast/utilities.go:2451 GetModuleInstanceState
pub fn get_module_instance_state(ast: &Ast, node: Node) -> ModuleInstanceState {
    // PORT: Go passes a nil `visited` map and getModuleInstanceStateCached allocates it on first use.
    // Every later call shares that map, so allocating it here is equivalent.
    // PERF: `slots` is the empty buffer of an earlier call. Every backing array is written in full when it is
    // made (grow_ancestors), so no value of the earlier call is read.
    let mut walk = ModuleInstanceWalk {
        visited: FxHashMap::default(),
        slots: WALK_SLOTS.take(),
    };
    let state = get_module_instance_state_unexported(ast, node, Ancestors::NIL, &mut walk);
    let mut slots = walk.slots;
    if slots.capacity() <= MAX_KEPT_WALK_SLOTS {
        slots.clear();
        WALK_SLOTS.set(slots);
    }
    state
}

// PORT: Go `getModuleInstanceState` has the same snake name as the exported
// `GetModuleInstanceState`. The exported one keeps the plain name because
// other packages call it; this private one gets the `_unexported` suffix.
// Go: ast/utilities.go:2455 getModuleInstanceState
fn get_module_instance_state_unexported(
    ast: &Ast,
    node: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    let body = node.body(ast);
    if body.is_some() {
        let ancestors = walk.push_ancestor(ancestors, node, &mut true);
        get_module_instance_state_cached(ast, body, ancestors, walk)
    } else {
        ModuleInstanceState::INSTANTIATED
    }
}

// Go: ast/utilities.go:2464 getModuleInstanceStateCached
fn get_module_instance_state_cached(
    ast: &Ast,
    node: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    if let Some(&cached) = walk.visited.get(&node) {
        if cached != ModuleInstanceState::UNKNOWN {
            return cached;
        }
        return ModuleInstanceState::NON_INSTANTIATED;
    }
    walk.visited.insert(node, ModuleInstanceState::UNKNOWN);
    // PORT: the arrays that the worker makes are dead when it returns, because no caller holds a slice of them
    // (Go's GC frees them). Its writes into older arrays stay. So the walk keeps only the arrays of the frames on
    // the call stack.
    let live = walk.slots.len();
    let result = get_module_instance_state_worker(ast, node, ancestors, walk);
    walk.slots.truncate(live);
    walk.visited.insert(node, result);
    result
}

/// The `NamedExports` arm of `get_module_instance_state_worker`. It is out of
/// line because the iterator of an owned list would grow the frame of a
/// recursion over the source (I-010).
#[inline(never)]
fn get_module_instance_state_of_named_exports(
    ast: &Ast,
    node: Node,
    export_clause: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    let mut state = ModuleInstanceState::NON_INSTANTIATED;
    let ancestors = walk.push_ancestor(ancestors, node, &mut true);
    let ancestors = walk.push_ancestor(ancestors, export_clause, &mut true);
    for specifier in export_clause.elements(ast) {
        let specifier_state =
            get_module_instance_state_for_alias_target(ast, specifier, ancestors, walk);
        if specifier_state > state {
            state = specifier_state;
        }
        if state == ModuleInstanceState::INSTANTIATED {
            return state;
        }
    }
    state
}

// Go: ast/utilities.go:2481 getModuleInstanceStateWorker
fn get_module_instance_state_worker(
    ast: &Ast,
    node: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    // A module is uninstantiated if it contains only
    match node.kind(ast) {
        SyntaxKind::InterfaceDeclaration | SyntaxKind::TypeAliasDeclaration => {
            return ModuleInstanceState::NON_INSTANTIATED;
        }
        SyntaxKind::EnumDeclaration => {
            if is_enum_const(ast, node) {
                return ModuleInstanceState::CONST_ENUM_ONLY;
            }
        }
        SyntaxKind::ImportDeclaration | SyntaxKind::ImportEqualsDeclaration => {
            if !has_syntactic_modifier(ast, node, ModifierFlags::EXPORT) {
                return ModuleInstanceState::NON_INSTANTIATED;
            }
        }
        SyntaxKind::ExportDeclaration => {
            let export_clause = node.export_clause(ast);
            if node.module_specifier(ast).is_nil()
                && export_clause.is_some()
                && export_clause.kind(ast) == SyntaxKind::NamedExports
            {
                return get_module_instance_state_of_named_exports(
                    ast,
                    node,
                    export_clause,
                    ancestors,
                    walk,
                );
            }
        }
        SyntaxKind::ModuleBlock => {
            let mut state = ModuleInstanceState::NON_INSTANTIATED;
            let ancestors = walk.push_ancestor(ancestors, node, &mut true);
            node.for_each_child(ast, &mut |n: Node| -> bool {
                let child_state = get_module_instance_state_cached(ast, n, ancestors, walk);
                match child_state {
                    ModuleInstanceState::NON_INSTANTIATED => {
                        return false;
                    }
                    ModuleInstanceState::CONST_ENUM_ONLY => {
                        state = ModuleInstanceState::CONST_ENUM_ONLY;
                        return false;
                    }
                    ModuleInstanceState::INSTANTIATED => {
                        state = ModuleInstanceState::INSTANTIATED;
                        return true;
                    }
                    _ => {}
                }
                panic!("Unhandled case in getModuleInstanceStateWorker")
            });
            return state;
        }
        SyntaxKind::ModuleDeclaration => {
            return get_module_instance_state_unexported(ast, node, ancestors, walk);
        }
        _ => {}
    }
    ModuleInstanceState::INSTANTIATED
}

// Go: ast/utilities.go:2535 getModuleInstanceStateForAliasTarget
fn get_module_instance_state_for_alias_target(
    ast: &Ast,
    node: Node,
    ancestors: Ancestors,
    walk: &mut ModuleInstanceWalk,
) -> ModuleInstanceState {
    let name = node.property_name_or_name(ast);
    if name.kind(ast) != SyntaxKind::Identifier {
        // Skip for invalid syntax like this: export { "x" }
        return ModuleInstanceState::INSTANTIATED;
    }
    let name_text = name.text_name(ast);
    // PORT: the frame's stack store for the push below. One store serves every iteration of the loop, so only
    // the first push onto an empty stack gets it (see push_ancestor).
    let mut stack_store = true;
    let (mut ancestors, mut p) = walk.pop_ancestor(ast, ancestors, node);
    while p.is_some() {
        if is_block(ast, p) || is_module_block(ast, p) || is_source_file(ast, p) {
            let mut found = ModuleInstanceState::UNKNOWN;
            let statements_ancestors = walk.push_ancestor(ancestors, p, &mut stack_store);
            // PERF: the lists are read in place, as Go ranges over them. A heap copy of each block's statements for
            // each specifier was about half of deep-nested-1500-preserve (followups82).
            for statement in p.statements(ast) {
                if node_has_name(ast, statement, &name_text) {
                    let state = get_module_instance_state_cached(
                        ast,
                        statement,
                        statements_ancestors,
                        walk,
                    );
                    if found == ModuleInstanceState::UNKNOWN || state > found {
                        found = state;
                    }
                    if found == ModuleInstanceState::INSTANTIATED {
                        return found;
                    }
                    if statement.kind(ast) == SyntaxKind::ImportEqualsDeclaration {
                        // Treat re-exports of import aliases as instantiated since they're ambiguous. This is consistent
                        // with `export import x = mod.x` being treated as instantiated:
                        //   import x = mod.x;
                        //   export { x };
                        found = ModuleInstanceState::INSTANTIATED;
                    }
                }
            }
            if found != ModuleInstanceState::UNKNOWN {
                return found;
            }
        }
        let (next_ancestors, next_p) = walk.pop_ancestor(ast, ancestors, p);
        ancestors = next_ancestors;
        p = next_p;
    }
    // Couldn't locate, assume could refer to a value
    ModuleInstanceState::INSTANTIATED
}

// Go: ast/utilities.go:2572 IsInstantiatedModule
pub fn is_instantiated_module(ast: &Ast, node: Node, preserve_const_enums: bool) -> bool {
    let module_state = get_module_instance_state(ast, node);
    module_state == ModuleInstanceState::INSTANTIATED
        || (preserve_const_enums && module_state == ModuleInstanceState::CONST_ENUM_ONLY)
}

// Go: ast/utilities.go:2578 NodeHasName
// PORT: Go takes the id node and reads id.Text() on each call. The caller reads it once as a Name.
// PERF: bindscan1. A frozen store Identifier compares name ids (Node::text_is), not texts. On T3 web this
// path cost 2.4x Go, most of it in text reads and string compares.
pub fn node_has_name(ast: &Ast, statement: Node, id_name: &Name) -> bool {
    let name = statement.name(ast);
    if name.is_some() {
        return is_identifier(ast, name) && name.text_is(ast, id_name);
    }
    if is_variable_statement(ast, statement) {
        return statement
            .declaration_list(ast)
            .declarations(ast)
            .nodes(ast)
            .iter()
            .any(|d| node_has_name(ast, d, id_name));
    }
    false
}

// Go: ast/utilities.go:2590 IsInternalModuleImportEqualsDeclaration
pub fn is_internal_module_import_equals_declaration(ast: &Ast, node: Node) -> bool {
    is_import_equals_declaration(ast, node)
        && node.module_reference(ast).kind(ast) != SyntaxKind::ExternalModuleReference
}

// Go: ast/utilities.go:2594 IsConstAssertion
pub fn is_const_assertion(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
            return is_const_type_reference(ast, node.type_(ast));
        }
        _ => {}
    }
    false
}

/// `const`, interned once for `is_const_type_reference`.
static CONST_NAME: std::sync::LazyLock<Name> = std::sync::LazyLock::new(|| Name::from("const"));

// Go: ast/utilities.go:2602 IsConstTypeReference
// PERF: U1 (a). Compares name ids (`Node::text_is`), with no text load.
pub fn is_const_type_reference(ast: &Ast, node: Node) -> bool {
    is_type_reference_node(ast, node)
        && node.type_arguments(ast).len() == 0
        && is_identifier(ast, node.type_name(ast))
        && node.type_name(ast).text_is(ast, &CONST_NAME)
}

// Go: ast/utilities.go:2606 IsGlobalSourceFile
pub fn is_global_source_file(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::SourceFile && !is_external_module(ast, node)
}

// Go: ast/utilities.go:2610 IsParameterLike
pub fn is_parameter_like(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::Parameter | SyntaxKind::TypeParameter => {
            return true;
        }
        _ => {}
    }
    false
}

// Go: ast/utilities.go:2618 GetDeclarationOfKind
pub fn get_declaration_of_kind(
    ast: &Ast,
    symbols: &SymbolArena,
    symbol: SymbolId,
    kind: SyntaxKind,
) -> Node {
    for &declaration in &symbols.sym(symbol).declarations {
        if declaration.kind(ast) == kind {
            return declaration;
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:2627 FindConstructorDeclaration
pub fn find_constructor_declaration(ast: &Ast, node: Node) -> Node {
    for member in node.members(ast).to_vec() {
        if is_constructor_declaration(ast, member) && node_is_present(ast, member.body(ast)) {
            return member;
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:2636 GetFirstIdentifier
pub fn get_first_identifier(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::Identifier => {
            return node;
        }
        SyntaxKind::QualifiedName => {
            return get_first_identifier(ast, node.left(ast));
        }
        SyntaxKind::PropertyAccessExpression => {
            return get_first_identifier(ast, node.expression(ast));
        }
        _ => {}
    }
    panic!("Unhandled case in GetFirstIdentifier")
}

// Go: ast/utilities.go:2648 GetNamespaceDeclarationNode
pub fn get_namespace_declaration_node(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::ImportDeclaration => {
            let import_clause = node.import_clause(ast);
            if import_clause.is_some()
                && import_clause.named_bindings(ast).is_some()
                && is_namespace_import(ast, import_clause.named_bindings(ast))
            {
                return import_clause.named_bindings(ast);
            }
        }
        SyntaxKind::ImportEqualsDeclaration => {
            return node;
        }
        SyntaxKind::ExportDeclaration => {
            let export_clause = node.export_clause(ast);
            if export_clause.is_some() && is_namespace_export(ast, export_clause) {
                return export_clause;
            }
        }
        _ => {
            panic!("Unhandled case in getNamespaceDeclarationNode");
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:2668 ModuleExportNameIsDefault
pub fn module_export_name_is_default(ast: &Ast, node: Node) -> bool {
    // PORT: Go `InternalSymbolNameDefault` is the string "default".
    node.text(ast) == "default"
}

// Go: ast/utilities.go:2672 IsDefaultImport
pub fn is_default_import(
    ast: &Ast,
    node: Node, /*ImportDeclaration | ImportEqualsDeclaration | ExportDeclaration*/
) -> bool {
    match node.kind(ast) {
        SyntaxKind::ImportDeclaration => {
            let import_clause = node.import_clause(ast);
            // PORT: Go reads the unexported ImportClause `name` field; `name()` returns it.
            return import_clause.is_some() && import_clause.name(ast).is_some();
        }
        _ => {}
    }
    false
}

// PORT: Go `tspath.FileExtensionIsOneOf`; tspath has no port in this crate, so
// this private copy follows `tspath.FileExtensionIs` exactly.
fn file_extension_is_one_of_p3(path: &str, extensions: &[&str]) -> bool {
    extensions
        .iter()
        .any(|ext| path.len() > ext.len() && path.ends_with(ext))
}

// Go: ast/utilities.go:2681 GetImpliedNodeFormatForFile
pub fn get_implied_node_format_for_file(path: &str, package_json_type: &str) -> ModuleKind {
    // Go core.ResolutionModeNone / ESM / CommonJS are ModuleKind None / ESNext / CommonJS.
    let mut implied_node_format = ModuleKind::NONE;
    if file_extension_is_one_of_p3(path, &[".d.mts", ".mts", ".mjs"]) {
        implied_node_format = ModuleKind::ES_NEXT;
    } else if file_extension_is_one_of_p3(path, &[".d.cts", ".cts", ".cjs"]) {
        implied_node_format = ModuleKind::COMMON_JS;
    } else if file_extension_is_one_of_p3(path, &[".d.ts", ".ts", ".tsx", ".js", ".jsx"]) {
        implied_node_format = if package_json_type == "module" {
            ModuleKind::ES_NEXT
        } else {
            ModuleKind::COMMON_JS
        };
    }

    implied_node_format
}

// Go: ast/utilities.go:2694 GetEmitModuleFormatOfFileWorker
pub fn get_emit_module_format_of_file_worker(
    file_name: &str,
    source_file_meta_data: &SourceFileMetaData,
) -> ModuleKind {
    let result = get_implied_node_format_for_emit_worker(file_name, source_file_meta_data);
    if result != ModuleKind::NONE {
        return result;
    }
    ModuleKind::ES_NEXT
}

// Go: ast/utilities.go:2702 GetImpliedNodeFormatForEmitWorker
pub fn get_implied_node_format_for_emit_worker(
    file_name: &str,
    source_file_meta_data: &SourceFileMetaData,
) -> ModuleKind {
    if source_file_meta_data.implied_node_format == ModuleKind::COMMON_JS
        && (source_file_meta_data.package_json_type == "commonjs"
            || file_extension_is_one_of_p3(file_name, &[".cjs", ".cts"]))
    {
        return ModuleKind::COMMON_JS;
    }
    if source_file_meta_data.implied_node_format == ModuleKind::ES_NEXT
        && (source_file_meta_data.package_json_type == "module"
            || file_extension_is_one_of_p3(file_name, &[".mjs", ".mts"]))
    {
        return ModuleKind::ES_NEXT;
    }
    ModuleKind::NONE
}

// Go: ast/utilities.go:2719 GetDeclarationContainer
pub fn get_declaration_container(ast: &Ast, node: Node) -> Node {
    find_ancestor(
        ast,
        get_root_declaration(ast, node),
        &mut |node: Node| match node.kind(ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::VariableDeclarationList
            | SyntaxKind::ImportSpecifier
            | SyntaxKind::NamedImports
            | SyntaxKind::NamespaceImport
            | SyntaxKind::ImportClause => false,
            _ => true,
        },
    )
    .parent(ast)
}

// Indicates that a symbol is an alias that does not merge with a local declaration.
// OR Is a JSContainer which may merge an alias with a local declaration
// Go: ast/utilities.go:2737 IsNonLocalAlias
pub fn is_non_local_alias(symbols: &SymbolArena, symbol: SymbolId, excludes: SymbolFlags) -> bool {
    if symbol.is_nil() {
        return false;
    }
    let flags = symbols.sym(symbol).flags;
    flags & (SymbolFlags::ALIAS | excludes) == SymbolFlags::ALIAS
        || flags.intersects(SymbolFlags::ALIAS) && flags.intersects(SymbolFlags::ASSIGNMENT)
}

// An alias symbol is created by one of the following declarations:
//
//	import <symbol> = ...
//	import <symbol> from ...
//	import * as <symbol> from ...
//	import { x as <symbol> } from ...
//	export { x as <symbol> } from ...
//	export * as ns <symbol> from ...
//	export = <EntityNameExpression>
//	export default <EntityNameExpression>
// Go: ast/utilities.go:2760 IsAliasSymbolDeclaration
pub fn is_alias_symbol_declaration(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::ImportEqualsDeclaration
        | SyntaxKind::NamespaceExportDeclaration
        | SyntaxKind::NamespaceImport
        | SyntaxKind::NamespaceExport
        | SyntaxKind::ImportSpecifier
        | SyntaxKind::ExportSpecifier => {
            return true;
        }
        SyntaxKind::ImportClause => {
            return node.name(ast).is_some();
        }
        SyntaxKind::ExportAssignment => {
            return expression_is_alias(ast, node.expression(ast));
        }
        _ => {}
    }
    false
}

// Go: ast/utilities.go:2780 IsParseTreeNode
pub fn is_parse_tree_node(ast: &Ast, node: Node) -> bool {
    !node.flags(ast).intersects(NodeFlags::SYNTHESIZED)
}

// Returns a token if position is in [start-of-leading-trivia, end), includes JSDoc only if requested
// Go: ast/utilities.go:2785 GetNodeAtPosition
pub fn get_node_at_position(ast: &Ast, file: Node, position: i32, include_js_doc: bool) -> Node {
    let mut current = file;
    loop {
        let mut child = Node::NIL;
        if include_js_doc {
            for jsdoc in current.js_doc(ast, file).to_vec() {
                if node_contains_position(ast, jsdoc, position) {
                    child = jsdoc;
                    break;
                }
            }
        }
        if child.is_nil() {
            current.for_each_child(ast, &mut |node: Node| -> bool {
                if node_contains_position(ast, node, position) {
                    child = node;
                    return true;
                }
                false
            });
        }
        if child.is_nil() || is_meta_property(ast, child) {
            return current;
        }
        current = child;
    }
}

// Go: ast/utilities.go:2813 nodeContainsPosition
pub fn node_contains_position(ast: &Ast, node: Node, position: i32) -> bool {
    (node.kind(ast) as u16) >= (SyntaxKind::FIRST_NODE as u16)
        && node.pos(ast) <= position
        && (position < node.end(ast)
            || position == node.end(ast) && node.kind(ast) == SyntaxKind::EndOfFile)
}

/// `get_node_at_position` for a series of positions in one tree that does
/// not change between the calls. It gives the node that
/// `get_node_at_position` gives for each position. It is fast when the
/// positions never go down; a smaller position descends from the root.
// PERF: loadcrit1 step 0. `for_each_dynamic_import_or_require_call` looks up
// each `import`/`require` word. Go descends from the root for each word and
// checks the children of each level in order (ast/utilities.go:2705). A
// `.d.ts` file with a wide type literal (@redis/client
// `commands/index.d.ts`: 743 members, 10,783 words) makes that
// O(words x members). In the port each check also reads a store record that
// the parse has not published yet (`loc_slow`, `kind_slow`), so this one
// parse held the umami and directus loads for about 80 ms.
//
// The cursor also descends from the root for each position, and gives the
// same first child at each level as Go's scan. It keeps the levels of the
// last descent: each node with its children in `for_each_child` order and
// `skip`, the count of leading children that contain no position from the
// last one on. A later position only grows, so the scan of a level starts
// at `skip`, and the children it passes cannot contain the position. This
// holds for any tree shape (overlapping or unsorted children, JSDoc).
#[derive(Default)]
struct NodeAtPositionCursor {
    /// The levels of the last descent, root first. A level past the
    /// current depth is the state of a node that the descent left; it is
    /// used again only for the same node.
    levels: Vec<CursorLevel>,
    last_position: i32,
}

struct CursorLevel {
    node: Node,
    children: Vec<Node>,
    /// No child before this index contains a position from
    /// `NodeAtPositionCursor::last_position` on.
    skip: usize,
}

impl CursorLevel {
    fn new(ast: &Ast, node: Node) -> CursorLevel {
        let mut level = CursorLevel {
            node,
            children: Vec::new(),
            skip: 0,
        };
        level.collect_children(ast);
        level
    }

    fn reset(&mut self, ast: &Ast, node: Node) {
        self.node = node;
        self.children.clear();
        self.skip = 0;
        self.collect_children(ast);
    }

    fn collect_children(&mut self, ast: &Ast) {
        let children = &mut self.children;
        self.node.for_each_child(ast, |child| {
            children.push(child);
            false
        });
    }

    /// The first child that contains `position` (Go's `ForEachChild` scan
    /// in `GetNodeAtPosition`), or nil. Moves `skip` over the leading
    /// children that contain no position from `position` on.
    fn first_child_containing(&mut self, ast: &Ast, position: i32) -> Node {
        let mut passed_only_dead = true;
        for index in self.skip..self.children.len() {
            let child = self.children[index];
            let kind = child.kind(ast);
            let dead = if (kind as u16) < (SyntaxKind::FIRST_NODE as u16) {
                true
            } else {
                let loc = child.loc(ast);
                // Go: ast/utilities.go:2813 nodeContainsPosition
                if loc.pos() <= position
                    && (position < loc.end()
                        || position == loc.end() && kind == SyntaxKind::EndOfFile)
                {
                    return child;
                }
                // No later position is in it: the range left from
                // `max(pos, position)` on is empty.
                let from = loc.pos().max(position);
                loc.end() < from || loc.end() == from && kind != SyntaxKind::EndOfFile
            };
            passed_only_dead &= dead;
            if passed_only_dead {
                self.skip = index + 1;
            }
        }
        Node::NIL
    }
}

impl NodeAtPositionCursor {
    // Go: ast/utilities.go:2785 GetNodeAtPosition
    fn node_at(&mut self, ast: &Ast, file: Node, position: i32, include_js_doc: bool) -> Node {
        if position < self.last_position {
            // The skips may pass the node of a smaller position. Go has no
            // cursor and descends from the root for each position, so do
            // that. The levels stay valid for `last_position` on.
            return get_node_at_position(ast, file, position, include_js_doc);
        }
        self.last_position = position;
        if self.levels.is_empty() {
            self.levels.push(CursorLevel::new(ast, file));
        }
        let mut depth = 0;
        loop {
            let current = self.levels[depth].node;
            let mut child = Node::NIL;
            if include_js_doc {
                for jsdoc in current.js_doc(ast, file).to_vec() {
                    if node_contains_position(ast, jsdoc, position) {
                        child = jsdoc;
                        break;
                    }
                }
            }
            if child.is_nil() {
                child = self.levels[depth].first_child_containing(ast, position);
            }
            if child.is_nil() || is_meta_property(ast, child) {
                return current;
            }
            depth += 1;
            match self.levels.get_mut(depth) {
                None => self.levels.push(CursorLevel::new(ast, child)),
                Some(level) if level.node != child => level.reset(ast, child),
                Some(_) => {}
            }
        }
    }
}

// Go: ast/utilities.go:2817 findImportOrRequire
pub fn find_import_or_require(text: &str, start: i32) -> (i32, i32) {
    let bytes = text.as_bytes();
    let mut index = start.max(0) as usize;
    let n = bytes.len();
    let mut size: usize;
    while index < n {
        // Go strings.IndexAny(text[index:], "ir"); both are ASCII so a byte scan matches.
        let Some(next) = memchr::memchr2(b'i', b'r', &bytes[index..]) else {
            break;
        };
        index += next;

        let expected: &[u8];
        if bytes[index] == b'i' {
            size = 6;
            expected = b"import";
        } else {
            size = 7;
            expected = b"require";
        }
        if index + size <= n && &bytes[index..index + size] == expected {
            return (index as i32, size as i32);
        }
        index += 1;
    }

    (-1, 0)
}

// Go: ast/utilities.go:2844 ForEachDynamicImportOrRequireCall
pub fn for_each_dynamic_import_or_require_call(
    ast: &Ast,
    file: Node,
    include_type_space_imports: bool,
    require_string_literal_like_argument: bool,
    cb: &mut dyn FnMut(Node, Node) -> bool,
) -> bool {
    let text = source_file_text(ast, file);
    // PERF: loadcrit1 step 0. Go calls `GetNodeAtPosition` from the root for
    // each word. The cursor gives the same node for each word (see
    // `NodeAtPositionCursor`).
    let mut cursor = NodeAtPositionCursor::default();
    let (mut last_index, mut size) = find_import_or_require(&text, 0);
    while last_index >= 0 {
        let node = cursor.node_at(ast, file, last_index, false /*includeJSDoc*/);
        debug_assert_eq!(
            node,
            get_node_at_position(ast, file, last_index, false /*includeJSDoc*/),
            "cursor node at {last_index}"
        );
        if is_import_call(ast, node)
            && node.arguments(ast).len() > 0
            && (!require_string_literal_like_argument
                || is_string_literal_like(ast, node.arguments(ast).get(0)))
        {
            if cb(node, node.arguments(ast).get(0)) {
                return true;
            }
        } else if include_type_space_imports && is_literal_import_type_node(ast, node) {
            if cb(node, node.argument(ast).literal(ast)) {
                return true;
            }
        }
        // skip past import/require
        last_index += size;
        (last_index, size) = find_import_or_require(&text, last_index);
    }
    false
}

#[cfg(test)]
mod node_at_position_cursor_tests {
    use super::*;
    use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
    use crate::frontend::tspath::Path;

    fn parse(ast: &Ast, name: &str, text: &'static str, kind: ScriptKind) -> Node {
        parse_source_file(
            ast,
            &SourceFileParseOptions {
                file_name: name.to_string(),
                path: Path(name.to_string()),
                ..Default::default()
            },
            text,
            kind,
        )
        .root
    }

    /// The cursor gives the node of `get_node_at_position` at every
    /// position in order, and at every `import`/`require` word (the
    /// positions of `for_each_dynamic_import_or_require_call`, also in
    /// comments, strings and names), with and without JSDoc.
    fn check(ast: &Ast, file: Node) {
        let text = source_file_text(ast, file);
        let mut words = Vec::new();
        let (mut index, mut size) = find_import_or_require(&text, 0);
        while index >= 0 {
            words.push(index);
            (index, size) = find_import_or_require(&text, index + size);
        }
        assert!(!words.is_empty());
        let every = (0..=text.len() as i32).collect::<Vec<_>>();
        for include_js_doc in [false, true] {
            for positions in [&every, &words] {
                let mut cursor = NodeAtPositionCursor::default();
                for &position in positions {
                    assert_eq!(
                        cursor.node_at(ast, file, position, include_js_doc),
                        get_node_at_position(ast, file, position, include_js_doc),
                        "position {position}, JSDoc {include_js_doc}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_cursor_finds_the_node_of_a_root_descent() {
        let ast = &Ast::new();
        // A wide type literal, as @redis/client `commands/index.d.ts`.
        let mut wide = String::from("// import require\ndeclare const _default: {\n");
        for i in 0..300 {
            wide += &format!(
                "    /** import {i} */ m{i}: typeof import(\"./m{i}\"); importantRequire{i}: import(\"./t{i}\").T<\"require\">;\n"
            );
        }
        wide += "    // import before the brace\n};\nexport default _default; // require\n";
        check(ast, parse(ast, "/wide.d.ts", wide.leak(), ScriptKind::TS));

        check(
            ast,
            parse(
                ast,
                "/a.ts",
                "import x from \"x\";\nexport * from \"./require\";\n\
             const m = import.meta; const n = import.meta.url;\n\
             async function f() { await import(\"a\"); return import(`b`).then(() => import(c)); }\n\
             type T = typeof import(\"t\") extends import(\"u\").U ? 1 : 2;\n\
             class C { @dec(import(\"d\")) static [require(\"k\")]: import(\"v\").V; }\n\
             declare module \"require\" { export type R = import(\"r\").R; }\n\
             // import(\"in a comment\") require(\"x\")\n\
             const s = \"import('a string') require\"; /* import */",
                ScriptKind::TS,
            ),
        );

        check(
            ast,
            parse(
                ast,
                "/a.ts",
                "const a = require(\"a\");\n\
             /** @type {import(\"b\").B} */\n\
             const b = require(`b`).b;\n\
             /**\n * @typedef {import('c').C} C\n * @param {import(\"d\").D} d\n * @returns {Promise<import(\"e\")>}\n */\n\
             function f(d) { return import(\"e\"); }\n\
             module.exports = { requireIt: () => require(\"f\") };\n\
             /** @import { G } from \"g\" */\n",
                ScriptKind::TS,
            ),
        );

        // Error recovery: missing and zero-width nodes, unclosed lists.
        check(
            ast,
            parse(
                ast,
                "/broken.ts",
                "const a = import(; type T = import(\nclass { import( }\n\
             function require(x, { import\nlet [b, require(\"c\")] = import(\"d\"\n\
             export default async function* ( require ) => import\n\
             <div>{import(\"e\")} require</div>\n\
             type U = { [K in import(\"f\")]: require",
                ScriptKind::TS,
            ),
        );

        // DEL-008 (D-046): Go's `/a.tsx` input. JSX is deleted, so it is a
        // `.ts` file now: the tags parse as type assertions and comparisons.
        check(
            ast,
            parse(
                ast,
                "/a.ts",
                "const x = <A b={import(\"b\")}>import require {require(\"c\")}</A>;\n\
             export const y = () => <></>; import(\"z\");",
                ScriptKind::TS,
            ),
        );
    }

    /// After the cursor has passed a position, a smaller one still gets the
    /// node of a root descent (loadcrit1 follow-up: Go has no cursor). The
    /// positions go up, down and up again, so a fallback that moves
    /// `last_position` down fails (the followups33 skeptic's mutant CURS).
    #[test]
    fn a_smaller_position_gets_the_node_of_a_root_descent() {
        let ast = &Ast::new();
        let mut wide = String::from("declare const _default: {\n");
        for i in 0..20 {
            wide += &format!("    m{i}: typeof import(\"./m{i}\");\n");
        }
        wide += "};\nexport default _default;\n";
        let file = parse(ast, "/wide.d.ts", wide.leak(), ScriptKind::TS);
        let end = source_file_text(ast, file).len() as i32;
        for include_js_doc in [false, true] {
            let mut cursor = NodeAtPositionCursor::default();
            for position in (0..=end).chain((0..=end).rev()).chain(0..=end) {
                assert_eq!(
                    cursor.node_at(ast, file, position, include_js_doc),
                    get_node_at_position(ast, file, position, include_js_doc),
                    "position {position}, JSDoc {include_js_doc}"
                );
            }
        }
    }
}

#[cfg(test)]
mod module_instance_state_tests {
    use super::*;
    use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
    use crate::frontend::tspath::Path;

    /// The state of namespace `O` in `body`, which goes in
    /// `declare const y: number; declare namespace O { ... }`.
    fn state_of_o(ast: &Ast, body: &str) -> ModuleInstanceState {
        let text: &'static str =
            format!("export {{}};\ndeclare const y: number;\ndeclare namespace O {{\n{body}\n}}\n")
                .leak();
        let options = SourceFileParseOptions {
            file_name: "/index.ts".to_string(),
            path: Path("/index.ts".to_string()),
            ..Default::default()
        };
        let file = parse_source_file(ast, &options, text, ScriptKind::TS).root;
        let o = file
            .statements(ast)
            .to_vec()
            .into_iter()
            .find(|s| s.kind(ast) == SyntaxKind::ModuleDeclaration);
        get_module_instance_state(ast, o.unwrap())
    }

    /// Go's `ancestors` slices share backing arrays, so the walk for one
    /// export specifier can write over stack entries that a later walk
    /// reads. Each case gives the state of the Go oracle at the pin
    /// (NonInstantiated: TS2708 at `let v = O;`), not the state of the real
    /// scope, which is the other one in the first three cases
    /// (ancshare1 go-note, cases s1 to s4 and ladder m1).
    #[test]
    fn state_reads_shared_ancestor_arrays_like_go() {
        let ast = &Ast::new();
        let non = ModuleInstanceState::NON_INSTANTIATED;
        let inst = ModuleInstanceState::INSTANTIATED;
        let cases = [
            // T's chain writes over I and its block, so `y` finds `interface y`.
            (
                "s1",
                "namespace I { export { T, y }; } namespace T { interface y {} }",
                non,
            ),
            // T's block goes where P's block was, so `y` skips `interface y` in P.
            (
                "s2",
                "namespace P { interface y {} namespace I { export { T, y }; } } namespace T { }",
                inst,
            ),
            // Two export lists of one block share its array.
            (
                "s3",
                "namespace P { namespace I { export { T }; export { y }; } } namespace T { interface y {} }",
                non,
            ),
            // The array is full, so the second export list copies it first.
            (
                "s4",
                "namespace I { export { T }; export { y }; } namespace T { interface y {} }",
                inst,
            ),
            // Two merged declarations of N: the walk of the first writes over the block of the second.
            (
                "merged",
                "namespace A { namespace B { export { N }; } namespace N { export { Z }; } \
                 namespace N { export { y }; } } namespace Z { interface y {} }",
                non,
            ),
            // The inner walk for Z writes in the cap-8 array while T's chain fits in it, not after.
            (
                "m1-k1",
                "namespace I1 { export { T, y }; } namespace T { namespace D1 { export { Z }; } } \
                 namespace Z { interface y {} }",
                non,
            ),
            (
                "m1-k2",
                "namespace I1 { export { T, y }; } \
                 namespace T { namespace D1 { namespace D2 { export { Z }; } } } \
                 namespace Z { interface y {} }",
                inst,
            ),
        ];
        for (name, body, want) in cases {
            assert_eq!(state_of_o(ast, body), want, "{name}");
        }
    }
}
