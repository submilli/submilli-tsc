//! Queries of declarations: names, containers, heritage clauses, assignment
//! declarations, literal values of declarations. Modifiers, modules and positions
//! have their own siblings.

use crate::prelude::*;
use std::borrow::Cow;

// Go: ast/utilities.go:1196 IsFunctionOrModuleBlock
pub fn is_function_or_module_block(ast: &Ast, node: Node) -> bool {
    is_source_file(ast, node)
        || is_module_block(ast, node)
        || is_block(ast, node) && is_function_like(ast, node.parent(ast))
}

// Go: ast/utilities.go:1200 IsFunctionExpressionOrArrowFunction
pub fn is_function_expression_or_arrow_function(ast: &Ast, node: Node) -> bool {
    is_function_expression(ast, node) || is_arrow_function(ast, node)
}

// Go: ast/utilities.go:1206 ForEachReturnStatement
/// Warning: This has the same semantics as the forEach family of functions in
/// that traversal terminates in the event that 'visitor' returns true.
pub fn for_each_return_statement(
    ast: &Ast,
    body: Node,
    mut visitor: impl FnMut(Node) -> bool,
) -> bool {
    fn traverse(ast: &Ast, node: Node, visitor: &mut dyn FnMut(Node) -> bool) -> bool {
        match node.kind(ast) {
            SyntaxKind::ReturnStatement => visitor(node),
            SyntaxKind::CaseBlock
            | SyntaxKind::Block
            | SyntaxKind::IfStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::ForStatement
            | SyntaxKind::ForInStatement
            | SyntaxKind::ForOfStatement
            | SyntaxKind::WithStatement
            | SyntaxKind::SwitchStatement
            | SyntaxKind::CaseClause
            | SyntaxKind::DefaultClause
            | SyntaxKind::LabeledStatement
            | SyntaxKind::TryStatement
            | SyntaxKind::CatchClause => {
                node.for_each_child(ast, &mut |child: Node| traverse(ast, child, visitor))
            }
            _ => false,
        }
    }
    traverse(ast, body, &mut visitor)
}

// Go: ast/utilities.go:1222 GetRootDeclaration
pub fn get_root_declaration(ast: &Ast, node: Node) -> Node {
    get_root_declaration_counted(ast, node, &mut 0)
}

/// `get_root_declaration`, adding the binding elements it walks up to `steps`
/// (the binder charges them, D-072).
pub fn get_root_declaration_counted(ast: &Ast, mut node: Node, steps: &mut usize) -> Node {
    while node.kind(ast) == SyntaxKind::BindingElement {
        *steps = steps.saturating_add(1);
        node = node.parent(ast).parent(ast);
    }
    node
}

// Go: ast/utilities.go:1229 GetCombinedModifierFlags
// PERF: `get_root_declaration` is inlined here and each node kind is read
// once (it was read in `get_root_declaration` and again for the
// VariableDeclaration test, each read with the store bounds checks). The
// walk and the flag reads are the same as Go. A nil node fails the Go
// `node != nil` tests, so it returns early. The same holds for
// `get_combined_node_flags` and `get_combined_parser_flags`.
// PERF: checkid1. The nodes, kinds, parents and modifier flags are read
// through views (`NodeRef`): a parent in the same store costs no block
// lookup. The same holds for `get_combined_parser_flags`.
pub fn get_combined_modifier_flags(ast: &Ast, node: Node) -> ModifierFlags {
    get_combined_modifier_flags_counted(ast, node, &mut 0)
}

/// `get_combined_modifier_flags`, adding the binding elements it walks up to
/// `steps` (the binder charges them, D-072).
pub fn get_combined_modifier_flags_counted(
    ast: &Ast,
    node: Node,
    steps: &mut usize,
) -> ModifierFlags {
    let mut node = NodeRef::new(ast, node);
    let mut kind = node.kind(ast);
    while kind == SyntaxKind::BindingElement {
        *steps = steps.saturating_add(1);
        node = node.parent(ast).parent(ast);
        kind = node.kind(ast);
    }
    let mut flags = node.modifier_flags(ast);
    if kind == SyntaxKind::VariableDeclaration {
        node = node.parent(ast);
        if node.is_nil() {
            return flags;
        }
        kind = node.kind(ast);
    }
    if kind == SyntaxKind::VariableDeclarationList {
        flags |= node.modifier_flags(ast);
        node = node.parent(ast);
        if node.is_nil() {
            return flags;
        }
        kind = node.kind(ast);
    }
    if kind == SyntaxKind::VariableStatement {
        flags |= node.modifier_flags(ast);
    }
    flags
}

// Go: ast/utilities.go:1245 GetCombinedNodeFlags
pub fn get_combined_node_flags(ast: &Ast, mut node: Node) -> NodeFlags {
    let mut kind = node.kind(ast);
    while kind == SyntaxKind::BindingElement {
        node = node.parent(ast).parent(ast);
        kind = node.kind(ast);
    }
    let mut flags = node.flags(ast);
    if kind == SyntaxKind::VariableDeclaration {
        node = node.parent(ast);
        if node.is_nil() {
            return flags;
        }
        kind = node.kind(ast);
    }
    if kind == SyntaxKind::VariableDeclarationList {
        flags |= node.flags(ast);
        node = node.parent(ast);
        if node.is_nil() {
            return flags;
        }
        kind = node.kind(ast);
    }
    if kind == SyntaxKind::VariableStatement {
        flags |= node.flags(ast);
    }
    flags
}

/// Go `GetCombinedNodeFlags(node) & mask` for a `mask` without a binder bit
/// (see `Node::parser_flags`).
// PERF: U4 (CH7). The same walk as `get_combined_node_flags`, without the
// binder data of each node. `(a | b | c) & mask` is
// `(a & mask) | (b & mask) | (c & mask)`.
pub fn get_combined_parser_flags(ast: &Ast, node: Node, mask: NodeFlags) -> NodeFlags {
    get_combined_parser_flags_counted(ast, node, mask, &mut 0)
}

/// `get_combined_parser_flags`, adding the binding elements it walks up to
/// `steps` (the binder charges them, D-072).
pub fn get_combined_parser_flags_counted(
    ast: &Ast,
    node: Node,
    mask: NodeFlags,
    steps: &mut usize,
) -> NodeFlags {
    let mut node = NodeRef::new(ast, node);
    let mut kind = node.kind(ast);
    while kind == SyntaxKind::BindingElement {
        *steps = steps.saturating_add(1);
        node = node.parent(ast).parent(ast);
        kind = node.kind(ast);
    }
    let mut flags = node.parser_flags(ast, mask);
    if kind == SyntaxKind::VariableDeclaration {
        node = node.parent(ast);
        if node.is_nil() {
            return flags;
        }
        kind = node.kind(ast);
    }
    if kind == SyntaxKind::VariableDeclarationList {
        flags |= node.parser_flags(ast, mask);
        node = node.parent(ast);
        if node.is_nil() {
            return flags;
        }
        kind = node.kind(ast);
    }
    if kind == SyntaxKind::VariableStatement {
        flags |= node.parser_flags(ast, mask);
    }
    flags
}

// Go: ast/utilities.go:1262 IsVarAwaitUsing
/// Gets whether a bound `VariableDeclaration` or `VariableDeclarationList` is part of an `await using` declaration.
pub fn is_var_await_using(ast: &Ast, node: Node) -> bool {
    get_combined_parser_flags(ast, node, NodeFlags::BLOCK_SCOPED) == NodeFlags::AWAIT_USING
}

// Go: ast/utilities.go:1267 IsVarUsing
/// Gets whether a bound `VariableDeclaration` or `VariableDeclarationList` is part of a `using` declaration.
pub fn is_var_using(ast: &Ast, node: Node) -> bool {
    get_combined_parser_flags(ast, node, NodeFlags::BLOCK_SCOPED) == NodeFlags::USING
}

// Go: ast/utilities.go:1272 GetJSDocDeprecatedTag
/// Returns the first @deprecated JSDoc tag for the given node, or nil if none exists.
pub fn get_js_doc_deprecated_tag(ast: &Ast, node: Node) -> Node {
    for jsdoc in node.js_doc(ast, Node::NIL).to_vec() {
        let tags = jsdoc.tags(ast);
        if !tags.is_nil() {
            for tag in tags.nodes(ast).to_vec() {
                if is_js_doc_deprecated_tag(ast, tag) {
                    return tag;
                }
            }
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:1289 IsDeprecatedDeclaration
/// Reports whether the given declaration is marked as @deprecated.
/// It checks NodeFlagsPossiblyContainsDeprecatedTag on combined node flags, then confirms
/// by walking up to find the node with the flag and performing a JSDoc lookup.
// PERF: U4 (CH7). A node of a store without the flag is not deprecated
// (`frozen_store_lacks_deprecated_tag`). Otherwise only the flag bit of the
// combined flags is read, which is a parser bit.
pub fn is_deprecated_declaration(ast: &Ast, declaration: Node) -> bool {
    if frozen_store_lacks_deprecated_tag(ast, declaration) {
        ast.debug_ensure(
            || {
                !get_combined_node_flags(ast, declaration)
                    .intersects(NodeFlags::POSSIBLY_CONTAINS_DEPRECATED_TAG)
            },
            "U4 (CH7) deprecated tag facts",
        );
        return false;
    }
    let combined = get_combined_parser_flags(
        ast,
        declaration,
        NodeFlags::POSSIBLY_CONTAINS_DEPRECATED_TAG,
    );
    is_deprecated_declaration_with_cached_flags(ast, declaration, combined)
}

// Go: ast/utilities.go:1295 IsDeprecatedDeclarationWithCachedFlags
/// The core logic for IsDeprecatedDeclaration, parameterized on pre-computed
/// combined flags so the checker can supply cached flags.
pub fn is_deprecated_declaration_with_cached_flags(
    ast: &Ast,
    declaration: Node,
    combined_flags: NodeFlags,
) -> bool {
    if !combined_flags.intersects(NodeFlags::POSSIBLY_CONTAINS_DEPRECATED_TAG) {
        return false;
    }
    // Walk up to find the node that directly has the flag, since JSDoc is
    // attached to that node (e.g. VariableStatement, not VariableDeclaration).
    let mut n = declaration;
    while n.is_some() {
        if !n
            .parser_flags(ast, NodeFlags::POSSIBLY_CONTAINS_DEPRECATED_TAG)
            .is_empty()
        {
            return get_js_doc_deprecated_tag(ast, n).is_some();
        }
        n = n.parent(ast);
    }
    false
}

// Go: ast/utilities.go:1310 IsVarConst
/// Gets whether a bound `VariableDeclaration` or `VariableDeclarationList` is part of a `const` declaration.
pub fn is_var_const(ast: &Ast, node: Node) -> bool {
    get_combined_parser_flags(ast, node, NodeFlags::BLOCK_SCOPED) == NodeFlags::CONST
}

// Go: ast/utilities.go:1315 IsVarConstLike
/// Gets whether a bound `VariableDeclaration` or `VariableDeclarationList` is part of a `const`, `using` or `await using` declaration.
pub fn is_var_const_like(ast: &Ast, node: Node) -> bool {
    let flags = get_combined_parser_flags(ast, node, NodeFlags::BLOCK_SCOPED);
    flags == NodeFlags::CONST || flags == NodeFlags::USING || flags == NodeFlags::AWAIT_USING
}

// Go: ast/utilities.go:1324 IsVarLet
/// Gets whether a bound `VariableDeclaration` or `VariableDeclarationList` is part of a `let` declaration.
pub fn is_var_let(ast: &Ast, node: Node) -> bool {
    get_combined_parser_flags(ast, node, NodeFlags::BLOCK_SCOPED) == NodeFlags::LET
}

// Go: ast/utilities.go:1328 IsImportMeta
pub fn is_import_meta(ast: &Ast, node: Node) -> bool {
    if node.kind(ast) == SyntaxKind::MetaProperty {
        return node.keyword_token(ast) == SyntaxKind::ImportKeyword
            && node.name(ast).text(ast) == "meta";
    }
    false
}

// Go: ast/utilities.go:1335 WalkUpBindingElementsAndPatterns
pub fn walk_up_binding_elements_and_patterns(ast: &Ast, binding: Node) -> Node {
    let mut node = binding.parent(ast);
    while is_binding_element(ast, node.parent(ast)) {
        node = node.parent(ast).parent(ast);
    }
    node.parent(ast)
}

// Go: ast/utilities.go:1351 IsDeclaration
pub fn is_declaration(ast: &Ast, node: Node) -> bool {
    is_declaration_ref(ast, NodeRef::new(ast, node))
}

/// `is_declaration` on the view of the node.
// PERF: noderef1 G1. The predicates of the declaration-name family read
// the kind, the parent and the data of a node through one view
// (`NodeRef`), with one block lookup per node.
#[inline]
pub fn is_declaration_ref(ast: &Ast, node: NodeRef) -> bool {
    if node.kind(ast) == SyntaxKind::TypeParameter {
        return node.parent(ast).is_some();
    }
    is_declaration_node_ref(ast, node)
}

// Go: ast/utilities.go:1359 IsDeclarationName
/// True if `name` is the name of a declaration node.
pub fn is_declaration_name(ast: &Ast, name: Node) -> bool {
    is_declaration_name_ref(ast, NodeRef::new(ast, name))
}

/// `is_declaration_name` on the view of the name.
pub fn is_declaration_name_ref(ast: &Ast, name: NodeRef) -> bool {
    !matches!(
        name.kind(ast),
        SyntaxKind::SourceFile | SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
    ) && {
        let parent = name.parent(ast);
        is_declaration_ref(ast, parent) && parent.name(ast) == name.node()
    }
}

// Go: ast/utilities.go:1364 IsDeclarationNameOrImportPropertyName
/// Like 'isDeclarationName', but returns true for LHS of `import { x as y }` or `export { x as y }`.
pub fn is_declaration_name_or_import_property_name(ast: &Ast, name: Node) -> bool {
    is_declaration_name_or_import_property_name_ref(ast, NodeRef::new(ast, name))
}

/// `is_declaration_name_or_import_property_name` on the view of the name.
pub fn is_declaration_name_or_import_property_name_ref(ast: &Ast, name: NodeRef) -> bool {
    match name.parent(ast).kind(ast) {
        SyntaxKind::ImportSpecifier | SyntaxKind::ExportSpecifier => {
            matches!(
                name.kind(ast),
                SyntaxKind::Identifier | SyntaxKind::StringLiteral
            )
        }
        _ => is_declaration_name_ref(ast, name),
    }
}

// Go: ast/utilities.go:1373 IsLiteralComputedPropertyDeclarationName
pub fn is_literal_computed_property_declaration_name(ast: &Ast, node: Node) -> bool {
    is_literal_computed_property_declaration_name_ref(ast, NodeRef::new(ast, node))
}

/// `is_literal_computed_property_declaration_name` on the view of the
/// node.
pub fn is_literal_computed_property_declaration_name_ref(ast: &Ast, node: NodeRef) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
    ) && {
        let parent = node.parent(ast);
        parent.kind(ast) == SyntaxKind::ComputedPropertyName
            && is_declaration_ref(ast, parent.parent(ast))
    }
}

// Go: ast/utilities.go:1379 IsExternalModuleImportEqualsDeclaration
pub fn is_external_module_import_equals_declaration(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::ImportEqualsDeclaration
        && node.module_reference(ast).kind(ast) == SyntaxKind::ExternalModuleReference
}

// Go: ast/utilities.go:1383 IsModuleOrEnumDeclaration
pub fn is_module_or_enum_declaration(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::ModuleDeclaration || node.kind(ast) == SyntaxKind::EnumDeclaration
}

// Go: ast/utilities.go:1387 IsLiteralImportTypeNode
pub fn is_literal_import_type_node(ast: &Ast, node: Node) -> bool {
    is_import_type_node(ast, node)
        && is_literal_type_node(ast, node.argument(ast))
        && is_string_literal(ast, node.argument(ast).literal(ast))
}

// Go: ast/utilities.go:1400 IsImportOrExportSpecifier
pub fn is_import_or_export_specifier(ast: &Ast, node: Node) -> bool {
    is_import_specifier(ast, node) || is_export_specifier(ast, node)
}

// Go: ast/utilities.go:1404 IsVoidZero
pub fn is_void_zero(ast: &Ast, node: Node) -> bool {
    is_void_expression(ast, node)
        && is_numeric_literal(ast, node.expression(ast))
        && node.expression(ast).text(ast) == "0"
}

// Go: ast/utilities.go:1408 IsExportsIdentifier
// PERF: compares name ids (`Node::text_is`), with no text load.
pub fn is_exports_identifier(ast: &Ast, node: Node) -> bool {
    is_identifier(ast, node) && node.text_is(ast, &Name::EXPORTS)
}

// Go: ast/utilities.go:1412 IsModuleIdentifier
// PERF: compares name ids (`Node::text_is`), with no text load.
// `is_module_exports_access_expression` calls this first, also for TS
// files (`check_testing_known_truthy_types`).
pub fn is_module_identifier(ast: &Ast, node: Node) -> bool {
    is_identifier(ast, node) && node.text_is(ast, &Name::MODULE)
}

// Go: ast/utilities.go:1416 IsThisIdentifier
// PERF: U1 (a). Compares name ids (`Node::text_is`), with no text load.
// `is_this_in_type_query` calls this first.
pub fn is_this_identifier(ast: &Ast, node: Node) -> bool {
    is_identifier(ast, node) && node.text_is(ast, &Name::THIS)
}

// Go: ast/utilities.go:1420 IsThisParameter
pub fn is_this_parameter(ast: &Ast, node: Node) -> bool {
    is_parameter_declaration(ast, node)
        && node.name(ast).is_some()
        && is_this_identifier(ast, node.name(ast))
}

// Go: ast/utilities.go:1456 GetElementOrPropertyAccessName
/// Does not handle signed numeric names like `a[+0]` - handling those would require handling prefix unary expressions
/// throughout late binding handling as well, which is awkward (but ultimately probably doable if there is demand)
pub fn get_element_or_property_access_name(ast: &Ast, node: Node) -> Node {
    match node.kind(ast) {
        SyntaxKind::PropertyAccessExpression => {
            if is_identifier(ast, node.name(ast)) {
                return node.name(ast);
            }
            return Node::NIL;
        }
        SyntaxKind::ElementAccessExpression => {
            let arg = skip_parentheses(ast, node.argument_expression(ast));
            if is_string_or_numeric_literal_like(ast, arg) {
                return arg;
            }
            return Node::NIL;
        }
        _ => {}
    }
    // Go panics: an internal error, and nil.
    ast.fail("Unhandled case in GetElementOrPropertyAccessName");
    Node::NIL
}

// Go: ast/utilities.go:1472 GetInitializerOfBinaryExpression
/// PORT: Go takes `*BinaryExpression`; this takes the BinaryExpression node.
pub fn get_initializer_of_binary_expression(ast: &Ast, expr: Node) -> Node {
    let mut expr = expr;
    while is_binary_expression(ast, expr.right(ast)) {
        expr = expr.right(ast);
    }
    expr.right(ast).expression(ast)
}

// Go: ast/utilities.go:1479 IsExpressionWithTypeArgumentsInClassExtendsClause
pub fn is_expression_with_type_arguments_in_class_extends_clause(ast: &Ast, node: Node) -> bool {
    try_get_class_extending_expression_with_type_arguments(ast, node).is_some()
}

// Go: ast/utilities.go:1483 TryGetClassExtendingExpressionWithTypeArguments
pub fn try_get_class_extending_expression_with_type_arguments(ast: &Ast, node: Node) -> Node {
    if !is_expression_with_type_arguments(ast, node) {
        return Node::NIL;
    }
    let (cls, is_implements) =
        try_get_class_implementing_or_extending_heritage_clause_element(ast, node);
    if cls.is_some() && !is_implements {
        return cls;
    }
    Node::NIL
}

// Go: ast/utilities.go:1494 TryGetClassImplementingOrExtendingHeritageClauseElement
/// Returns `(class, isImplements)`.
pub fn try_get_class_implementing_or_extending_heritage_clause_element(
    ast: &Ast,
    node: Node,
) -> (Node, bool) {
    if (is_expression_with_type_arguments(ast, node) || is_type_reference_node(ast, node))
        && is_heritage_clause(ast, node.parent(ast))
        && is_class_like(ast, node.parent(ast).parent(ast))
    {
        return (
            node.parent(ast).parent(ast),
            node.parent(ast).token(ast) == SyntaxKind::ImplementsKeyword,
        );
    }
    (Node::NIL, false)
}

// Go: ast/utilities.go:1502 GetNameOfDeclaration
pub fn get_name_of_declaration(ast: &Ast, declaration: Node) -> Node {
    if declaration.is_nil() {
        return Node::NIL;
    }
    name_of_declaration(ast, declaration, || declaration.name(ast))
}

/// `get_name_of_declaration` on `d`, the data of the non-nil `declaration`
/// that the caller already loaded with `parsed_node_data` (query Q7-3, see
/// `Node::name_in`).
pub fn get_name_of_declaration_in(ast: &Ast, declaration: Node, d: LoadedData) -> Node {
    name_of_declaration(ast, declaration, || declaration.name_in(ast, d))
}

/// The body of `get_name_of_declaration` for a non-nil declaration.
/// `read_name` reads `declaration.name()`, so the `_in` variant can read it
/// from loaded data.
fn name_of_declaration(ast: &Ast, declaration: Node, read_name: impl FnOnce() -> Node) -> Node {
    let non_assigned_name = non_assigned_name_of_declaration(ast, declaration, read_name);
    if non_assigned_name.is_some() {
        return non_assigned_name;
    }
    if is_function_expression(ast, declaration)
        || is_arrow_function(ast, declaration)
        || is_class_expression(ast, declaration)
    {
        return get_assigned_name(ast, declaration);
    }
    Node::NIL
}

// Go: ast/utilities.go:1516 GetNonAssignedNameOfDeclaration
pub fn get_non_assigned_name_of_declaration(ast: &Ast, declaration: Node) -> Node {
    non_assigned_name_of_declaration(ast, declaration, || declaration.name(ast))
}

/// The body of `get_non_assigned_name_of_declaration`. `read_name` reads
/// `declaration.name()` (see `name_of_declaration`).
fn non_assigned_name_of_declaration(
    ast: &Ast,
    declaration: Node,
    read_name: impl FnOnce() -> Node,
) -> Node {
    // !!!
    match declaration.kind(ast) {
        SyntaxKind::BinaryExpression => {
            if get_assignment_declaration_kind(ast, declaration) == JSDeclarationKind::PROPERTY {
                let left = declaration.left(ast);
                let name = get_element_or_property_access_name(ast, left);
                if name.is_some() {
                    return name;
                }
                return left;
            }
            return Node::NIL;
        }
        SyntaxKind::ExportAssignment => {
            let expr = declaration.expression(ast);
            if is_identifier(ast, expr) {
                return expr;
            }
            return Node::NIL;
        }
        _ => {}
    }
    read_name()
}

// Go: ast/utilities.go:1541 GetAssignedName
pub fn get_assigned_name(ast: &Ast, node: Node) -> Node {
    let parent = node.parent(ast);
    if parent.is_some() {
        match parent.kind(ast) {
            SyntaxKind::PropertyAssignment => {
                return parent.name(ast);
            }
            SyntaxKind::BindingElement => {
                return parent.name(ast);
            }
            SyntaxKind::BinaryExpression => {
                if node == parent.right(ast) {
                    let left = parent.left(ast);
                    match left.kind(ast) {
                        SyntaxKind::Identifier => {
                            return left;
                        }
                        SyntaxKind::PropertyAccessExpression => {
                            return left.name(ast);
                        }
                        SyntaxKind::ElementAccessExpression => {
                            let arg = skip_parentheses(ast, left.argument_expression(ast));
                            if is_string_or_numeric_literal_like(ast, arg) {
                                return arg;
                            }
                        }
                        _ => {}
                    }
                }
            }
            SyntaxKind::VariableDeclaration => {
                let name = parent.name(ast);
                if is_identifier(ast, name) {
                    return name;
                }
            }
            _ => {}
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:1596 GetAssignmentDeclarationKind
pub fn get_assignment_declaration_kind(ast: &Ast, node: Node) -> JSDeclarationKind {
    if node.kind(ast) == SyntaxKind::BinaryExpression {
        return get_binary_assignment_declaration_kind(ast, &BinaryView::new(ast, node));
    }
    JSDeclarationKind::NONE
}

/// `get_assignment_declaration_kind` of a BinaryExpression, on its fields
/// that the caller already read (`BinaryView`): Go's `KindBinaryExpression`
/// case.
// PERF: binderview1. Every test is pure, so the kind and the expression of
// `bin.Left` are read once each, and the expression's kind once for the
// identifier test on it.
pub fn get_binary_assignment_declaration_kind(ast: &Ast, bin: &BinaryView) -> JSDeclarationKind {
    if bin.operator != SyntaxKind::EqualsToken {
        return JSDeclarationKind::NONE;
    }
    let left = bin.left;
    let left_kind = left.kind(ast);
    // Go `IsAccessExpression(bin.Left)`.
    if !matches!(
        left_kind,
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    ) {
        return JSDeclarationKind::NONE;
    }
    let expression = left.expression(ast);
    // Go `IsEntityNameExpressionEx(bin.Left.Expression(), false)`, whose
    // first test is `IsIdentifier`.
    let entity_name = expression.kind(ast) == SyntaxKind::Identifier
        || is_entity_name_expression(ast, expression);
    if left_kind == SyntaxKind::PropertyAccessExpression
        && entity_name
        && is_identifier(ast, left.name(ast))
        || left_kind == SyntaxKind::ElementAccessExpression && entity_name
    {
        return JSDeclarationKind::PROPERTY;
    }
    JSDeclarationKind::NONE
}

// Go: ast/utilities.go:1651 HasDynamicName
/// A declaration has a dynamic name if all of the following are true:
///   1. The declaration has a computed property name.
///   2. The computed name is *not* expressed as a StringLiteral.
///   3. The computed name is *not* expressed as a NumericLiteral.
///   4. The computed name is *not* expressed as a PlusToken or MinusToken
///      immediately followed by a NumericLiteral.
pub fn has_dynamic_name(ast: &Ast, declaration: Node) -> bool {
    let name = get_name_of_declaration(ast, declaration);
    name.is_some() && is_dynamic_name(ast, name)
}

/// `has_dynamic_name` on `d`, the data of the non-nil `declaration` that
/// the caller already loaded with `parsed_node_data` (query Q7-3).
pub fn has_dynamic_name_in(ast: &Ast, declaration: Node, d: LoadedData) -> bool {
    let name = get_name_of_declaration_in(ast, declaration, d);
    name.is_some() && is_dynamic_name(ast, name)
}

// Go: ast/utilities.go:1656 IsDynamicName
pub fn is_dynamic_name(ast: &Ast, name: Node) -> bool {
    let expr = match name.kind(ast) {
        SyntaxKind::ComputedPropertyName => name.expression(ast),
        SyntaxKind::ElementAccessExpression => skip_parentheses(ast, name.argument_expression(ast)),
        _ => return false,
    };
    !is_string_or_numeric_literal_like(ast, expr) && !is_signed_numeric_literal(ast, expr)
}

// Go: ast/utilities.go:1669 IsEntityNameExpression
// PORT: Go's mutual recursion with `IsPropertyAccessEntityNameExpression`
// follows the expressions of an `a.b.c...` chain, which a parser makes in a
// loop; here it is a loop over the chain.
pub fn is_entity_name_expression(ast: &Ast, node: Node) -> bool {
    is_entity_name_expression_counted(ast, node, &mut 0)
}

/// `is_entity_name_expression`, adding the links it walks to `steps` (the
/// binder charges them, D-072).
pub fn is_entity_name_expression_counted(ast: &Ast, node: Node, steps: &mut usize) -> bool {
    let mut node = node;
    loop {
        *steps = steps.saturating_add(1);
        if is_identifier(ast, node) {
            return true;
        }
        // `is_property_access_entity_name_expression` before its last test.
        if !(is_property_access_expression(ast, node) && is_identifier(ast, node.name(ast))) {
            return false;
        }
        node = node.expression(ast);
    }
}

// Go: ast/utilities.go:1679 IsPropertyAccessEntityNameExpression
pub fn is_property_access_entity_name_expression(ast: &Ast, node: Node) -> bool {
    is_property_access_expression(ast, node)
        && is_identifier(ast, node.name(ast))
        && is_entity_name_expression(ast, node.expression(ast))
}

// Go: ast/utilities.go:1687 IsDottedName
// PORT: Go recurses on the expression of each step; here it is a loop.
pub fn is_dotted_name(ast: &Ast, node: Node) -> bool {
    let mut node = node;
    loop {
        match node.kind(ast) {
            SyntaxKind::Identifier
            | SyntaxKind::ThisKeyword
            | SyntaxKind::SuperKeyword
            | SyntaxKind::MetaProperty => return true,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ParenthesizedExpression => {
                node = node.expression(ast);
            }
            _ => return false,
        }
    }
}

// Go: ast/utilities.go:1707 IsAmbientModule
pub fn is_ambient_module(ast: &Ast, node: Node) -> bool {
    is_module_declaration(ast, node)
        && (node.name(ast).kind(ast) == SyntaxKind::StringLiteral
            || is_global_scope_augmentation(ast, node))
}

// Go: ast/utilities.go:1711 IsAmbientModuleSymbolName
pub fn is_ambient_module_symbol_name(s: &str) -> bool {
    try_get_ambient_module_name_from_symbol_name(s).is_some()
}

// Go: ast/utilities.go:1718 TryGetAmbientModuleNameFromSymbolName (ts#63931)
// Ambient module symbols are either of the form `"modulename"` or `InternalSymbolNamePrefix + "\"modulename\"pattern@nodeId"`;
// see `getDeclarationName`.
// PORT: `(string, bool)` returns `Option<&str>`. `s` is the port form of the
// Go name (see `INTERNAL_SYMBOL_NAME_PREFIX`); the marker index is only
// compared with 1, and the part before it is empty in both forms together.
pub fn try_get_ambient_module_name_from_symbol_name(s: &str) -> Option<&str> {
    if let Some(quoted) = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Some(quoted);
    }

    // patternPrefix := InternalSymbolNamePrefix + "\""
    let rest = s
        .strip_prefix(INTERNAL_SYMBOL_NAME_PREFIX)?
        .strip_prefix('"')?;
    let marker_index = rest.rfind("\"pattern@")?;
    if marker_index < 1 {
        return None;
    }
    rest.get(..marker_index)
}

// Go: ast/utilities.go:1735 IsExternalModule
/// PORT: Go takes `*SourceFile`; this takes the SourceFile node.
pub fn is_external_module(ast: &Ast, file: Node) -> bool {
    with_source_file_info(ast, file, |info| info.external_module_indicator.is_some())
}

// Go: ast/utilities.go:1752 IsExternalModuleIndicator
pub fn is_external_module_indicator(ast: &Ast, node: Node) -> bool {
    // Exported top-level member indicates moduleness
    is_any_import_or_re_export(ast, node)
        || is_export_assignment(ast, node)
        || has_syntactic_modifier(ast, node, ModifierFlags::EXPORT)
}

// Go: ast/utilities.go:1757 IsExportNamespaceAsDefaultDeclaration
pub fn is_export_namespace_as_default_declaration(ast: &Ast, node: Node) -> bool {
    if is_export_declaration(ast, node) {
        let export_clause = node.export_clause(ast);
        return is_namespace_export(ast, export_clause)
            && module_export_name_is_default(ast, export_clause.name(ast));
    }
    false
}

// Go: ast/utilities.go:1765 IsGlobalScopeAugmentation
pub fn is_global_scope_augmentation(ast: &Ast, node: Node) -> bool {
    is_module_declaration(ast, node) && node.keyword(ast) == SyntaxKind::GlobalKeyword
}

// Go: ast/utilities.go:1769 IsModuleAugmentationExternal
pub fn is_module_augmentation_external(ast: &Ast, node: Node) -> bool {
    // external module augmentation is a ambient module declaration that is either:
    // - defined in the top level scope and source file is an external module
    // - defined inside ambient module declaration located in the top level scope and source file not an external module
    match node.parent(ast).kind(ast) {
        SyntaxKind::SourceFile => is_external_module(ast, node.parent(ast)),
        SyntaxKind::ModuleBlock => {
            let grand_parent = node.parent(ast).parent(ast);
            is_ambient_module(ast, grand_parent)
                && is_source_file(ast, grand_parent.parent(ast))
                && !is_external_module(ast, grand_parent.parent(ast))
        }
        _ => false,
    }
}

// Go: ast/utilities.go:1783 IsModuleWithStringLiteralName
pub fn is_module_with_string_literal_name(ast: &Ast, node: Node) -> bool {
    is_module_declaration(ast, node) && node.name(ast).kind(ast) == SyntaxKind::StringLiteral
}

// Go: ast/utilities.go:1787 GetContainingClass
pub fn get_containing_class(ast: &Ast, node: Node) -> Node {
    get_containing_class_counted(ast, node, &mut 0)
}

/// `get_containing_class`, adding the ancestors it walks to `steps` (the
/// binder charges them, D-072).
pub fn get_containing_class_counted(ast: &Ast, node: Node, steps: &mut usize) -> Node {
    find_ancestor(ast, node.parent(ast), |n| {
        *steps = steps.saturating_add(1);
        is_class_like(ast, n)
    })
}

// Go: ast/utilities.go:1791 GetExtendsHeritageClauseElements
pub fn get_extends_heritage_clause_elements(ast: &Ast, node: Node) -> Vec<Node> {
    get_heritage_elements(ast, node, SyntaxKind::ExtendsKeyword)
}

// Go: ast/utilities.go:1795 GetImplementsHeritageClauseElements
pub fn get_implements_heritage_clause_elements(ast: &Ast, node: Node) -> Vec<Node> {
    get_heritage_elements(ast, node, SyntaxKind::ImplementsKeyword)
}

// Go: ast/utilities.go:1799 GetHeritageElements
/// Go returns `[]*HeritageClauseElement`: ExpressionWithTypeArguments or
/// TypeReference nodes (tsgo#4797).
pub fn get_heritage_elements(ast: &Ast, node: Node, kind: SyntaxKind) -> Vec<Node> {
    let clause = get_heritage_clause(ast, node, kind);
    if clause.is_some() {
        return clause.types(ast).nodes(ast).to_vec();
    }
    Vec::new()
}

// Go: ast/utilities.go:1808 GetHeritageClauseElementName
/// GetHeritageClauseElementName returns the expression or type name of a heritage clause element.
pub fn get_heritage_clause_element_name(ast: &Ast, node: Node) -> Node {
    if is_type_reference_node(ast, node) {
        return node.type_name(ast);
    }
    node.expression(ast)
}

// Go: ast/utilities.go:1815 IsNameOfHeritageClauseTypeReference
pub fn is_name_of_heritage_clause_type_reference(ast: &Ast, node: Node) -> bool {
    is_name_of_heritage_clause_type_reference_ref(ast, NodeRef::new(ast, node))
}

/// `is_name_of_heritage_clause_type_reference` on the view of the node.
pub fn is_name_of_heritage_clause_type_reference_ref<'a>(
    ast: &'a Ast,
    mut node: NodeRef<'a>,
) -> bool {
    let mut parent = node.parent(ast);
    while parent.kind(ast) == SyntaxKind::QualifiedName {
        node = parent;
        parent = node.parent(ast);
    }
    parent.kind(ast) == SyntaxKind::TypeReference
        && parent.type_name(ast) == node.node()
        && parent.parent(ast).kind(ast) == SyntaxKind::HeritageClause
}

// Go: ast/utilities.go:1824 GetHeritageClause
pub fn get_heritage_clause(ast: &Ast, node: Node, kind: SyntaxKind) -> Node {
    let clauses = get_heritage_clauses(ast, node);
    if !clauses.is_nil() {
        for clause in clauses.nodes(ast).to_vec() {
            if clause.token(ast) == kind {
                return clause;
            }
        }
    }
    Node::NIL
}

// Go: ast/utilities.go:1836 getHeritageClauses
pub fn get_heritage_clauses(ast: &Ast, node: Node) -> NodeList {
    match node.kind(ast) {
        SyntaxKind::ClassDeclaration
        | SyntaxKind::ClassExpression
        | SyntaxKind::InterfaceDeclaration => node.heritage_clauses(ast),
        _ => NodeList::NIL,
    }
}

// Go: ast/utilities.go:1848 IsPartOfTypeQuery
pub fn is_part_of_type_query(ast: &Ast, node: Node) -> bool {
    is_part_of_type_query_counted(ast, node, &mut 0)
}

/// `is_part_of_type_query`, adding the ancestors it walks to `steps`: the
/// binder charges them (D-072), as each name of a long qualified name walks
/// up the rest of it.
pub fn is_part_of_type_query_counted(ast: &Ast, mut node: Node, steps: &mut usize) -> bool {
    while node.kind(ast) == SyntaxKind::QualifiedName || node.kind(ast) == SyntaxKind::Identifier {
        *steps = steps.saturating_add(1);
        node = node.parent(ast);
    }
    node.kind(ast) == SyntaxKind::TypeQuery
}

// Go: ast/utilities.go:1862 IsPartOfParameterDeclaration
/// This function returns true if the this node's root declaration is a parameter.
/// For example, passing a `ParameterDeclaration` will return true, as will passing a
/// binding element that is a child of a `ParameterDeclaration`.
///
/// If you are looking to test that a `Node` is a `ParameterDeclaration`, use `isParameter`.
pub fn is_part_of_parameter_declaration(ast: &Ast, node: Node) -> bool {
    is_part_of_parameter_declaration_counted(ast, node, &mut 0)
}

/// `is_part_of_parameter_declaration`, adding the binding elements it walks
/// up to `steps` (the binder charges them, D-072).
pub fn is_part_of_parameter_declaration_counted(ast: &Ast, node: Node, steps: &mut usize) -> bool {
    get_root_declaration_counted(ast, node, steps).kind(ast) == SyntaxKind::Parameter
}

// Go: ast/utilities.go:1866 IsInTopLevelContext
pub fn is_in_top_level_context(ast: &Ast, node: Node) -> bool {
    is_in_top_level_context_counted(ast, node, &mut 0)
}

/// `is_in_top_level_context`, adding the ancestors it walks to `steps` (the
/// binder charges them, D-072).
pub fn is_in_top_level_context_counted(ast: &Ast, mut node: Node, steps: &mut usize) -> bool {
    // The name of a class or function declaration is a BindingIdentifier in its surrounding scope.
    if is_identifier(ast, node) {
        let parent = node.parent(ast);
        if (is_class_declaration(ast, parent) || is_function_declaration(ast, parent))
            && parent.name(ast) == node
        {
            node = parent;
        }
    }
    let container = get_this_container_counted(
        ast, node, true,  /*includeArrowFunctions*/
        false, /*includeClassComputedPropertyName*/
        steps,
    );
    is_source_file(ast, container)
}

// Go: ast/utilities.go:1878 GetThisContainer
pub fn get_this_container(
    ast: &Ast,
    node: Node,
    include_arrow_functions: bool,
    include_class_computed_property_name: bool,
) -> Node {
    get_this_container_counted(
        ast,
        node,
        include_arrow_functions,
        include_class_computed_property_name,
        &mut 0,
    )
}

/// `get_this_container`, adding the ancestors it walks to `steps` (the binder
/// charges them, D-072).
pub fn get_this_container_counted(
    ast: &Ast,
    mut node: Node,
    include_arrow_functions: bool,
    include_class_computed_property_name: bool,
    steps: &mut usize,
) -> Node {
    loop {
        *steps = steps.saturating_add(1);
        node = node.parent(ast);
        if node.is_nil() {
            // Go panics: an internal error, and nil.
            ast.fail("nil parent in getThisContainer");
            return Node::NIL;
        }
        match node.kind(ast) {
            SyntaxKind::ComputedPropertyName => {
                if include_class_computed_property_name
                    && is_class_like(ast, node.parent(ast).parent(ast))
                {
                    return node;
                }
                node = node.parent(ast).parent(ast);
            }
            SyntaxKind::Decorator => {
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
            SyntaxKind::ArrowFunction => {
                if include_arrow_functions {
                    return node;
                }
            }
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::ClassStaticBlockDeclaration
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::Constructor
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::CallSignature
            | SyntaxKind::ConstructSignature
            | SyntaxKind::IndexSignature
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::SourceFile => {
                return node;
            }
            _ => {}
        }
    }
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

// Go: ast/utilities.go:2578 NodeHasName
// PORT: Go takes the id node and reads id.Text() on each call. The caller reads it once as a Name.
// PERF: bindscan1. A frozen store Identifier compares name ids (Node::text_is), not texts. On T3 web this
// path cost 2.4x Go, most of it in text reads and string compares.
pub fn node_has_name(ast: &Ast, statement: Node, id_name: &Name) -> bool {
    node_has_name_counted(ast, statement, id_name, &mut 0)
}

/// `node_has_name`, adding the declarations of a variable statement that it
/// tests to `steps` (the binder charges them, D-072).
pub fn node_has_name_counted(
    ast: &Ast,
    statement: Node,
    id_name: &Name,
    steps: &mut usize,
) -> bool {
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
            .any(|d| {
                *steps = steps.saturating_add(1);
                node_has_name(ast, d, id_name)
            });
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

// Go: ast/utilities.go:2602 IsConstTypeReference
// PERF: U1 (a). Compares name ids (`Node::text_is`), with no text load.
pub fn is_const_type_reference(ast: &Ast, node: Node) -> bool {
    is_type_reference_node(ast, node)
        && node.type_arguments(ast).len() == 0
        && is_identifier(ast, node.type_name(ast))
        && node.type_name(ast).text_is(ast, &Name::CONST)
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
// PORT: Go recurses on the left of each step; here it is a loop.
pub fn get_first_identifier(ast: &Ast, node: Node) -> Node {
    let mut node = node;
    loop {
        match node.kind(ast) {
            SyntaxKind::Identifier => return node,
            SyntaxKind::QualifiedName => node = node.left(ast),
            SyntaxKind::PropertyAccessExpression => node = node.expression(ast),
            _ => {
                // Go panics: an internal error, and nil.
                ast.fail("Unhandled case in GetFirstIdentifier");
                return Node::NIL;
            }
        }
    }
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
        // Go panics: an internal error, and nil.
        _ => ast.fail("Unhandled case in getNamespaceDeclarationNode"),
    }
    Node::NIL
}

// Go: ast/utilities.go:2668 ModuleExportNameIsDefault
pub fn module_export_name_is_default(ast: &Ast, node: Node) -> bool {
    // PORT: Go `InternalSymbolNameDefault` is the string "default".
    node.text(ast) == "default"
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
    ast: &Ast,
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
fn has_function_like_data(ast: &Ast, node: Node) -> bool {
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
            if has_function_like_data(ast, node) {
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
    heritage_elements.first().copied().unwrap_or_default()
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
// Same logic, but it does not allocate. Node texts are borrows of the `Ast`, so
// only the minus-signed numeric name (`[-1]`) needs a new String. Hot
// callers (getLiteralTypeFromPropertyName) use this to skip a String per call.
pub fn property_name_text(ast: &Ast, name: Node) -> Cow<'_, str> {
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
    // Go panics: an internal error, and the empty name.
    ast.fail("Unhandled case in getPropertyNameForPropertyNameNode");
    Cow::Borrowed("")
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
    ast.debug_ensure(
        || is_external_module_import_equals_declaration(ast, node),
        "not an external module import equals declaration",
    );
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
    // Go panics: an internal error, and the node as it is.
    ast.fail("Node that does not have modifiers tried to have modifier replaced");
    node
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
    if result.is_nil() {
        // Go `debug.FailBadSyntaxKind`: an internal error, and nil.
        ast.fail(format!(
            "Unexpected node.\nNode {} was unexpected.",
            crate::debug::kind_string(node.parent(ast).kind(ast))
        ));
    }
    result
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
        // Go panics: an internal error, and no accessors.
        ast.fail("Unexpected node kind in GetAllAccessorDeclarationsForDeclaration");
        return AllAccessorDeclarations::default();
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
