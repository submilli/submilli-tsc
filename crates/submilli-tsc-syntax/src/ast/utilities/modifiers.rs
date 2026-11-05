//! Modifier flags of a node: the conversion from tokens and the syntactic and
//! combined reads. The checker's cached reads are `checker/symbols/tables.rs`.

use crate::prelude::*;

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
        ast.debug_ensure(
            || modifier_flags == node.modifiers_in(ast, d).modifier_flags(ast),
            "U1 (b) modifier flags column",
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
