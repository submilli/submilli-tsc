//! Queries of expressions and of the expression or type position of a node:
//! call and access targets, optional chains, whether a node is an expression.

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
    ast.debug_ensure(
        || kind == node.kind(ast),
        "is_part_of_type_node_of of another kind",
    );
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

// Go: ast/utilities.go:2277 IsJSDocNode
pub fn is_js_doc_node(ast: &Ast, node: Node) -> bool {
    (node.kind(ast) as u16) >= (SyntaxKind::FIRST_JS_DOC_NODE as u16)
        && (node.kind(ast) as u16) <= (SyntaxKind::LAST_JS_DOC_NODE as u16)
}

// Go: ast/utilities.go:2281 IsNonWhitespaceToken
pub fn is_non_whitespace_token(ast: &Ast, node: Node) -> bool {
    is_token_kind(node.kind(ast))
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

// Go: ast/utilities.go:3773 IsNewExpressionTarget
pub fn is_new_expression_target(
    ast: &Ast,
    node: Node,
    include_element_access: bool,
    skip_past_outer_expressions: bool,
) -> bool {
    is_callee_worker(
        ast,
        node,
        is_new_expression,
        select_expression_of_call_or_new_expression_or_decorator,
        include_element_access,
        skip_past_outer_expressions,
    )
}

// Go: ast/utilities.go:3777 IsCallOrNewExpressionTarget
pub fn is_call_or_new_expression_target(
    ast: &Ast,
    node: Node,
    include_element_access: bool,
    skip_past_outer_expressions: bool,
) -> bool {
    is_callee_worker(
        ast,
        node,
        is_call_or_new_expression,
        select_expression_of_call_or_new_expression_or_decorator,
        include_element_access,
        skip_past_outer_expressions,
    )
}

// Go: ast/utilities.go:3781 IsTaggedTemplateTag
pub fn is_tagged_template_tag(
    ast: &Ast,
    node: Node,
    include_element_access: bool,
    skip_past_outer_expressions: bool,
) -> bool {
    is_callee_worker(
        ast,
        node,
        is_tagged_template_expression,
        select_tag_of_tagged_template_expression,
        include_element_access,
        skip_past_outer_expressions,
    )
}

// Go: ast/utilities.go:3793 isCalleeWorker
// PORT: Go func params become plain `fn` pointers; all callers pass package functions.
pub fn is_callee_worker(
    ast: &Ast,
    node: Node,
    pred: fn(&Ast, Node) -> bool,
    callee_selector: fn(&Ast, Node) -> Node,
    include_element_access: bool,
    skip_past_outer_expressions: bool,
) -> bool {
    let mut target = if include_element_access {
        climb_past_property_or_element_access(ast, node)
    } else {
        climb_past_property_access(ast, node)
    };
    if skip_past_outer_expressions {
        // Only skip outer expressions if the target is actually an expression node
        if is_expression(ast, target) {
            // PORT: Go OEKAll = OEKParentheses | OEKAssertions | OEKPartiallyEmittedExpressions |
            // OEKExpressionsWithTypeArguments, with OEKAssertions = TypeAssertions | NonNullAssertions |
            // Satisfies. flags.rs has no OEK_ALL, so it is built here.
            let oek_all = OuterExpressionKinds::OEK_PARENTHESES
                | OuterExpressionKinds::OEK_TYPE_ASSERTIONS
                | OuterExpressionKinds::OEK_NON_NULL_ASSERTIONS
                | OuterExpressionKinds::OEK_SATISFIES
                | OuterExpressionKinds::OEK_PARTIALLY_EMITTED_EXPRESSIONS
                | OuterExpressionKinds::OEK_EXPRESSIONS_WITH_TYPE_ARGUMENTS;
            target = skip_outer_expressions(ast, target, oek_all);
        }
    }
    target.is_some()
        && target.parent(ast).is_some()
        && pred(ast, target.parent(ast))
        && callee_selector(ast, target.parent(ast)) == target
}

// Go: ast/utilities.go:3815 IsRightSideOfQualifiedNameOrPropertyAccess
// PERF: noderef1 G1. The parent and its kind and name are read through
// one view (`NodeRef`).
pub fn is_right_side_of_qualified_name_or_property_access(ast: &Ast, node: Node) -> bool {
    is_right_side_of_qualified_name_or_property_access_of(
        ast,
        node,
        NodeRef::new(ast, node).parent(ast),
    )
}

/// `is_right_side_of_qualified_name_or_property_access(node)`, where
/// `parent` is the view of the parent of `node`.
#[inline]
pub fn is_right_side_of_qualified_name_or_property_access_of(
    ast: &Ast,
    node: Node,
    parent: NodeRef,
) -> bool {
    match parent.kind(ast) {
        SyntaxKind::QualifiedName => return parent.node().right(ast) == node,
        SyntaxKind::PropertyAccessExpression => return parent.name(ast) == node,
        SyntaxKind::MetaProperty => return parent.name(ast) == node,
        _ => {}
    }
    false
}

// Go: ast/utilities.go:3836 HasQuestionToken
pub fn has_question_token(ast: &Ast, node: Node) -> bool {
    is_question_token(ast, node.question_token(ast))
}

// Go: ast/utilities.go:3844 GetInvokedExpression
pub fn get_invoked_expression(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::TaggedTemplateExpression => node.tag(ast),
        SyntaxKind::BinaryExpression => node.right(ast),
        _ => node.expression(ast),
    }
}

// Go: ast/utilities.go:3859 IsCallOrNewExpression
pub fn is_call_or_new_expression(ast: &Ast, node: Node) -> bool {
    is_call_expression(ast, node) || is_new_expression(ast, node)
}

// Go: ast/utilities.go:3863 IndexOfNode
pub fn index_of_node(ast: &Ast, nodes: NodeSlice, node: Node) -> i32 {
    // PORT: Go slices.BinarySearchFunc returns the first position whose element
    // compares >= target. This lower-bound search keeps that exact position
    // without copying the list.
    // PERF: deferbody1. Go `CompareNodePositions` reads the target's `Loc` as
    // a field at each step; here that read was a block lookup, so it is
    // read once. The comparison is `compare_node_positions`. Go compares
    // nothing in an empty list, so a nil `node` gives -1 there, not a panic.
    if nodes.is_empty() {
        return -1;
    }
    let target = node.loc(ast);
    // The sign of Go's `pos - target.pos`, then `end - target.end` (Go's
    // `int` holds the differences).
    let compare = |n: Node| {
        let r = n.loc(ast);
        (r.pos(), r.end()).cmp(&(target.pos(), target.end()))
    };
    let (mut lo, mut hi) = (0usize, nodes.len());
    while lo < hi {
        let mid = lo.saturating_add(hi.saturating_sub(lo) / 2);
        if compare(nodes.get(mid)).is_lt() {
            lo = mid.saturating_add(1);
        } else {
            hi = mid;
        }
    }
    if lo < nodes.len() && compare(nodes.get(lo)).is_eq() {
        // A list of a program has fewer than `i32::MAX` nodes.
        return i32::try_from(lo).unwrap_or(-1);
    }
    -1
}

// Go: ast/utilities.go:3875 IsUnterminatedLiteral
pub fn is_unterminated_literal(ast: &Ast, node: Node) -> bool {
    is_literal_kind(node.kind(ast)) && node.token_flags(ast).intersects(TokenFlags::UNTERMINATED)
        || is_template_literal_kind(node.kind(ast))
            && node
                .template_flags(ast)
                .intersects(TokenFlags::UNTERMINATED)
}

// Go: ast/utilities.go:3886 IsTrivia
pub fn is_trivia(token: SyntaxKind) -> bool {
    (SyntaxKind::FIRST_TRIVIA_TOKEN as u16) <= (token as u16)
        && (token as u16) <= (SyntaxKind::LAST_TRIVIA_TOKEN as u16)
}

// Returns true if the node kind has a comment property.
// Go: ast/utilities.go:3928 hasComment
pub fn has_comment(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::JsDoc
            | SyntaxKind::JsDocUnknownTag
            | SyntaxKind::JsDocAugmentsTag
            | SyntaxKind::JsDocImplementsTag
            | SyntaxKind::JsDocDeprecatedTag
            | SyntaxKind::JsDocPublicTag
            | SyntaxKind::JsDocPrivateTag
            | SyntaxKind::JsDocProtectedTag
            | SyntaxKind::JsDocReadonlyTag
            | SyntaxKind::JsDocOverrideTag
            | SyntaxKind::JsDocCallbackTag
            | SyntaxKind::JsDocOverloadTag
            | SyntaxKind::JsDocParameterTag
            | SyntaxKind::JsDocPropertyTag
            | SyntaxKind::JsDocReturnTag
            | SyntaxKind::JsDocThisTag
            | SyntaxKind::JsDocTypeTag
            | SyntaxKind::JsDocTemplateTag
            | SyntaxKind::JsDocTypedefTag
            | SyntaxKind::JsDocSeeTag
            | SyntaxKind::JsDocThrowsTag
            | SyntaxKind::JsDocSatisfiesTag
            | SyntaxKind::JsDocImportTag
    )
}

// Go: ast/utilities.go:3942 IsAssignmentPattern
pub fn is_assignment_pattern(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::ArrayLiteralExpression
        || node.kind(ast) == SyntaxKind::ObjectLiteralExpression
}

// Go: ast/utilities.go:3946 GetElementsOfBindingOrAssignmentPattern
pub fn get_elements_of_binding_or_assignment_pattern(ast: &Ast, name: Node) -> Vec<Node> {
    match name.kind(ast) {
        SyntaxKind::ObjectBindingPattern
        | SyntaxKind::ArrayBindingPattern
        | SyntaxKind::ArrayLiteralExpression => {
            // `a` in `{a}`
            // `a` in `[a]`
            name.elements(ast).to_vec()
        }
        SyntaxKind::ObjectLiteralExpression => {
            // `a` in `{a}`
            name.properties(ast).to_vec()
        }
        _ => Vec::new(),
    }
}

// Go: ast/utilities.go:3959 IsDeclarationBindingElement
pub fn is_declaration_binding_element(ast: &Ast, binding_element: Node) -> bool {
    matches!(
        binding_element.kind(ast),
        SyntaxKind::VariableDeclaration | SyntaxKind::Parameter | SyntaxKind::BindingElement
    )
}

/// Gets the name of an BindingOrAssignmentElement.
// Go: ast/utilities.go:3971 GetTargetOfBindingOrAssignmentElement
pub fn get_target_of_binding_or_assignment_element(ast: &Ast, binding_element: Node) -> Node {
    if is_declaration_binding_element(ast, binding_element) {
        // `a` in `let { a } = ...`
        // `a` in `let { a = 1 } = ...`
        // `b` in `let { a: b } = ...`
        // `b` in `let { a: b = 1 } = ...`
        // `a` in `let { ...a } = ...`
        // `{b}` in `let { a: {b} } = ...`
        // `{b}` in `let { a: {b} = 1 } = ...`
        // `[b]` in `let { a: [b] } = ...`
        // `[b]` in `let { a: [b] = 1 } = ...`
        // `a` in `let [a] = ...`
        // `a` in `let [a = 1] = ...`
        // `a` in `let [...a] = ...`
        // `{a}` in `let [{a}] = ...`
        // `{a}` in `let [{a} = 1] = ...`
        // `[a]` in `let [[a]] = ...`
        // `[a]` in `let [[a] = 1] = ...`
        return binding_element.name(ast);
    }

    if is_object_literal_element(ast, binding_element) {
        match binding_element.kind(ast) {
            SyntaxKind::PropertyAssignment => {
                // `b` in `({ a: b } = ...)`
                // `b` in `({ a: b = 1 } = ...)`
                // `{b}` in `({ a: {b} } = ...)`
                // `{b}` in `({ a: {b} = 1 } = ...)`
                // `[b]` in `({ a: [b] } = ...)`
                // `[b]` in `({ a: [b] = 1 } = ...)`
                // `b.c` in `({ a: b.c } = ...)`
                // `b.c` in `({ a: b.c = 1 } = ...)`
                // `b[0]` in `({ a: b[0] } = ...)`
                // `b[0]` in `({ a: b[0] = 1 } = ...)`
                return get_target_of_binding_or_assignment_element(
                    ast,
                    binding_element.initializer(ast),
                );
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                // `a` in `({ a } = ...)`
                // `a` in `({ a = 1 } = ...)`
                return binding_element.name(ast);
            }
            SyntaxKind::SpreadAssignment => {
                // `a` in `({ ...a } = ...)`
                return get_target_of_binding_or_assignment_element(
                    ast,
                    binding_element.expression(ast),
                );
            }
            _ => {}
        }

        // no target
        return Node::NIL;
    }

    if is_assignment_expression(
        ast,
        binding_element,
        true, /*excludeCompoundAssignment*/
    ) {
        // `a` in `[a = 1] = ...`
        // `{a}` in `[{a} = 1] = ...`
        // `[a]` in `[[a] = 1] = ...`
        // `a.b` in `[a.b = 1] = ...`
        // `a[0]` in `[a[0] = 1] = ...`
        return get_target_of_binding_or_assignment_element(ast, binding_element.left(ast));
    }

    if is_spread_element(ast, binding_element) {
        // `a` in `[...a] = ...`
        return get_target_of_binding_or_assignment_element(ast, binding_element.expression(ast));
    }

    // `a` in `[a] = ...`
    // `{a}` in `[{a}] = ...`
    // `[a]` in `[[a]] = ...`
    // `a.b` in `[a.b] = ...`
    // `a[0]` in `[a[0]] = ...`
    binding_element
}

// Go: ast/utilities.go:4041 TryGetPropertyNameOfBindingOrAssignmentElement
pub fn try_get_property_name_of_binding_or_assignment_element(
    ast: &Ast,
    binding_element: Node,
) -> Node {
    match binding_element.kind(ast) {
        SyntaxKind::BindingElement => {
            // `a` in `let { a: b } = ...`
            // `[a]` in `let { [a]: b } = ...`
            // `"a"` in `let { "a": b } = ...`
            // `1` in `let { 1: b } = ...`
            if binding_element.property_name(ast).is_some() {
                let property_name = binding_element.property_name(ast);
                if is_computed_property_name(ast, property_name)
                    && is_string_or_numeric_literal_like(ast, property_name.expression(ast))
                {
                    return property_name.expression(ast);
                }
                return property_name;
            }
        }
        SyntaxKind::PropertyAssignment => {
            // `a` in `({ a: b } = ...)`
            // `[a]` in `({ [a]: b } = ...)`
            // `"a"` in `({ "a": b } = ...)`
            // `1` in `({ 1: b } = ...)`
            if binding_element.name(ast).is_some() {
                let property_name = binding_element.name(ast);
                if is_computed_property_name(ast, property_name)
                    && is_string_or_numeric_literal_like(ast, property_name.expression(ast))
                {
                    return property_name.expression(ast);
                }
                return property_name;
            }
        }
        SyntaxKind::SpreadAssignment => {
            // `a` in `({ ...a } = ...)`
            return binding_element.name(ast);
        }
        _ => {}
    }

    let target = get_target_of_binding_or_assignment_element(ast, binding_element);
    if target.is_some() && is_property_name(ast, target) {
        return target;
    }
    Node::NIL
}

/// Walk an AssignmentPattern to determine if it contains object rest (`...`) syntax. We cannot rely on
/// propagation of `TransformFlags.ContainsObjectRestOrSpread` since it isn't propagated by default in
/// ObjectLiteralExpression and ArrayLiteralExpression since we do not know whether they belong to an
/// AssignmentPattern at the time the nodes are parsed.
// Go: ast/utilities.go:4094 ContainsObjectRestOrSpread
pub fn contains_object_rest_or_spread(ast: &Ast, node: Node) -> bool {
    if node
        .subtree_facts(ast)
        .intersects(SubtreeFacts::SUBTREE_CONTAINS_OBJECT_REST_OR_SPREAD)
    {
        return true;
    }
    if node
        .subtree_facts(ast)
        .intersects(SubtreeFacts::SUBTREE_CONTAINS_ES_OBJECT_REST_OR_SPREAD)
    {
        // check for nested spread assignments, otherwise '{ x: { a, ...b } = foo } = c'
        // will not be correctly interpreted by the rest/spread transformer
        for element in get_elements_of_binding_or_assignment_pattern(ast, node) {
            let target = get_target_of_binding_or_assignment_element(ast, element);
            if target.is_some() && is_assignment_pattern(ast, target) {
                if target
                    .subtree_facts(ast)
                    .intersects(SubtreeFacts::SUBTREE_CONTAINS_OBJECT_REST_OR_SPREAD)
                {
                    return true;
                }
                if target
                    .subtree_facts(ast)
                    .intersects(SubtreeFacts::SUBTREE_CONTAINS_ES_OBJECT_REST_OR_SPREAD)
                {
                    if contains_object_rest_or_spread(ast, target) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

// Go: ast/utilities.go:4118 IsEmptyObjectLiteral
pub fn is_empty_object_literal(ast: &Ast, expression: Node) -> bool {
    is_object_literal_expression(ast, expression) && expression.properties(ast).len() == 0
}

// Go: ast/utilities.go:4122 IsEmptyArrayLiteral
pub fn is_empty_array_literal(ast: &Ast, expression: Node) -> bool {
    is_array_literal_expression(ast, expression) && expression.elements(ast).len() == 0
}

// Go: ast/utilities.go:4126 GetRestIndicatorOfBindingOrAssignmentElement
pub fn get_rest_indicator_of_binding_or_assignment_element(
    ast: &Ast,
    binding_element: Node,
) -> Node {
    match binding_element.kind(ast) {
        SyntaxKind::Parameter => binding_element.dot_dot_dot_token(ast),
        SyntaxKind::BindingElement => binding_element.dot_dot_dot_token(ast),
        SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment => binding_element,
        _ => Node::NIL,
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod tests {
    use super::*;

    // Go `IndexOfNode(nil, nil)` returns -1: BinarySearchFunc compares
    // nothing in an empty list.
    #[test]
    fn index_of_node_in_an_empty_list_is_minus_one() {
        let ast = &Ast::for_tests();
        assert_eq!(index_of_node(ast, NodeSlice::default(), Node::NIL), -1);
    }
}
