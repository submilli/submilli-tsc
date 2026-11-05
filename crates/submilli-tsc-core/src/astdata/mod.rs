//! TypeScript syntax model: `SyntaxKind` and the `*Data` node structs
//! (`ast_generated.rs` and `syntax_kind.rs` come from `tools/ts_ast_codegen`).
//! This was the `ts_ast` crate; `text` was `ts_core`.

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
mod ast_generated;
mod js_string;
mod syntax_kind;
pub mod text;

pub use ast_generated::*;
pub use js_string::{append_js_string, decode_js_string, encode_js_string, normalize_js_string};
pub use syntax_kind::SyntaxKind;

impl NodeData<'_> {
    /// Whether this generated node payload is structurally compatible with a
    /// syntax kind. Most schema names match directly; shared payloads and the
    /// handful of public kind aliases are listed explicitly.
    #[must_use]
    pub fn matches_syntax_kind(self, kind: SyntaxKind) -> bool {
        match self {
            Self::Token(_) => kind.is_token(),
            Self::KeywordExpression(_) => kind.is_keyword_expression(),
            Self::KeywordTypeNode(_) => kind.is_keyword_type(),
            Self::ForInOrOfStatement(_) => {
                matches!(
                    kind,
                    SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement
                )
            }
            Self::CaseOrDefaultClause(_) => {
                matches!(kind, SyntaxKind::CaseClause | SyntaxKind::DefaultClause)
            }
            Self::BindingPattern(_) => matches!(
                kind,
                SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
            ),
            Self::JsDocParameterOrPropertyTag(_) => matches!(
                kind,
                SyntaxKind::JsDocParameterTag | SyntaxKind::JsDocPropertyTag
            ),
            Self::TypeAliasDeclaration(_) => kind == SyntaxKind::TypeAliasDeclaration,
            Self::ImportDeclaration(_) => kind == SyntaxKind::ImportDeclaration,
            Self::ParameterDeclaration(_) => kind == SyntaxKind::Parameter,
            Self::CallSignatureDeclaration(_) => kind == SyntaxKind::CallSignature,
            Self::ConstructSignatureDeclaration(_) => kind == SyntaxKind::ConstructSignature,
            Self::ConstructorDeclaration(_) => kind == SyntaxKind::Constructor,
            Self::GetAccessorDeclaration(_) => kind == SyntaxKind::GetAccessor,
            Self::SetAccessorDeclaration(_) => kind == SyntaxKind::SetAccessor,
            Self::IndexSignatureDeclaration(_) => kind == SyntaxKind::IndexSignature,
            Self::MethodSignatureDeclaration(_) => kind == SyntaxKind::MethodSignature,
            Self::PropertySignatureDeclaration(_) => kind == SyntaxKind::PropertySignature,
            Self::TypeParameterDeclaration(_) => kind == SyntaxKind::TypeParameter,
            Self::TypeAssertion(_) => kind == SyntaxKind::TypeAssertionExpression,
            Self::UnionTypeNode(_) => kind == SyntaxKind::UnionType,
            Self::IntersectionTypeNode(_) => kind == SyntaxKind::IntersectionType,
            Self::ConditionalTypeNode(_) => kind == SyntaxKind::ConditionalType,
            Self::TypeOperatorNode(_) => kind == SyntaxKind::TypeOperator,
            Self::InferTypeNode(_) => kind == SyntaxKind::InferType,
            Self::ArrayTypeNode(_) => kind == SyntaxKind::ArrayType,
            Self::IndexedAccessTypeNode(_) => kind == SyntaxKind::IndexedAccessType,
            Self::TypeReferenceNode(_) => kind == SyntaxKind::TypeReference,
            Self::LiteralTypeNode(_) => kind == SyntaxKind::LiteralType,
            Self::ThisTypeNode(_) => kind == SyntaxKind::ThisType,
            Self::TypePredicateNode(_) => kind == SyntaxKind::TypePredicate,
            Self::TypeQueryNode(_) => kind == SyntaxKind::TypeQuery,
            Self::MappedTypeNode(_) => kind == SyntaxKind::MappedType,
            Self::TypeLiteralNode(_) => kind == SyntaxKind::TypeLiteral,
            Self::TupleTypeNode(_) => kind == SyntaxKind::TupleType,
            Self::OptionalTypeNode(_) => kind == SyntaxKind::OptionalType,
            Self::RestTypeNode(_) => kind == SyntaxKind::RestType,
            Self::ParenthesizedTypeNode(_) => kind == SyntaxKind::ParenthesizedType,
            Self::FunctionTypeNode(_) => kind == SyntaxKind::FunctionType,
            Self::ConstructorTypeNode(_) => kind == SyntaxKind::ConstructorType,
            Self::TemplateLiteralTypeNode(_) => kind == SyntaxKind::TemplateLiteralType,
            Self::ImportTypeNode(_) => kind == SyntaxKind::ImportType,
            _ => self.schema_name() == kind.as_str(),
        }
    }
}

impl NodeFlags {
    /// The parser synthesized this node while representing source grammar.
    pub const REPARSED: Self = Self(1 << 3);

    /// A binder-owned container contains a `this` keyword or `this` type.
    ///
    /// The immutable Rust AST never stores this derived fact in `Node::flags`;
    /// canonical binding retains it in `BoundFile`. Upstream reuses this bit on
    /// identifiers for `IdentifierHasExtendedUnicodeEscape`, so consumers must
    /// not infer the binder fact from a parser-owned identifier flag.
    pub const CONTAINS_THIS: Self = Self(1 << 7);
}

impl ModifierFlags {
    /// An `export` declaration modifier.
    pub const EXPORT: Self = Self(1 << 5);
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
    use std::ops::ControlFlow;

    use crate::astdata::text::TextRange;

    use super::{
        BoxedData, Child, ConditionalExpressionData, DoStatementData, ImportDeclarationData,
        JsDocParameterOrPropertyTagData, ModifierFlags, ModifierList, Node, NodeData, NodeFlags,
        NodeId, NodeList, SourceFileData, SyntaxKind, SyntaxListData,
    };

    thread_local! {
        /// The list table of these tests: node data names a list by its
        /// index in the table of its owner.
        static LISTS: std::cell::RefCell<Vec<Vec<NodeId>>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    fn node_list(nodes: &[u32]) -> NodeList {
        LISTS.with_borrow_mut(|lists| {
            lists.push(nodes.iter().copied().map(NodeId::new).collect());
            NodeList::new(u32::try_from(lists.len() - 1).unwrap())
        })
    }

    fn modifier_list(nodes: &[u32]) -> ModifierList {
        ModifierList {
            list: node_list(nodes),
        }
    }

    /// The node ids that `child` stands for: the node, or the nodes of the
    /// list.
    fn child_ids(child: Child) -> Vec<NodeId> {
        match child {
            Child::Node(id) => vec![id],
            Child::List(l) => LISTS.with_borrow(|lists| lists[l.index()].clone()),
        }
    }

    fn direct_children(data: BoxedData) -> Vec<NodeId> {
        let node = Node {
            kind: SyntaxKind::Unknown,
            flags: NodeFlags::default(),
            range: TextRange::default(),
            parent: None,
            data,
        };
        let mut children = Vec::new();
        node.for_each_child(|child| children.extend(child_ids(child)));
        children
    }

    fn node_ids(nodes: &[u32]) -> Vec<NodeId> {
        nodes.iter().copied().map(NodeId::new).collect()
    }

    #[test]
    fn schema_counts_match_the_spec() {
        assert_eq!(NodeData::SCHEMA_NODE_COUNT, 179);
        assert_eq!(NodeData::SCHEMA_BASE_COUNT, 35);
        assert_eq!(NodeData::SCHEMA_NODE_ALIAS_COUNT, 66);
        assert_eq!(NodeData::SCHEMA_LIST_ALIAS_COUNT, 21);
    }

    #[test]
    fn reparsed_node_flag_matches_upstream_bit() {
        assert_eq!(NodeFlags::REPARSED, NodeFlags(1 << 3));
        assert_eq!(NodeFlags::CONTAINS_THIS, NodeFlags(1 << 7));
        assert_eq!(ModifierFlags::EXPORT, ModifierFlags(1 << 5));
    }

    #[test]
    fn direct_children_preserve_upstream_field_and_list_order() {
        let cases = vec![
            (
                "do statement visits its body before its condition",
                BoxedData::DoStatement(Box::new(DoStatementData {
                    expression: NodeId::new(2),
                    statement: NodeId::new(1),
                })),
                node_ids(&[1, 2]),
            ),
            (
                "conditional expression includes punctuation tokens",
                BoxedData::ConditionalExpression(Box::new(ConditionalExpressionData {
                    colon_token: NodeId::new(4),
                    condition: NodeId::new(1),
                    question_token: NodeId::new(2),
                    when_false: NodeId::new(5),
                    when_true: NodeId::new(3),
                })),
                node_ids(&[1, 2, 3, 4, 5]),
            ),
            (
                "modifier and node lists flatten in place",
                BoxedData::ImportDeclaration(Box::new(ImportDeclarationData {
                    attributes: Some(NodeId::new(6)),
                    import_clause: Some(NodeId::new(3)),
                    module_specifier: NodeId::new(5),
                    modifiers: Some(modifier_list(&[1, 2])),
                })),
                node_ids(&[1, 2, 3, 5, 6]),
            ),
            (
                "source-file statements precede end-of-file",
                BoxedData::SourceFile(Box::new(SourceFileData {
                    end_of_file_token: NodeId::new(4),
                    statements: node_list(&[1, 2, 3]),
                })),
                node_ids(&[1, 2, 3, 4]),
            ),
            (
                "raw syntax-list children retain their order",
                BoxedData::SyntaxList(Box::new(SyntaxListData {
                    children: node_ids(&[3, 1, 2]),
                })),
                node_ids(&[3, 1, 2]),
            ),
        ];

        for (description, data, expected) in cases {
            assert_eq!(direct_children(data), expected, "{description}");
        }
    }

    #[test]
    fn jsdoc_parameter_child_order_uses_runtime_name_position() {
        for (is_name_first, expected) in [
            (true, node_ids(&[1, 2, 3, 4, 5])),
            (false, node_ids(&[1, 3, 2, 4, 5])),
        ] {
            let data =
                BoxedData::JsDocParameterOrPropertyTag(Box::new(JsDocParameterOrPropertyTagData {
                    comment: Some(node_list(&[4, 5])),
                    is_bracketed: false,
                    is_name_first,
                    tag_name: NodeId::new(1),
                    type_expression: Some(NodeId::new(3)),
                    name: NodeId::new(2),
                }));
            assert_eq!(direct_children(data), expected);
        }
    }

    #[test]
    fn try_for_each_child_stops_at_the_first_break() {
        let node = Node {
            kind: SyntaxKind::SourceFile,
            flags: NodeFlags::default(),
            range: TextRange::default(),
            parent: None,
            data: BoxedData::SourceFile(Box::new(SourceFileData {
                end_of_file_token: NodeId::new(4),
                statements: node_list(&[1, 2, 3]),
            })),
        };
        let mut visited = Vec::new();
        let result = node.try_for_each_child(|child| {
            for child in child_ids(child) {
                visited.push(child);
                if child == NodeId::new(2) {
                    return ControlFlow::Break(child);
                }
            }
            ControlFlow::Continue(())
        });

        assert_eq!(result, ControlFlow::Break(NodeId::new(2)));
        assert_eq!(visited, node_ids(&[1, 2]));
    }
}
