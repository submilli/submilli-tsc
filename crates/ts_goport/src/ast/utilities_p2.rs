//! Port of typescript-go `internal/ast/utilities.go` lines 906-1805.

use crate::astdata::NodeData;
use crate::prelude::*;

// Go: ast/utilities.go:955 SetImportsOfSourceFile
// PORT: skipped. Go documents it as "should never be called outside the
// parser". Parser data (`imports`) is fixed in `SourceFileInfo` when the
// program is installed, so there is nothing to set here.

// Go: ast/utilities.go:960 FindAncestor
/// Walks up the parents of a node to find the ancestor that matches the callback.
pub fn find_ancestor(ast: &Ast, mut node: Node, mut callback: impl FnMut(Node) -> bool) -> Node {
    while node.is_some() {
        if callback(node) {
            return node;
        }
        node = node.parent(ast);
    }
    Node::NIL
}

/// `find_ancestor` whose callback gets the view of each node (`NodeRef`):
/// a parent in the same store, and the kind and parent reads of the
/// callback, cost no registry lookup. Same nodes, same order.
// PERF: checkid1. For the hot walks of the identifier and property access
// checks, which go to the root or near it.
#[inline]
pub fn find_ancestor_ref(ast: &Ast, node: Node, mut callback: impl FnMut(NodeRef) -> bool) -> Node {
    let mut node = NodeRef::new(ast, node);
    while node.is_some() {
        if callback(node) {
            return node.node();
        }
        node = node.parent(ast);
    }
    Node::NIL
}

// Go: ast/utilities.go:970 FindManyAncestors
/// Walks up the parents of `node` once. Slot `i` of the result is the nearest
/// ancestor that `callbacks[i]` matches, or nil. A node fills at most one
/// slot: the first callback that matches it and whose slot is still empty.
#[must_use]
pub fn find_many_ancestors(
    ast: &Ast,
    mut node: Node,
    callbacks: &[fn(&Ast, Node) -> bool],
) -> Vec<Node> {
    let mut ancestors = vec![Node::NIL; callbacks.len()];
    let mut found = 0;
    while node.is_some() {
        for (i, callback) in callbacks.iter().enumerate() {
            if ancestors[i].is_nil() && callback(ast, node) {
                ancestors[i] = node;
                found += 1;
                if found == callbacks.len() {
                    return ancestors;
                }
                break;
            }
        }
        node = node.parent(ast);
    }
    ancestors
}

/// `find_ancestor(node, |n| callback(n, n.kind()))`: the callback also gets
/// the node's Go `Kind`.
// PERF: U4 (CH7). The steps inside a published store read its records,
// found once (`frozen_find_ancestor`), not through the registry lookup of
// every `kind()` and `parent()` read. Same nodes, same order.
pub fn find_ancestor_with_kind(
    ast: &Ast,
    mut node: Node,
    mut callback: impl FnMut(Node, SyntaxKind) -> bool,
) -> Node {
    loop {
        match frozen_find_ancestor(ast, node, &mut callback) {
            Some(AncestorWalk::Found(found)) => return found,
            Some(AncestorWalk::Next(next)) => node = next,
            None => {
                if node.is_nil() {
                    return Node::NIL;
                }
                if callback(node, node.kind(ast)) {
                    return node;
                }
                node = node.parent(ast);
            }
        }
    }
}

// Go: ast/utilities.go:990 FindAncestorKind
/// Walks up the parents of a node to find the ancestor that matches the kind.
// PERF: noderef1 G2. Through views (`NodeRef`): no registry lookup for a
// parent in the same store.
pub fn find_ancestor_kind(ast: &Ast, node: Node, kind: SyntaxKind) -> Node {
    let mut node = NodeRef::new(ast, node);
    while node.is_some() {
        if node.kind(ast) == kind {
            return node.node();
        }
        node = node.parent(ast);
    }
    Node::NIL
}

// Go: ast/utilities.go:1008 ToFindAncestorResult
pub fn to_find_ancestor_result(b: bool) -> FindAncestorResult {
    if b {
        return FindAncestorResult::FIND_ANCESTOR_TRUE;
    }
    FindAncestorResult::FIND_ANCESTOR_FALSE
}

// Go: ast/utilities.go:1016 FindAncestorOrQuit
/// Walks up the parents of a node to find the ancestor that matches the callback.
pub fn find_ancestor_or_quit(
    ast: &Ast,
    mut node: Node,
    mut callback: impl FnMut(Node) -> FindAncestorResult,
) -> Node {
    while node.is_some() {
        let result = callback(node);
        if result == FindAncestorResult::FIND_ANCESTOR_QUIT {
            return Node::NIL;
        } else if result == FindAncestorResult::FIND_ANCESTOR_TRUE {
            return node;
        }
        node = node.parent(ast);
    }
    Node::NIL
}

/// `find_ancestor_or_quit` whose callback gets the view of each node
/// (`NodeRef`), as `find_ancestor_ref`.
#[inline]
pub fn find_ancestor_or_quit_ref(
    ast: &Ast,
    node: Node,
    mut callback: impl FnMut(NodeRef) -> FindAncestorResult,
) -> Node {
    let mut node = NodeRef::new(ast, node);
    while node.is_some() {
        let result = callback(node);
        if result == FindAncestorResult::FIND_ANCESTOR_QUIT {
            return Node::NIL;
        } else if result == FindAncestorResult::FIND_ANCESTOR_TRUE {
            return node.node();
        }
        node = node.parent(ast);
    }
    Node::NIL
}

// Go: ast/utilities.go:1029 IsNodeDescendantOf
// PERF: checkid1. Parent steps through views, as `find_ancestor_ref`.
pub fn is_node_descendant_of(ast: &Ast, node: Node, ancestor: Node) -> bool {
    let mut node = NodeRef::new(ast, node);
    while node.is_some() {
        if node.node() == ancestor {
            return true;
        }
        node = node.parent(ast);
    }
    false
}

// Go: ast/utilities.go:1039 ModifierToFlag
pub fn modifier_to_flag(token: SyntaxKind) -> ModifierFlags {
    match token {
        SyntaxKind::StaticKeyword => ModifierFlags::STATIC,
        SyntaxKind::PublicKeyword => ModifierFlags::PUBLIC,
        SyntaxKind::ProtectedKeyword => ModifierFlags::PROTECTED,
        SyntaxKind::PrivateKeyword => ModifierFlags::PRIVATE,
        SyntaxKind::AbstractKeyword => ModifierFlags::ABSTRACT,
        SyntaxKind::AccessorKeyword => ModifierFlags::ACCESSOR,
        SyntaxKind::ExportKeyword => ModifierFlags::EXPORT,
        SyntaxKind::DeclareKeyword => ModifierFlags::AMBIENT,
        SyntaxKind::ConstKeyword => ModifierFlags::CONST,
        SyntaxKind::DefaultKeyword => ModifierFlags::DEFAULT,
        SyntaxKind::AsyncKeyword => ModifierFlags::ASYNC,
        SyntaxKind::ReadonlyKeyword => ModifierFlags::READONLY,
        SyntaxKind::OverrideKeyword => ModifierFlags::OVERRIDE,
        SyntaxKind::InKeyword => ModifierFlags::IN,
        SyntaxKind::OutKeyword => ModifierFlags::OUT,
        SyntaxKind::Decorator => ModifierFlags::DECORATOR,
        _ => ModifierFlags::NONE,
    }
}

// Go: ast/utilities.go:1077 ModifiersToFlags
pub fn modifiers_to_flags(ast: &Ast, modifiers: &[Node]) -> ModifierFlags {
    let mut flags = ModifierFlags::NONE;
    for modifier in modifiers {
        flags |= modifier_to_flag(modifier.kind(ast));
    }
    flags
}

// Go: ast/utilities.go:1085 HasSyntacticModifier
pub fn has_syntactic_modifier(ast: &Ast, node: Node, flags: ModifierFlags) -> bool {
    node.modifier_flags(ast).intersects(flags)
}

/// `has_syntactic_modifier` on `d`, the data of `node` that the caller
/// already loaded with `parsed_node_data` (query Q7-3, see `Node::modifiers_in`).
// PERF: U4 (bind A). A published store node reads the U1 (b) modifier column
// (`frozen_store_modifier_flags`), as `Node::modifier_flags` does, not its
// modifier list.
pub fn has_syntactic_modifier_in(
    ast: &Ast,
    node: Node,
    d: LoadedData,
    flags: ModifierFlags,
) -> bool {
    if let Some(modifier_flags) = frozen_store_modifier_flags(ast, node) {
        debug_assert_eq!(
            modifier_flags,
            node.modifiers_in(ast, d).modifier_flags(ast)
        );
        return modifier_flags.intersects(flags);
    }
    node.modifiers_in(ast, d)
        .modifier_flags(ast)
        .intersects(flags)
}

// Go: ast/utilities.go:1089 HasAccessorModifier
pub fn has_accessor_modifier(ast: &Ast, node: Node) -> bool {
    has_syntactic_modifier(ast, node, ModifierFlags::ACCESSOR)
}

// Go: ast/utilities.go:1093 HasStaticModifier
pub fn has_static_modifier(ast: &Ast, node: Node) -> bool {
    has_syntactic_modifier(ast, node, ModifierFlags::STATIC)
}

// Go: ast/utilities.go:1097 IsStatic
pub fn is_static(ast: &Ast, node: Node) -> bool {
    // https://tc39.es/ecma262/#sec-static-semantics-isstatic
    is_class_element(ast, node) && has_static_modifier(ast, node)
        || is_class_static_block_declaration(ast, node)
}

// Go: ast/utilities.go:1102 CanHaveSymbol
pub fn can_have_symbol(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ArrowFunction
            | SyntaxKind::BinaryExpression
            | SyntaxKind::BindingElement
            | SyntaxKind::CallExpression
            | SyntaxKind::CallSignature
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::ClassExpression
            | SyntaxKind::ClassStaticBlockDeclaration
            | SyntaxKind::Constructor
            | SyntaxKind::ConstructorType
            | SyntaxKind::ConstructSignature
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::EnumMember
            | SyntaxKind::ExportAssignment
            | SyntaxKind::ExportDeclaration
            | SyntaxKind::ExportSpecifier
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::FunctionType
            | SyntaxKind::GetAccessor
            | SyntaxKind::ImportClause
            | SyntaxKind::ImportEqualsDeclaration
            | SyntaxKind::ImportSpecifier
            | SyntaxKind::IndexSignature
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::MappedType
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::NamedTupleMember
            | SyntaxKind::NamespaceExport
            | SyntaxKind::NamespaceExportDeclaration
            | SyntaxKind::NamespaceImport
            | SyntaxKind::NewExpression
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::SetAccessor
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::SourceFile
            | SyntaxKind::SpreadAssignment
            | SyntaxKind::StringLiteral
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::TypeLiteral
            | SyntaxKind::TypeParameter
            | SyntaxKind::VariableDeclaration
    )
}

// Go: ast/utilities.go:1137 CanHaveIllegalModifiers
pub fn can_have_illegal_modifiers(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ClassStaticBlockDeclaration
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::MissingDeclaration
            | SyntaxKind::NamespaceExportDeclaration
    )
}

// Go: ast/utilities.go:1149 CanHaveModifiers
pub fn can_have_modifiers(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::TypeParameter
            | SyntaxKind::Parameter
            | SyntaxKind::PropertySignature
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::Constructor
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::IndexSignature
            | SyntaxKind::ConstructorType
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::ClassExpression
            | SyntaxKind::VariableStatement
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::ImportEqualsDeclaration
            | SyntaxKind::ImportDeclaration
            | SyntaxKind::ExportAssignment
            | SyntaxKind::ExportDeclaration
    )
}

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
pub fn get_root_declaration(ast: &Ast, mut node: Node) -> Node {
    while node.kind(ast) == SyntaxKind::BindingElement {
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
// through views (`NodeRef`): a parent in the same store costs no registry
// lookup. The same holds for `get_combined_parser_flags`.
pub fn get_combined_modifier_flags(ast: &Ast, node: Node) -> ModifierFlags {
    let mut node = NodeRef::new(ast, node);
    let mut kind = node.kind(ast);
    while kind == SyntaxKind::BindingElement {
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
    let mut node = NodeRef::new(ast, node);
    let mut kind = node.kind(ast);
    while kind == SyntaxKind::BindingElement {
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
pub fn get_js_doc_deprecated_tag(ast: &'static Ast, node: Node) -> Node {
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
pub fn is_deprecated_declaration(ast: &'static Ast, declaration: Node) -> bool {
    if frozen_store_lacks_deprecated_tag(ast, declaration) {
        debug_assert!(
            !get_combined_node_flags(ast, declaration)
                .intersects(NodeFlags::POSSIBLY_CONTAINS_DEPRECATED_TAG)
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
    ast: &'static Ast,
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
// (`NodeRef`), with one registry lookup per node.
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

/// `exports` and `module`, interned once for `is_exports_identifier` and
/// `is_module_identifier`.
static EXPORTS_NAME: std::sync::LazyLock<Name> = std::sync::LazyLock::new(|| Name::from("exports"));
static MODULE_NAME: std::sync::LazyLock<Name> = std::sync::LazyLock::new(|| Name::from("module"));

// Go: ast/utilities.go:1408 IsExportsIdentifier
// PERF: compares name ids (`Node::text_is`), with no text load.
pub fn is_exports_identifier(ast: &Ast, node: Node) -> bool {
    is_identifier(ast, node) && node.text_is(ast, &EXPORTS_NAME)
}

// Go: ast/utilities.go:1412 IsModuleIdentifier
// PERF: compares name ids (`Node::text_is`), with no text load.
// `is_module_exports_access_expression` calls this first, also for TS
// files (`check_testing_known_truthy_types`).
pub fn is_module_identifier(ast: &Ast, node: Node) -> bool {
    is_identifier(ast, node) && node.text_is(ast, &MODULE_NAME)
}

/// `this`, interned once for `is_this_identifier`.
static THIS_NAME: std::sync::LazyLock<Name> = std::sync::LazyLock::new(|| Name::from("this"));

// Go: ast/utilities.go:1416 IsThisIdentifier
// PERF: U1 (a). Compares name ids (`Node::text_is`), with no text load.
// `is_this_in_type_query` calls this first.
pub fn is_this_identifier(ast: &Ast, node: Node) -> bool {
    is_identifier(ast, node) && node.text_is(ast, &THIS_NAME)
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
    panic!("Unhandled case in GetElementOrPropertyAccessName")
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
pub fn is_entity_name_expression(ast: &Ast, node: Node) -> bool {
    is_identifier(ast, node) || is_property_access_entity_name_expression(ast, node)
}

// Go: ast/utilities.go:1679 IsPropertyAccessEntityNameExpression
pub fn is_property_access_entity_name_expression(ast: &Ast, node: Node) -> bool {
    is_property_access_expression(ast, node)
        && is_identifier(ast, node.name(ast))
        && is_entity_name_expression(ast, node.expression(ast))
}

// Go: ast/utilities.go:1687 IsDottedName
pub fn is_dotted_name(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::Identifier
        | SyntaxKind::ThisKeyword
        | SyntaxKind::SuperKeyword
        | SyntaxKind::MetaProperty => true,
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ParenthesizedExpression => {
            is_dotted_name(ast, node.expression(ast))
        }
        _ => false,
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
    if s.starts_with('"') && s.ends_with('"') {
        return Some(&s[1..s.len() - 1]);
    }

    // patternPrefix := InternalSymbolNamePrefix + "\""
    let rest = s
        .strip_prefix(INTERNAL_SYMBOL_NAME_PREFIX)?
        .strip_prefix('"')?;
    let marker_index = rest.rfind("\"pattern@")?;
    if marker_index < 1 {
        return None;
    }
    Some(&rest[..marker_index])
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
    find_ancestor(ast, node.parent(ast), |n| is_class_like(ast, n))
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
pub fn is_name_of_heritage_clause_type_reference_ref(ast: &Ast, mut node: NodeRef) -> bool {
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
pub fn is_part_of_type_query(ast: &Ast, mut node: Node) -> bool {
    while node.kind(ast) == SyntaxKind::QualifiedName || node.kind(ast) == SyntaxKind::Identifier {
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
    get_root_declaration(ast, node).kind(ast) == SyntaxKind::Parameter
}

// Go: ast/utilities.go:1866 IsInTopLevelContext
pub fn is_in_top_level_context(ast: &Ast, mut node: Node) -> bool {
    // The name of a class or function declaration is a BindingIdentifier in its surrounding scope.
    if is_identifier(ast, node) {
        let parent = node.parent(ast);
        if (is_class_declaration(ast, parent) || is_function_declaration(ast, parent))
            && parent.name(ast) == node
        {
            node = parent;
        }
    }
    let container = get_this_container(
        ast, node, true,  /*includeArrowFunctions*/
        false, /*includeClassComputedPropertyName*/
    );
    is_source_file(ast, container)
}

// Go: ast/utilities.go:1878 GetThisContainer
pub fn get_this_container(
    ast: &Ast,
    mut node: Node,
    include_arrow_functions: bool,
    include_class_computed_property_name: bool,
) -> Node {
    loop {
        node = node.parent(ast);
        if node.is_nil() {
            panic!("nil parent in getThisContainer");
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
