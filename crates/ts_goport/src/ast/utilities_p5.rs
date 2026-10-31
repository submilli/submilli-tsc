//! Port of `ast/utilities.go` lines 3632-4564.

use crate::prelude::*;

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
    // a field at each step; here that read was a registry lookup, so it is
    // read once. The comparison is `compare_node_positions`. Go compares
    // nothing in an empty list, so a nil `node` gives -1 there, not a panic.
    if nodes.is_empty() {
        return -1;
    }
    let target = node.loc(ast);
    let compare = |n: Node| {
        let r = n.loc(ast);
        let c = r.pos() - target.pos();
        if c != 0 { c } else { r.end() - target.end() }
    };
    let (mut lo, mut hi) = (0, nodes.len());
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if compare(nodes.get(mid)) < 0 {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo < nodes.len() && compare(nodes.get(lo)) == 0 {
        return lo as i32;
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

/// Go `hasFileNameImpl` (implements the Go `HasFileName` interface).
/// PORT: `tspath.Path` is a Go string type, ported as `String`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HasFileNameImpl {
    pub file_name: String,
    pub path: String,
}

// Go: ast/utilities.go:3899 NewHasFileName
pub fn new_has_file_name(file_name: &str, path: &str) -> HasFileNameImpl {
    HasFileNameImpl {
        file_name: file_name.to_string(),
        path: path.to_string(),
    }
}

impl HasFileNameImpl {
    // Go: ast/utilities.go:3906 (*hasFileNameImpl).FileName
    pub fn file_name(&self) -> String {
        self.file_name.clone()
    }

    // Go: ast/utilities.go:3910 (*hasFileNameImpl).PathKey (ts#64159 renamed
    // Path to PathKey)
    pub fn path(&self) -> String {
        self.path.clone()
    }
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

// Go: ast/utilities.go:4138 IsJSDocNameReferenceContext
pub fn is_js_doc_name_reference_context(ast: &Ast, node: Node) -> bool {
    node.flags(ast).intersects(NodeFlags::JS_DOC)
        && find_ancestor(ast, node, &|node: Node| {
            is_js_doc_name_reference(ast, node) || is_js_doc_link_like(ast, node)
        })
        .is_some()
}

// GetJSDocRoot returns the containing JSDoc node for a node inside a JSDoc comment.
// Go: ast/utilities.go:4145 GetJSDocRoot
pub fn get_js_doc_root(ast: &Ast, node: Node) -> Node {
    find_ancestor(ast, node.parent(ast), &|n: Node| {
        n.kind(ast) == SyntaxKind::JsDoc
    })
}

// GetJSDocHost returns the declaration that the JSDoc comment containing the given node is attached to.
// Go: ast/utilities.go:4152 GetJSDocHost
pub fn get_js_doc_host(ast: &Ast, node: Node) -> Node {
    let js_doc = get_js_doc_root(ast, node);
    if js_doc.is_nil() {
        return Node::NIL;
    }
    js_doc.parent(ast)
}

// GetHostSignatureFromJSDoc returns the function-like declaration that hosts the JSDoc comment
// containing the given node. This is used to resolve @link references to parameters.
// Go: ast/utilities.go:4162 GetHostSignatureFromJSDoc
pub fn get_host_signature_from_js_doc(ast: &Ast, node: Node) -> Node {
    let host = get_js_doc_host(ast, node);
    if host.is_nil() {
        return Node::NIL;
    }
    // !!! Strada's getEffectiveJSDocHost applies JS assignment pattern transforms (getSourceOfAssignment, getSourceOfDefaultedAssignment, etc.) not yet ported
    if is_property_signature_declaration(ast, host)
        && host.type_(ast).is_some()
        && is_function_like(ast, host.type_(ast))
    {
        return host.type_(ast);
    }
    if is_function_like(ast, host) {
        return host;
    }
    Node::NIL
}

// Finds the declaration that owns the JSDoc for a function-like node.
// Keep in sync with getNextJSDocCommentLocation in the API's src/ast/jsdoc.ts
// Go: ast/utilities.go:4180 GetNextJSDocCommentLocation
pub fn get_next_js_doc_comment_location(ast: &Ast, node: Node) -> Node {
    let parent = node.parent(ast);
    if parent.is_some() {
        match parent.kind(ast) {
            SyntaxKind::PropertyAssignment
            | SyntaxKind::ExportAssignment
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::VariableDeclaration
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::ReturnStatement
            | SyntaxKind::VariableStatement
            | SyntaxKind::ExpressionStatement => return parent,
            SyntaxKind::VariableDeclarationList => {
                if parent.declarations(ast).nodes(ast).get(0) == node {
                    return parent;
                }
            }
            _ => {}
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:4199 IsPrimitiveLiteralValue
pub fn is_primitive_literal_value(ast: &Ast, node: Node, include_big_int: bool) -> bool {
    match node.kind(ast) {
        SyntaxKind::TrueKeyword
        | SyntaxKind::FalseKeyword
        | SyntaxKind::NumericLiteral
        | SyntaxKind::StringLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral => true,
        SyntaxKind::BigIntLiteral => include_big_int,
        SyntaxKind::PrefixUnaryExpression => {
            if node.operator(ast) == SyntaxKind::MinusToken {
                return is_numeric_literal(ast, node.operand(ast))
                    || (include_big_int && is_big_int_literal(ast, node.operand(ast)));
            }
            if node.operator(ast) == SyntaxKind::PlusToken {
                return is_numeric_literal(ast, node.operand(ast));
            }
            false
        }
        _ => false,
    }
}

// Go: ast/utilities.go:4222 HasInferredType
pub fn has_inferred_type(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::Parameter
            | SyntaxKind::PropertySignature
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::BindingElement
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::BinaryExpression
            | SyntaxKind::CallExpression
            | SyntaxKind::VariableDeclaration
            | SyntaxKind::ExportAssignment
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::JsDocParameterTag
            | SyntaxKind::JsDocPropertyTag
    )
}

// Go: ast/utilities.go:4246 IsKeyword
pub fn is_keyword(token: SyntaxKind) -> bool {
    (SyntaxKind::FIRST_KEYWORD as u16) <= (token as u16)
        && (token as u16) <= (SyntaxKind::LAST_KEYWORD as u16)
}

// Go: ast/utilities.go:4250 IsNonContextualKeyword
pub fn is_non_contextual_keyword(token: SyntaxKind) -> bool {
    is_keyword(token) && !is_contextual_keyword(token)
}

// Go: ast/utilities.go:4254 HasModifier
pub fn has_modifier(ast: &Ast, node: Node, flags: ModifierFlags) -> bool {
    node.modifier_flags(ast).intersects(flags)
}

// Go: ast/utilities.go:4258 IsExpandoInitializer
pub fn is_expando_initializer(ast: &Ast, initializer: Node) -> bool {
    initializer.is_some() && is_function_expression_or_arrow_function(ast, initializer)
}

// Go: ast/utilities.go:4271 GetContainingFunction
pub fn get_containing_function(ast: &Ast, node: Node) -> Node {
    find_ancestor(ast, node.parent(ast), &|n| is_function_like(ast, n))
}

// Go: ast/utilities.go:4275 ImportFromModuleSpecifier
pub fn import_from_module_specifier(ast: &Ast, node: Node) -> Node {
    let result = try_get_import_from_module_specifier(ast, node);
    if result.is_some() {
        return result;
    }
    crate::gostd::debug::fail_bad_syntax_kind(node.parent(ast).kind(ast), None)
}

// Go: ast/utilities.go:4283 TryGetImportFromModuleSpecifier
pub fn try_get_import_from_module_specifier(ast: &Ast, node: Node) -> Node {
    match node.parent(ast).kind(ast) {
        SyntaxKind::ImportDeclaration | SyntaxKind::ExportDeclaration => node.parent(ast),
        SyntaxKind::ExternalModuleReference => node.parent(ast).parent(ast),
        SyntaxKind::CallExpression => {
            if is_import_call(ast, node.parent(ast))
                || is_require_call(
                    ast,
                    node.parent(ast),
                    false, /*requireStringLiteralLikeArgument*/
                )
            {
                return node.parent(ast);
            }
            Node::NIL
        }
        SyntaxKind::LiteralType => {
            if !is_string_literal(ast, node) {
                return Node::NIL;
            }
            if is_import_type_node(ast, node.parent(ast).parent(ast)) {
                return node.parent(ast).parent(ast);
            }
            Node::NIL
        }
        _ => Node::NIL,
    }
}

// Go: ast/utilities.go:4318 HasContextSensitiveParameters
pub fn has_context_sensitive_parameters(ast: &Ast, node: Node) -> bool {
    // Functions with type parameters are not context sensitive.
    // PORT: Go `node.TypeParameters() == nil`. The Go parser stores a nil Nodes
    // slice for an empty list (Arena.Clone of an empty slice is nil), and type
    // parameter lists are never "missing" lists, so nil == empty here.
    if node.type_parameters(ast).is_empty() {
        // Functions with any parameters that lack type annotations are context sensitive.
        if node.parameters(ast).iter().any(|p| p.type_(ast).is_nil()) {
            return true;
        }
        if !is_arrow_function(ast, node) {
            // If the first parameter is not an explicit 'this' parameter, then the function has
            // an implicit 'this' parameter which is subject to contextual typing.
            // Go: core.FirstOrNil(node.Parameters())
            let parameters = node.parameters(ast);
            let parameter = if parameters.is_empty() {
                Node::NIL
            } else {
                parameters.get(0)
            };
            if parameter.is_nil() || !is_this_parameter(ast, parameter) {
                return node.flags(ast).intersects(NodeFlags::CONTAINS_THIS);
            }
        }
    }
    false
}

// Go: ast/utilities.go:4337 IsInfinityOrNaNString
pub fn is_infinity_or_na_n_string(name: &str) -> bool {
    name == "Infinity" || name == "-Infinity" || name == "NaN"
}

// Returns true for nodes that are considered executable for the purposes of unreachable code detection.
// Go: ast/utilities.go:4351 IsPotentiallyExecutableNode
pub fn is_potentially_executable_node(ast: &Ast, node: Node) -> bool {
    if (SyntaxKind::FIRST_STATEMENT as u16) <= (node.kind(ast) as u16)
        && (node.kind(ast) as u16) <= (SyntaxKind::LAST_STATEMENT as u16)
    {
        if is_variable_statement(ast, node) {
            let declaration_list = node.declaration_list(ast);
            if get_combined_node_flags(ast, declaration_list).intersects(NodeFlags::BLOCK_SCOPED) {
                return true;
            }
            let declarations = declaration_list.declarations(ast).nodes(ast);
            return declarations.iter().any(|d| d.initializer(ast).is_some());
        }
        return true;
    }
    is_class_declaration(ast, node)
        || is_enum_declaration(ast, node)
        || is_module_declaration(ast, node)
}

// Go: ast/utilities.go:4368 HasAbstractModifier
pub fn has_abstract_modifier(ast: &Ast, node: Node) -> bool {
    has_syntactic_modifier(ast, node, ModifierFlags::ABSTRACT)
}

// Go: ast/utilities.go:4372 HasAmbientModifier
pub fn has_ambient_modifier(ast: &Ast, node: Node) -> bool {
    has_syntactic_modifier(ast, node, ModifierFlags::AMBIENT)
}

/// Go `ast.AllAccessorDeclarations`. Typed Go pointers (`*AccessorDeclaration`,
/// `*SetAccessorDeclaration`, `*GetAccessorDeclaration`) are all `Node`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AllAccessorDeclarations {
    pub first_accessor: Node,
    pub second_accessor: Node,
    pub set_accessor: Node,
    pub get_accessor: Node,
}

// Go: ast/utilities.go:4485 GetAllAccessorDeclarationsForDeclaration
pub fn get_all_accessor_declarations_for_declaration(
    ast: &Ast,
    accessor: Node,
    declarations_of_symbol: &[Node],
) -> AllAccessorDeclarations {
    let other_kind = if accessor.kind(ast) == SyntaxKind::SetAccessor {
        SyntaxKind::GetAccessor
    } else if accessor.kind(ast) == SyntaxKind::GetAccessor {
        SyntaxKind::SetAccessor
    } else {
        panic!("Unexpected node kind {:?}", accessor.kind(ast));
    };
    // otherAccessor := GetDeclarationOfKind(c.getSymbolOfDeclaration(accessor), otherKind)
    let mut other_accessor = Node::NIL;
    for &d in declarations_of_symbol {
        if d.kind(ast) == other_kind {
            other_accessor = d;
            break;
        }
    }

    let first_accessor;
    let second_accessor;
    if other_accessor.is_some() && (other_accessor.pos(ast) < accessor.pos(ast)) {
        first_accessor = other_accessor;
        second_accessor = accessor;
    } else {
        first_accessor = accessor;
        second_accessor = other_accessor;
    }

    let mut set_accessor = Node::NIL;
    let mut get_accessor = Node::NIL;
    if accessor.kind(ast) == SyntaxKind::SetAccessor {
        set_accessor = accessor;
        if other_accessor.is_some() {
            get_accessor = other_accessor;
        }
    } else {
        get_accessor = accessor;
        if other_accessor.is_some() {
            set_accessor = other_accessor;
        }
    }

    AllAccessorDeclarations {
        first_accessor,
        second_accessor,
        set_accessor,
        get_accessor,
    }
}

// Go: ast/utilities.go:4556 IsAsyncFunction
pub fn is_async_function(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::FunctionDeclaration
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::MethodDeclaration => {
            // PORT: Go `node.BodyData()` fields Body and AsteriskToken.
            node.body(ast).is_some()
                && node.asterisk_token(ast).is_nil()
                && has_syntactic_modifier(ast, node, ModifierFlags::ASYNC)
        }
        _ => false,
    }
}

// Go: ast/utilities.go:4605 IsTagName
pub fn is_tag_name(ast: &Ast, node: Node) -> bool {
    node.parent(ast).is_some()
        && is_js_doc_tag(ast, node.parent(ast))
        && node.parent(ast).tag_name(ast) == node
}

// We want to store any numbers/strings if they were a name that could be
// related to a declaration.  So, if we have 'import x = require("something")'
// then we want 'something' to be in the name table.  Similarly, if we have
// "a['propname']" then we want to store "propname" in the name table.
// Go: ast/utilities.go:4613 literalIsName
pub fn literal_is_name(ast: &Ast, node: Node) -> bool {
    is_declaration_name(ast, node)
        || node.parent(ast).kind(ast) == SyntaxKind::ExternalModuleReference
        || is_argument_of_element_access_expression(ast, node)
        || is_literal_computed_property_declaration_name(ast, node)
}

// Go: ast/utilities.go:4620 isArgumentOfElementAccessExpression
pub fn is_argument_of_element_access_expression(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && node.parent(ast).is_some()
        && node.parent(ast).kind(ast) == SyntaxKind::ElementAccessExpression
        && node.parent(ast).argument_expression(ast) == node
}

// IsSuperProperty checks if a node is super.x or super[x].
// Go: ast/utilities.go:4669 IsSuperProperty
pub fn is_super_property(ast: &Ast, node: Node) -> bool {
    (is_property_access_expression(ast, node) || is_element_access_expression(ast, node))
        && node.expression(ast).kind(ast) == SyntaxKind::SuperKeyword
}

// Go: ast/utilities.go:4708 IsStringLiteralLikeType (ts#63931)
pub fn is_string_literal_like_type(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::LiteralType && is_string_literal_like(ast, node.literal(ast))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Go `IndexOfNode(nil, nil)` returns -1: BinarySearchFunc compares
    // nothing in an empty list.
    #[test]
    fn index_of_node_in_an_empty_list_is_minus_one() {
        let ast = Ast::registry();
        assert_eq!(index_of_node(ast, NodeSlice::default(), Node::NIL), -1);
    }
}
