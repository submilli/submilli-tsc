//! Go `*ast.Node` methods, `NodeList`, `ModifierList`, `core.TextRange`,
//! subtree facts, access kinds and the `ast.SourceFile` accessors from pinned
//! typescript-go `internal/ast/ast.go` (and `internal/core/text.go` for
//! `TextRange`).
//!
//! Go reads the AST without a context. Here every read takes `ast: &Ast` as
//! the first parameter after the receiver (`docs/architecture.md`), and reaches
//! the parsed astdata arena through it (`ast/store.rs` `loaded_file`). Nodes of a
//! ported-parser file are read from its node store (`ast/store.rs`), and
//! factory nodes from the synthetic arena (`ast/synthetic.rs`).
//!
//! PORT: Go methods that panic with "Unhandled case in Node.X" return nil,
//! an empty list or "" here (docs/architecture.md "AST reads"). They also cover every node
//! struct that has the Go field of the same name, because `fields.rs` does not
//! generate accessors for names that clash with Go `Node` methods.
//!
//! PORT: the factories (`New*`), `Clone`, `VisitEachChild`, the printer, the
//! `MutableNode` setters and the `AsFlow*` casts are out of scope.

use crate::ast::synthetic::{list_of, modifiers_of, with_data};
use crate::astdata::NodeData;
use crate::prelude::*;

// ──────────────────────────────────────────────────────────────────────
// Arena helpers
// ──────────────────────────────────────────────────────────────────────

/// The astdata id of `n`.
// PORT: `Node::node_id` in core.rs passes a usize to `NodeId::new(u32)`, so
// this file computes the id itself.
fn nid(n: Node) -> crate::astdata::NodeId {
    let [b0, b1, b2, b3, ..] = n.0.to_le_bytes();
    crate::astdata::NodeId::new(u32::from_le_bytes([b0, b1, b2, b3]).wrapping_sub(1))
}

/// The selector result for a list field (see `list_of!`): `req` for a
/// required list, `opt` for an optional one, `mods` for an optional modifier
/// list.
macro_rules! sel_field {
    (req, $x:expr) => {
        Some(AnyList::Nodes(&$x))
    };
    (opt, $x:expr) => {
        $x.as_ref().map(AnyList::Nodes)
    };
    (mods, $x:expr) => {
        $x.as_ref().map(AnyList::Modifiers)
    };
}

/// Go `nil` for an optional child.
fn opt(ast: &Ast, file: usize, id: Option<crate::astdata::NodeId>) -> Node {
    match id {
        Some(id) => Node::new(ast, file, id),
        None => Node::NIL,
    }
}

/// A required child.
fn req(ast: &Ast, file: usize, id: crate::astdata::NodeId) -> Node {
    Node::new(ast, file, id)
}

/// A list read from the data of node `n`, parsed or synthetic, as a
/// `NodeList` handle (`data_list`). Go `nil` when `None`. Code that walks
/// the lists of node data it reads in a scope (subtree facts, the child walk
/// of a synthetic node) reads them this way; accessors read them with
/// `list_of!` instead.
#[derive(Clone, Copy)]
struct DataList {
    list: NodeList,
}

impl DataList {
    /// A required list.
    fn req(ast: &Ast, n: Node, l: &crate::astdata::NodeList) -> Self {
        Self {
            list: data_list(ast, n, *l),
        }
    }

    /// An optional list.
    fn opt(ast: &Ast, n: Node, l: &Option<crate::astdata::NodeList>) -> Self {
        Self {
            list: l.map_or(NodeList::NIL, |l| data_list(ast, n, l)),
        }
    }

    /// The list of an optional modifier list.
    fn mods(ast: &Ast, n: Node, m: &Option<crate::astdata::ModifierList>) -> Self {
        Self {
            list: m.map_or(NodeList::NIL, |m| data_list(ast, n, m.list)),
        }
    }

    /// Go `list != nil` (see `NodeList::is_nil`).
    fn is_some(self) -> bool {
        self.list.is_some()
    }

    /// The nodes of the list, in order, as `NodeList::nodes` gives them.
    /// Empty when nil.
    fn nodes(self, ast: &Ast) -> NodeSliceIter<'_> {
        self.list.nodes(ast).iter()
    }
}

/// `ModifierList::modifier_flags` of modifier list field `m` of the data of
/// node `n` (store or synthetic).
fn in_place_modifier_flags(
    ast: &Ast,
    n: Node,
    m: &Option<crate::astdata::ModifierList>,
) -> ModifierFlags {
    m.map_or(ModifierFlags::NONE, |m| {
        data_modifiers(ast, n, m).modifier_flags(ast)
    })
}

/// True when data variant `$v` fits a node of kind `$k`. This mirrors
/// `crate::astdata::NodeData::matches_syntax_kind`: a variant named like a kind fits
/// that kind, and the other variants are listed here. A variant that is not
/// listed and is not named like a kind does not compile.
macro_rules! variant_has_kind {
    (Token, $k:expr) => {
        $k.is_token()
    };
    (KeywordExpression, $k:expr) => {
        $k.is_keyword_expression()
    };
    (KeywordTypeNode, $k:expr) => {
        $k.is_keyword_type()
    };
    (ForInOrOfStatement, $k:expr) => {
        matches!($k, SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement)
    };
    (CaseOrDefaultClause, $k:expr) => {
        matches!($k, SyntaxKind::CaseClause | SyntaxKind::DefaultClause)
    };
    (BindingPattern, $k:expr) => {
        matches!(
            $k,
            SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
        )
    };
    (JsDocParameterOrPropertyTag, $k:expr) => {
        matches!(
            $k,
            SyntaxKind::JsDocParameterTag | SyntaxKind::JsDocPropertyTag
        )
    };
    (ParameterDeclaration, $k:expr) => {
        $k == SyntaxKind::Parameter
    };
    (CallSignatureDeclaration, $k:expr) => {
        $k == SyntaxKind::CallSignature
    };
    (ConstructSignatureDeclaration, $k:expr) => {
        $k == SyntaxKind::ConstructSignature
    };
    (ConstructorDeclaration, $k:expr) => {
        $k == SyntaxKind::Constructor
    };
    (GetAccessorDeclaration, $k:expr) => {
        $k == SyntaxKind::GetAccessor
    };
    (SetAccessorDeclaration, $k:expr) => {
        $k == SyntaxKind::SetAccessor
    };
    (IndexSignatureDeclaration, $k:expr) => {
        $k == SyntaxKind::IndexSignature
    };
    (MethodSignatureDeclaration, $k:expr) => {
        $k == SyntaxKind::MethodSignature
    };
    (PropertySignatureDeclaration, $k:expr) => {
        $k == SyntaxKind::PropertySignature
    };
    (TypeParameterDeclaration, $k:expr) => {
        $k == SyntaxKind::TypeParameter
    };
    (TypeAssertion, $k:expr) => {
        $k == SyntaxKind::TypeAssertionExpression
    };
    (UnionTypeNode, $k:expr) => {
        $k == SyntaxKind::UnionType
    };
    (IntersectionTypeNode, $k:expr) => {
        $k == SyntaxKind::IntersectionType
    };
    (ConditionalTypeNode, $k:expr) => {
        $k == SyntaxKind::ConditionalType
    };
    (TypeOperatorNode, $k:expr) => {
        $k == SyntaxKind::TypeOperator
    };
    (InferTypeNode, $k:expr) => {
        $k == SyntaxKind::InferType
    };
    (ArrayTypeNode, $k:expr) => {
        $k == SyntaxKind::ArrayType
    };
    (IndexedAccessTypeNode, $k:expr) => {
        $k == SyntaxKind::IndexedAccessType
    };
    (TypeReferenceNode, $k:expr) => {
        $k == SyntaxKind::TypeReference
    };
    (LiteralTypeNode, $k:expr) => {
        $k == SyntaxKind::LiteralType
    };
    (ThisTypeNode, $k:expr) => {
        $k == SyntaxKind::ThisType
    };
    (TypePredicateNode, $k:expr) => {
        $k == SyntaxKind::TypePredicate
    };
    (TypeQueryNode, $k:expr) => {
        $k == SyntaxKind::TypeQuery
    };
    (MappedTypeNode, $k:expr) => {
        $k == SyntaxKind::MappedType
    };
    (TypeLiteralNode, $k:expr) => {
        $k == SyntaxKind::TypeLiteral
    };
    (TupleTypeNode, $k:expr) => {
        $k == SyntaxKind::TupleType
    };
    (OptionalTypeNode, $k:expr) => {
        $k == SyntaxKind::OptionalType
    };
    (RestTypeNode, $k:expr) => {
        $k == SyntaxKind::RestType
    };
    (ParenthesizedTypeNode, $k:expr) => {
        $k == SyntaxKind::ParenthesizedType
    };
    (FunctionTypeNode, $k:expr) => {
        $k == SyntaxKind::FunctionType
    };
    (ConstructorTypeNode, $k:expr) => {
        $k == SyntaxKind::ConstructorType
    };
    (TemplateLiteralTypeNode, $k:expr) => {
        $k == SyntaxKind::TemplateLiteralType
    };
    (ImportTypeNode, $k:expr) => {
        $k == SyntaxKind::ImportType
    };
    ($v:ident, $k:expr) => {
        $k == SyntaxKind::$v
    };
}

/// True when `n` is a published store node whose kind fits none of the listed
/// data variants. Such a node cannot hold the field, so the accessor gives
/// its default without loading the node data.
// Store data always fits the header kind (`alloc_store_node`). `Unknown` is
// also the kind of nil and alias slots, so it takes the data path, which
// keeps its panics.
macro_rules! kind_lacks_data {
    ($ast:expr, $n:expr, [$($v:ident),+]) => {
        match frozen_store_kind($ast, $n) {
            Some(kind) => kind != SyntaxKind::Unknown $(&& !variant_has_kind!($v, kind))+,
            None => false,
        }
    };
}

/// The data match of `by_data!`: `$data` is the loaded data of a node of
/// file `$file_in`. The arms are those of `by_data!`.
macro_rules! match_data {
    ($file_in:expr, $data:expr, $def:expr, $([$($v:ident),+ $(,)?] => |$file:ident, $d:ident| $e:expr),+ $(,)?) => {{
        let file: usize = $file_in;
        match $data {
            $($(NodeData::$v($d) => {
                let $file = file;
                $e
            })+)+
            _ => $def,
        }
    }};
}

/// True when `$k`, the kind of a published store node, fits none of the
/// data variants `$v`: `kind_lacks_data!` on a kind that the caller read.
macro_rules! kind_lacks_variants {
    ($k:expr, [$($v:ident),+]) => {{
        let kind: SyntaxKind = $k;
        kind != SyntaxKind::Unknown $(&& !variant_has_kind!($v, kind))+
    }};
}

/// `read_scoped_ast_node` with the nil check of `with_data!`: the node data
/// read of a node that is not a published store node with data
/// (`FrozenNode::data`). Nil reads `NO_NODE_DATA` with an internal error
/// latched (Go dereferences nil).
#[inline]
pub(crate) fn read_data_miss<R>(ast: &Ast, n: Node, read: impl FnOnce(NodeData<'_>) -> R) -> R {
    if n.is_nil() {
        crate::ast::store::no_node_read(ast, n);
        return read(crate::ast::store::NO_NODE_DATA);
    }
    crate::ast::synthetic::read_scoped_ast_node(ast, n, read)
}

/// Go field read by node data variant, with the context `$ast`. Each arm lists
/// `NodeData` variants, binds the variant data to `$d` and the node's file to
/// `$file`, and evaluates `$e`. Other variants give `$def`.
///
/// PERF: a published store node whose kind fits no listed variant gives `$def`
/// from its node record (`kind_lacks_data!`), without the pointer
/// chase to its astdata node and data.
// PERF: noderead2. The kind test and the node data read share one block
// lookup (`FrozenNode`), as Go reads `n.Kind` and `n.data` from one struct.
macro_rules! by_data {
    ($ast:expr, $n:expr, $def:expr, $([$($v:ident),+ $(,)?] => |$file:ident, $d:ident| $e:expr),+ $(,)?) => {{
        let node: Node = $n;
        let frozen = frozen_store_node($ast, node);
        match frozen {
            Some(f) if kind_lacks_variants!(f.kind(), [$($($v),+),+]) => {
                $ast.debug_ensure(
                    || !with_data!($ast, node, |d| matches!(d, $($(NodeData::$v(_))|+)|+)),
                    "a node whose kind lacks the field has it in its data",
                );
                $def
            }
            _ => match frozen.and_then(FrozenNode::data) {
                Some(d) => match_data!(node.file_index(), d, $def, $([$($v),+] => |$file, $d| $e),+),
                None => read_data_miss($ast, node, |d| {
                    match_data!(node.file_index(), d, $def, $([$($v),+] => |$file, $d| $e),+)
                }),
            },
        }
    }};
}

/// `by_data!` for arms that read child nodes: each arm binds `$ids`, the
/// `ChildIds` of the node, in place of its file. A published store node
/// gives its kind, node data and child ids from one block lookup.
// PERF: noderead2. `by_data!` and then `Node::new` for the child were two
// block lookups (three before `by_data!` shared one).
macro_rules! by_child_ids {
    ($ast:expr, $n:expr, $def:expr, $([$($v:ident),+ $(,)?] => |$ids:ident, $d:ident| $e:expr),+ $(,)?) => {{
        let node: Node = $n;
        let frozen = frozen_store_node($ast, node);
        match frozen {
            Some(f) if kind_lacks_variants!(f.kind(), [$($($v),+),+]) => {
                $ast.debug_ensure(
                    || !with_data!($ast, node, |d| matches!(d, $($(NodeData::$v(_))|+)|+)),
                    "a node whose kind lacks the field has it in its data",
                );
                $def
            }
            _ => match frozen.and_then(|f| Some((f.data()?, f.ids()))) {
                Some((d, ids)) => {
                    match_ids!(ChildIds::Frozen(ids), d, $def, $([$($v),+] => |$ids, $d| $e),+)
                }
                None => read_data_miss($ast, node, |d| {
                    let ids = ChildIds::File(node.file_index());
                    match_ids!(ids, d, $def, $([$($v),+] => |$ids, $d| $e),+)
                }),
            },
        }
    }};
}

/// The data match of `by_child_ids!`: `match_data!` with the `ChildIds`
/// `$ids_in` in place of the file.
macro_rules! match_ids {
    ($ids_in:expr, $data:expr, $def:expr, $([$($v:ident),+ $(,)?] => |$ids:ident, $d:ident| $e:expr),+ $(,)?) => {{
        let ids: ChildIds = $ids_in;
        match $data {
            $($(NodeData::$v($d) => {
                let $ids = ids;
                $e
            })+)+
            _ => $def,
        }
    }};
}

/// Go list field read by node data variant: each arm lists `NodeData`
/// variants and the field (`req`, `opt` or `mods`, see `sel_field!`).
/// `$of` is `list_of` or `modifiers_of`. Other variants give `$def`. The
/// `kind_lacks_data!` shortcut is the same as in `by_data!`.
// PERF: noderead2. One block lookup for the kind test, the node data and
// the list table, as in `by_data!`.
macro_rules! list_by_data {
    ($ast:expr, $n:expr, $of:ident, $def:expr, $([$($v:ident),+ $(,)?] => $how:ident $field:ident),+ $(,)?) => {{
        let node: Node = $n;
        let frozen = frozen_store_node($ast, node);
        match frozen {
            Some(f) if kind_lacks_variants!(f.kind(), [$($($v),+),+]) => $def,
            _ => frozen_list_of!($of, $ast, node, frozen, |d| match d {
                $($(NodeData::$v(d) => Some(sel_field!($how, d.$field)),)+)+
                _ => None,
            })
            .unwrap_or($def),
        }
    }};
}

/// `list_of!` (or `modifiers_of!`, `$of`) on node `$n`, whose
/// `frozen_store_node` the caller already read as `$frozen`: the node data
/// and the list table of a published store node come from that lookup. Any
/// other node reads through `$of!`.
macro_rules! frozen_list_of {
    (list_of, $ast:expr, $n:expr, $frozen:expr, |$d:ident| $body:expr) => {
        frozen_list_of!(@read list_of, $ast, $n, $frozen, |$d| $body, NodeList, nodes)
    };
    (modifiers_of, $ast:expr, $n:expr, $frozen:expr, |$d:ident| $body:expr) => {
        frozen_list_of!(@read modifiers_of, $ast, $n, $frozen, |$d| $body, ModifierList, modifiers)
    };
    (@read $of:ident, $ast:expr, $n:expr, $frozen:expr, |$d:ident| $body:expr, $list:ident, $as:ident) => {{
        let n__: Node = $n;
        let frozen__: Option<FrozenNode> = $frozen;
        match frozen__.and_then(|f| Some((f.data()?, f.lists()))) {
            Some((data__, lists__)) => {
                let $d: NodeData<'_> = data__;
                let found: Option<Option<crate::ast::synthetic::AnyList<'_>>> = $body;
                found.map(|l| {
                    $list::from_table(
                        $ast,
                        n__.file_index(),
                        lists__,
                        l.and_then(|l| crate::ast::synthetic::AnyList::$as(l).into()),
                    )
                })
            }
            None => $of!($ast, n__, |$d| $body),
        }
    }};
}

/// How the child ids in the node data of one node become handles
/// (`Node::new(file, id)`): from the block that the data read
/// already looked up (`FrozenIds`), or through `Node::new` for a node that
/// is not a published store node with node data.
#[derive(Clone, Copy)]
pub(crate) enum ChildIds<'a> {
    Frozen(FrozenIds<'a>),
    File(usize),
}

impl ChildIds<'_> {
    /// `Node::new(file, id)`.
    #[inline(always)]
    pub(crate) fn node(self, ast: &Ast, id: crate::astdata::NodeId) -> Node {
        match self {
            ChildIds::Frozen(ids) => {
                let n = ids.node(id);
                ast.debug_ensure(
                    || {
                        let (FrozenIds::Direct { base } | FrozenIds::Records { base, .. }) = ids;
                        n == Node::new(ast, (base >> 32) as usize, id)
                    },
                    "ChildIds",
                );
                n
            }
            ChildIds::File(file) => Node::new(ast, file, id),
        }
    }

    /// Go `nil` for an optional child, else `node`.
    #[inline(always)]
    pub(crate) fn opt(self, ast: &Ast, id: Option<crate::astdata::NodeId>) -> Node {
        match id {
            Some(id) => self.node(ast, id),
            None => Node::NIL,
        }
    }
}

/// The node data and the child ids of published store node `n`, from one
/// block lookup, or `None` for any other node (read it with the
/// accessors). For a hot site that reads a few fields of one node.
#[inline]
#[must_use]
pub fn frozen_data_ids(ast: &Ast, n: Node) -> Option<(NodeData<'_>, FrozenIds<'_>)> {
    let f = frozen_store_node(ast, n)?;
    Some((f.data()?, f.ids()))
}

/// `with_data!` that also binds `$ids`, the `ChildIds` of node `$n`: a
/// published store node gives its node data and child ids from one block
/// lookup. The Go field accessors of `fields.rs` read through it.
// PERF: noderead2. `with_data!` and then `Node::new` for the child were
// two block lookups for a Go `n.AsX().Field` read.
macro_rules! with_child_ids {
    ($ast:expr, $n:expr, |$d:ident, $ids:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::frozen_store_node($ast, n__).and_then(|f| Some((f.data()?, f.ids()))) {
            Some((data__, ids__)) => {
                let $d: $crate::astdata::NodeData<'_> = data__;
                let $ids = $crate::ast::ChildIds::Frozen(ids__);
                $body
            }
            None => $crate::ast::read_data_miss($ast, n__, |data__| {
                let $d: $crate::astdata::NodeData<'_> = data__;
                let $ids = $crate::ast::ChildIds::File(n__.file_index());
                $body
            }),
        }
    }};
}
pub(crate) use with_child_ids;

/// True when `d` is the data of parsed node `n` (the `_in` debug checks).
fn is_data_of(ast: &Ast, d: NodeData<'_>, n: Node) -> bool {
    published_ast_node(ast, n).is_some_and(|data| d.same(data))
}

/// Defines one Go field accessor as two `Node` methods from one arm list:
/// `$name(self, $ast)` reads the node like `by_data!`, and
/// `$name_in(self, $ast, d)` reads `d`, the data of the same node, which the
/// caller already loaded
/// with `parsed_node_data`. `$n` names the node in the arms. The arms are
/// those of `by_data!`. With `d` `None` (an unpublished node, `LoadedData`)
/// `$name_in` is `$name`.
///
/// PERF: query Q7-3. Each `$name` call repeats the `FROZEN` lookup, the
/// kind-table test and the data load. A caller that reads several fields of
/// one node (the binder) loads the data once and calls the `_in` methods.
/// Both methods give the same result.
macro_rules! data_accessor {
    (
        $(#[$attr:meta])*
        $vis:vis fn $name:ident, $name_in:ident($ast:ident, $n:ident) -> $ty:ty {
            $def:expr,
            $([$($v:ident),+ $(,)?] => |$file:ident, $d:ident| $e:expr),+ $(,)?
        }
    ) => {
        $(#[$attr])*
        #[must_use]
        $vis fn $name(self, $ast: &Ast) -> $ty {
            let $n: Node = self;
            by_data!($ast, $n, $def, $([$($v),+] => |$file, $d| $e),+)
        }

        #[doc = concat!("`Node::", stringify!($name), "` on `d`, the data of this node that the caller already loaded with `parsed_node_data` (see `data_accessor!`).")]
        #[must_use]
        $vis fn $name_in(self, $ast: &Ast, d: LoadedData) -> $ty {
            let Some(d) = d else {
                return self.$name($ast);
            };
            let $n: Node = self;
            $ast.debug_ensure(|| is_data_of($ast, d, $n), "data of another node");
            match_data!($n.file_index(), d, $def, $([$($v),+] => |$file, $d| $e),+)
        }
    };
}

/// Expands `$mac! { $($args)* [variants] }` with the `NodeData` variants
/// that hold a Go `Modifiers()` list. `Node::modifiers` and the U1 (b) store
/// column (`store_node_modifier_list`) both take the list from here, so they
/// agree by construction.
macro_rules! modifiers_variants {
    ($mac:ident! { $($args:tt)* }) => {
        $mac! {
            $($args)*
            [
                ArrowFunction,
                ClassDeclaration,
                ClassExpression,
                ClassStaticBlockDeclaration,
                ConstructorDeclaration,
                ConstructorTypeNode,
                EnumDeclaration,
                EnumMember,
                ExportAssignment,
                ExportDeclaration,
                FunctionDeclaration,
                FunctionExpression,
                FunctionTypeNode,
                GetAccessorDeclaration,
                SetAccessorDeclaration,
                ImportDeclaration,
                ImportEqualsDeclaration,
                IndexSignatureDeclaration,
                InterfaceDeclaration,
                MethodDeclaration,
                MethodSignatureDeclaration,
                MissingDeclaration,
                ModuleDeclaration,
                NamespaceExportDeclaration,
                ParameterDeclaration,
                PropertyAssignment,
                PropertyDeclaration,
                PropertySignatureDeclaration,
                ShorthandPropertyAssignment,
                TypeAliasDeclaration,
                TypeParameterDeclaration,
                VariableStatement
            ]
        }
    };
}

/// `Node::modifiers` and `Node::modifiers_in` over the `modifiers_variants!`
/// list, as `data_accessor!` does for other fields. The list is a handle, so
/// `modifiers` reads it with `modifiers_of!` (`list_by_data!`), not
/// `by_data!`.
macro_rules! modifiers_accessor {
    ([$($v:ident),+ $(,)?]) => {
        #[must_use]
        pub fn modifiers(self, ast: &Ast) -> ModifierList {
            list_by_data!(ast, self, modifiers_of, ModifierList::NIL, [$($v),+] => mods modifiers)
        }

        /// `Node::modifiers` on `d`, the data of this node that the caller
        /// already loaded with `parsed_node_data` (see `data_accessor!`).
        #[must_use]
        pub fn modifiers_in(self, ast: &Ast, d: LoadedData) -> ModifierList {
            let Some(d) = d else {
                return self.modifiers(ast);
            };
            ast.debug_ensure(|| is_data_of(ast, d, self), "data of another node");
            match_data!(
                self.file_index(),
                d,
                ModifierList::NIL,
                [$($v),+] => |_f, d| d.modifiers.map_or(ModifierList::NIL, |m| data_modifiers(ast, self, m))
            )
        }
    };
}

/// `store_node_modifier_list` over the `modifiers_variants!` list.
macro_rules! store_node_modifier_list_fn {
    ([$($v:ident),+ $(,)?]) => {
        /// U1 (b): the own modifier list field of `data`, the data of a store
        /// node of kind `kind`, or `None` when the node has none. The kind
        /// test comes first, so most nodes are not loaded (the `NodeKids`
        /// modifier word).
        #[inline]
        pub(crate) fn store_node_modifier_list(
            kind: SyntaxKind,
            data: NodeData<'_>,
        ) -> Option<crate::astdata::ModifierList> {
            let mut has_list = false;
            $(has_list |= variant_has_kind!($v, kind);)+
            if !has_list {
                return None;
            }
            match data {
                $(NodeData::$v(d) => d.modifiers,)+
                _ => None,
            }
        }
    };
}

modifiers_variants!(store_node_modifier_list_fn! {});

/// U1 (b): `ModifierList::modifier_flags` of the own modifier list of
/// `data`, the data of a store node of kind `kind`, as bits: the value
/// `Node::modifiers().modifier_flags()` gives for it (store lists hold their
/// Go flags). `flags` gives the flags of a list field (from the list table
/// of the store). 0 when the node has no list.
pub(crate) fn store_node_modifier_bits(
    kind: SyntaxKind,
    data: NodeData<'_>,
    flags: impl FnOnce(crate::astdata::ModifierList) -> u32,
) -> u32 {
    store_node_modifier_list(kind, data).map_or(0, flags)
}

// U4 (CH6, bind A): the plain field arms of Go `Name()`, `Expression()`,
// `PostfixToken()` and the own `QuestionToken` field. Each macro takes
// `$mac!($($pre)*)` and calls `$mac! { $($pre)* arms }`: it appends its arms
// to the tokens `$pre`, which end with a comma. The braces let the call
// expand to items (in `impl Node`) as well as to an expression. Each arm
// lists `NodeData` variants and reads the field with `$opt` (a field that
// can be nil) or `$req` (a required field), which get `$cx` first: the
// context for an accessor, `()` for the store column, which reads no node.
// The accessors and the store
// column (`store_node_children`) both take the arms from here, so they
// agree by construction. The special arms (QualifiedName,
// CaseOrDefaultClause) stay with the accessors; the column marks those
// kinds unknown.

/// The plain arms of Go `Name()` (see above).
macro_rules! name_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {
        $mac! {
            $($pre)*
            [
                BindingElement,
                ClassDeclaration,
                ClassExpression,
                FunctionDeclaration,
                FunctionExpression,
                ImportClause,
                JsDocCallbackTag,
                JsDocLink,
                JsDocLinkCode,
                JsDocLinkPlain,
                JsDocTypedefTag,
            ] => |f, d| $opt($cx, f, d.name),
            [
                EnumDeclaration,
                EnumMember,
                ExportSpecifier,
                GetAccessorDeclaration,
                SetAccessorDeclaration,
                ImportAttribute,
                ImportEqualsDeclaration,
                ImportSpecifier,
                InterfaceDeclaration,
                JsDocNameReference,
                JsDocParameterOrPropertyTag,
                MetaProperty,
                MethodDeclaration,
                MethodSignatureDeclaration,
                ModuleDeclaration,
                NamedTupleMember,
                NamespaceExport,
                NamespaceExportDeclaration,
                NamespaceImport,
                ParameterDeclaration,
                PropertyAccessExpression,
                PropertyAssignment,
                PropertyDeclaration,
                PropertySignatureDeclaration,
                ShorthandPropertyAssignment,
                TypeAliasDeclaration,
                TypeParameterDeclaration,
                VariableDeclaration,
            ] => |f, d| $req($cx, f, d.name),
        }
    };
}

/// The plain arms of Go `Expression()` (see above).
// PORT: also covers TypeParameterDeclaration and SyntheticReferenceExpression,
// whose Go `Expression` fields have no generated accessor.
macro_rules! expression_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {
        $mac! {
            $($pre)*
            [
                PropertyAccessExpression,
                ElementAccessExpression,
                ParenthesizedExpression,
                CallExpression,
                NewExpression,
                ExpressionWithTypeArguments,
                ComputedPropertyName,
                NonNullExpression,
                TypeAssertion,
                AsExpression,
                SatisfiesExpression,
                TypeOfExpression,
                SpreadAssignment,
                SpreadElement,
                TemplateSpan,
                DeleteExpression,
                VoidExpression,
                AwaitExpression,
                PartiallyEmittedExpression,
                IfStatement,
                DoStatement,
                WhileStatement,
                WithStatement,
                ForInOrOfStatement,
                SwitchStatement,
                ExpressionStatement,
                ThrowStatement,
                ExternalModuleReference,
                ExportAssignment,
                Decorator,
                SyntheticReferenceExpression,
            ] => |f, d| $req($cx, f, d.expression),
            [
                YieldExpression,
                ReturnStatement,
                TypeParameterDeclaration,
            ] => |f, d| $opt($cx, f, d.expression),
        }
    };
}

/// The arms of Go `PostfixToken()` (see above).
macro_rules! postfix_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident) => {
        $mac! {
            $($pre)*
            [
                MethodDeclaration,
                ShorthandPropertyAssignment,
                MethodSignatureDeclaration,
                PropertySignatureDeclaration,
                PropertyAssignment,
                PropertyDeclaration,
                EnumMember,
                GetAccessorDeclaration,
                SetAccessorDeclaration,
            ] => |f, d| $opt($cx, f, d.postfix_token),
        }
    };
}

/// The arms of the node's own Go `QuestionToken` field, the first step of
/// Go `QuestionToken()` (see above).
macro_rules! question_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {
        $mac! {
            $($pre)*
            [
                ParameterDeclaration,
                MappedTypeNode,
                NamedTupleMember,
            ] => |f, d| $opt($cx, f, d.question_token),
            [ConditionalExpression] => |f, d| $req($cx, f, d.question_token),
        }
    };
}

// C2: the arms of Go `Type()`, `Initializer()` and `TypeArgumentList()`,
// shared by the accessors and the `typed` field of the store column
// (`store_node_children`) in the same way as the U4 arms above. Every arm
// is a plain field read.

/// The arms of Go `Type()` (see above).
// PORT: also covers JsDocVariadicType, whose Go `Type` field has no
// generated accessor.
macro_rules! type_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {
        $mac! {
            $($pre)*
            [JsDocParameterOrPropertyTag] => |f, d| $opt($cx, f, d.type_expression),
            [IndexSignatureDeclaration] => |f, d| $req($cx, f, d.type_),
            [
                VariableDeclaration,
                ParameterDeclaration,
                PropertyDeclaration,
                TypePredicateNode,
                MappedTypeNode,
                ArrowFunction,
                CallSignatureDeclaration,
                ConstructSignatureDeclaration,
                ConstructorDeclaration,
                FunctionDeclaration,
                FunctionExpression,
                GetAccessorDeclaration,
                SetAccessorDeclaration,
                JsDocSignature,
                MethodDeclaration,
                MethodSignatureDeclaration,
                FunctionTypeNode,
                ConstructorTypeNode,
            ] => |f, d| $opt($cx, f, d.type_),
            [
                PropertySignatureDeclaration,
                ParenthesizedTypeNode,
                TypeOperatorNode,
                TypeAssertion,
                AsExpression,
                SatisfiesExpression,
                TypeAliasDeclaration,
                NamedTupleMember,
                OptionalTypeNode,
                RestTypeNode,
                TemplateLiteralTypeSpan,
                JsDocTypeExpression,
                JsDocNullableType,
                JsDocNonNullableType,
                JsDocOptionalType,
                JsDocVariadicType,
            ] => |f, d| $req($cx, f, d.type_),
        }
    };
}

/// The arms of Go `Initializer()` (see above).
macro_rules! initializer_arms {
    ($mac:ident!($($pre:tt)*), $cx:tt, $opt:ident, $req:ident) => {
        $mac! {
            $($pre)*
            [
                VariableDeclaration,
                ParameterDeclaration,
                BindingElement,
                PropertyDeclaration,
                EnumMember,
                ForStatement,
            ] => |f, d| $opt($cx, f, d.initializer),
            [
                PropertySignatureDeclaration,
                PropertyAssignment,
                ForInOrOfStatement,
            ] => |f, d| $req($cx, f, d.initializer),
        }
    };
}

/// The arms of Go `TypeArgumentList()` (see above). `$list` reads the
/// optional list field.
macro_rules! type_arguments_arms {
    ($mac:ident!($($pre:tt)*), $list:ident) => {
        $mac! {
            $($pre)*
            [
                CallExpression,
                NewExpression,
                TaggedTemplateExpression,
                TypeReferenceNode,
                ExpressionWithTypeArguments,
                ImportTypeNode,
                TypeQueryNode,
            ] => |f, d| $list(f, &d.type_arguments),
        }
    };
}

/// `Node::initializer_data` and `Node::initializer_data_in`: Go
/// `Initializer()` from the node data, over the `initializer_arms!` arms.
macro_rules! initializer_data_accessor {
    ($ast:ident; $($arms:tt)*) => {
        data_accessor! {
            fn initializer_data, initializer_data_in($ast, n) -> Node {
                Node::NIL,
                $($arms)*
            }
        }
    };
}

/// One `match_data!` over the expression, postfix and own question arms for
/// the `other` entry of `store_node_children`: `Some((tag, id))`, or `None`
/// for unknown. The three field sets have disjoint variants, so one match
/// covers them (a variant in two sets would be an unreachable pattern). The
/// `@` steps collect the arms of each list macro in turn.
macro_rules! other_column_match {
    (@expression $data:expr, $expr_opt:ident, $expr_req:ident, $postfix:ident, $q_opt:ident, $q_req:ident) => {
        expression_arms!(
            other_column_match!(@postfix $data, $postfix, $q_opt, $q_req,),
            (),
            $expr_opt,
            $expr_req
        )
    };
    (@postfix $data:expr, $postfix:ident, $q_opt:ident, $q_req:ident, $($arms:tt)*) => {
        postfix_arms!(other_column_match!(@question $data, $q_opt, $q_req, $($arms)*), (), $postfix)
    };
    (@question $data:expr, $q_opt:ident, $q_req:ident, $($arms:tt)*) => {
        question_arms!(other_column_match!(@match $data, $($arms)*), (), $q_opt, $q_req)
    };
    (@match $data:expr, $($arms:tt)*) => {
        match_data!(
            0,
            $data,
            // A kind with none of the fields: every read gives nil.
            Some((SlotChildren::TAG_EXPRESSION, 0)),
            // The special arms of `Node::expression`.
            [CaseOrDefaultClause, QualifiedName] => |_f, _d| None,
            $($arms)*
        )
    };
}

/// `Node::name_data` and `Node::name_data_in`: Go `Name()` from the node
/// data, over the `name_arms!` arms. `name_data` is not inlined, so
/// `Node::name` stays small enough to inline.
// PERF (followups57): noderead2 made `by_data!` larger, and the R207 PGO
// builds inlined `name_data` into `Node::name` (1,067 bytes), which then no
// longer inlined into its callers. The Effect plugin (deleted by DEL-002)
// called it often: effect st instructions:u +0.29%, 56M in `Node::name`
// alone. The R206 builds
// called `name_data` out of line too. A published store node takes the
// store column and never calls it.
macro_rules! name_data_accessor {
    ($ast:ident; $($arms:tt)*) => {
        data_accessor! {
            #[inline(never)]
            fn name_data, name_data_in($ast, n) -> Node {
                Node::NIL,
                // PORT: a QualifiedName that Go parses as a PropertyAccessExpression.
                [QualifiedName] => |f, d| if n.kind($ast) == SyntaxKind::PropertyAccessExpression {
                    req($ast, f, d.right)
                } else {
                    Node::NIL
                },
                $($arms)*
            }
        }
    };
}

/// `Node::postfix_token_data` and `Node::postfix_token_data_in`: Go
/// `PostfixToken()` from the node data, over the `postfix_arms!` arms.
macro_rules! postfix_token_data_accessor {
    ($ast:ident; $($arms:tt)*) => {
        data_accessor! {
            fn postfix_token_data, postfix_token_data_in($ast, n) -> Node {
                Node::NIL,
                $($arms)*
            }
        }
    };
}

/// `Node::own_question_token` and `Node::own_question_token_in` over the
/// `question_arms!` arms: `Some` of the node's own question token field,
/// `None` for kinds without that field (the first step of Go
/// `QuestionToken`).
macro_rules! own_question_token_accessor {
    ($ast:ident; $($arms:tt)*) => {
        data_accessor! {
            fn own_question_token, own_question_token_in($ast, n) -> Option<Node> {
                None,
                $($arms)*
            }
        }
    };
}

/// `Some(opt(file, id))`, for `own_question_token`.
fn some_opt(ast: &Ast, file: usize, id: Option<crate::astdata::NodeId>) -> Option<Node> {
    Some(opt(ast, file, id))
}

/// `Some(req(file, id))`, for `own_question_token`.
fn some_req(ast: &Ast, file: usize, id: crate::astdata::NodeId) -> Option<Node> {
    Some(req(ast, file, id))
}

/// The `list_of!` selector result of an optional type argument list field,
/// for `Node::type_argument_list` over the `type_arguments_arms!` arms.
fn sel_type_arguments(
    _file: usize,
    l: &Option<crate::astdata::NodeList>,
) -> Option<Option<AnyList<'_>>> {
    Some(l.as_ref().map(AnyList::Nodes))
}

/// A `SlotChildren` id of an optional child field: 0 (the nil slot) for Go
/// nil.
fn column_opt_id(id: Option<crate::astdata::NodeId>) -> u32 {
    id.map_or(0, column_req_id)
}

/// A `SlotChildren` id of a required child field.
fn column_req_id(id: crate::astdata::NodeId) -> u32 {
    // Child ids are `u32` slot indexes; `UNKNOWN_ID` reads as unknown, which
    // is always exact.
    u32::try_from(id.index()).unwrap_or(u32::MAX)
}

/// U4 (CH6, bind A): the `SlotChildren` entry of a store node of kind `kind`
/// with astdata node `node`, from the arm lists of `Node::name`,
/// `Node::expression`, `Node::postfix_token` and `Node::question_token`,
/// and (C2) of `Node::type_`, `Node::initializer`, `Node::type_name` and
/// `Node::type_argument_list`. Store data always fits the header kind
/// (`alloc_store_node`). A kind with a special arm (QualifiedName,
/// CaseOrDefaultClause) gets an unknown field, whose reads take the node
/// data.
// PERF: called when the slot is made, while its data is hot (a few data
// matches), so no pass over the node data is needed later.
pub(crate) fn store_node_children(kind: SyntaxKind, data: NodeData<'_>) -> SlotChildren {
    // The data fits `kind`: the writers check it in debug builds
    // (`alloc_store_slot`, `replace_store_node_data`).
    // PERF: about a third of the slots are identifiers, which have none of
    // the fields. The early exit skips the data matches (the test
    // `identifier_children_need_no_data` reads the data for it).
    if kind == SyntaxKind::Identifier {
        return SlotChildren::NO_FIELDS;
    }
    store_node_children_from_data(data)
}

/// `store_node_children` for node data `data`.
fn store_node_children_from_data(data: NodeData<'_>) -> SlotChildren {
    let id_opt = |_: (), _: usize, id: Option<crate::astdata::NodeId>| Some(column_opt_id(id));
    let id_req = |_: (), _: usize, id: crate::astdata::NodeId| Some(column_req_id(id));
    let name = name_arms!(
        match_data!(0, data, Some(0), [QualifiedName] => |_f, _d| None,),
        (),
        id_opt,
        id_req
    );
    let tagged_opt = |tag: u32| {
        move |_: (), _: usize, id: Option<crate::astdata::NodeId>| Some((tag, column_opt_id(id)))
    };
    let tagged_req = |tag: u32| {
        move |_: (), _: usize, id: crate::astdata::NodeId| Some((tag, column_req_id(id)))
    };
    let (expr_opt, expr_req) = (
        tagged_opt(SlotChildren::TAG_EXPRESSION),
        tagged_req(SlotChildren::TAG_EXPRESSION),
    );
    let postfix = tagged_opt(SlotChildren::TAG_POSTFIX);
    let (q_opt, q_req) = (
        tagged_opt(SlotChildren::TAG_QUESTION),
        tagged_req(SlotChildren::TAG_QUESTION),
    );
    let other = other_column_match!(@expression data, expr_opt, expr_req, postfix, q_opt, q_req);
    // C2: `None` for a kind without the field, `Some(0)` for nil. A kind can
    // have both a type and an initializer, so each field has its own match.
    // The column holds the one that is set; only a node where both are set
    // keeps its initializer in the data (`TYPED_TYPE_WITH_INITIALIZER`).
    let type_id = type_arms!(match_data!(0, data, None,), (), id_opt, id_req);
    let initializer_id = initializer_arms!(match_data!(0, data, None,), (), id_opt, id_req);
    let typed = match (type_id, initializer_id) {
        (Some(ty), Some(init)) if ty != 0 && init != 0 => {
            (SlotChildren::TYPED_TYPE_WITH_INITIALIZER, ty)
        }
        (Some(ty), _) if ty != 0 => (SlotChildren::TYPED_TYPE, ty),
        (_, Some(init)) => (SlotChildren::TYPED_INITIALIZER, init),
        (Some(_), None) => (SlotChildren::TYPED_TYPE, 0),
        (None, None) => match data {
            // Go `AsTypeReference().TypeName` (`Node::type_name`).
            NodeData::TypeReferenceNode(d) => {
                (SlotChildren::TYPED_TYPE_NAME, column_req_id(d.type_name))
            }
            _ => (SlotChildren::TYPED_TYPE, 0),
        },
    };
    // Only a missing list gives `NodeList::NIL` itself.
    let list_is_none = |_: usize, list: &Option<crate::astdata::NodeList>| list.is_none();
    let no_type_arguments = type_arguments_arms!(match_data!(0, data, true,), list_is_none);
    SlotChildren::new(name, other).with_typed(Some(typed), no_type_arguments)
}

/// Expands `$mac! { $($args)* [variants] }` with the `NodeData` variants of
/// the Go node types that embed `LocalsContainerBase`. `is_locals_container`
/// and the U1 (d) kind test of `Node::locals` both take the list from here,
/// so they agree by construction.
macro_rules! locals_container_variants {
    ($mac:ident! { $($args:tt)* }) => {
        $mac! {
            $($args)*
            [
                ArrowFunction,
                Block,
                CallSignatureDeclaration,
                CaseBlock,
                CatchClause,
                ClassDeclaration,
                ClassExpression,
                ClassStaticBlockDeclaration,
                ConditionalTypeNode,
                ConstructSignatureDeclaration,
                ConstructorDeclaration,
                ConstructorTypeNode,
                ForInOrOfStatement,
                ForStatement,
                FunctionDeclaration,
                FunctionExpression,
                FunctionTypeNode,
                GetAccessorDeclaration,
                IndexSignatureDeclaration,
                JsDocSignature,
                MappedTypeNode,
                MethodDeclaration,
                MethodSignatureDeclaration,
                ModuleDeclaration,
                SetAccessorDeclaration,
                SourceFile,
                TypeAliasDeclaration
            ]
        }
    };
}

/// True when `$d` (a `NodeData<'_>`) is one of the listed variants.
macro_rules! data_is_variant {
    ($d:expr, [$($v:ident),+ $(,)?]) => {
        matches!($d, $(NodeData::$v(_))|+)
    };
}

/// U4 (CH7): every bit the binder adds to or removes from Go `node.Flags`
/// (binder.go: `ExportContext`, `ContainsThis`, `ReachabilityAndEmitFlags`
/// = `HasImplicitReturn | HasExplicitReturn | HasAsyncFunctions`,
/// `Unreachable`, `ThisNodeOrAnySubNodesHasError`). `NodeBindData::
/// added_flags` holds only these (checked, in release builds too, by
/// `ast::bind_store_records`, which ORs them into the node record), so for
/// a mask without them Go `node.Flags & mask` is the parser flags `& mask`
/// (`Node::parser_flags`).
pub const BINDER_ADDED_FLAGS: NodeFlags = NodeFlags::EXPORT_CONTEXT
    .union(NodeFlags::CONTAINS_THIS)
    .union(NodeFlags::REACHABILITY_AND_EMIT_FLAGS)
    .union(NodeFlags::UNREACHABLE)
    .union(NodeFlags::THIS_NODE_OR_ANY_SUB_NODES_HAS_ERROR);

/// Every `NodeFlags` bit that the binder does not add: the mask of
/// `Node::parser_flags` for "all the parser flags".
pub const PARSER_ONLY_FLAGS: NodeFlags = NodeFlags(!BINDER_ADDED_FLAGS.0);

/// Binder data for nodes of a file that is not bound yet.
static NO_BIND: NodeBindData = NodeBindData {
    symbol: SymbolId::NIL,
    local_symbol: SymbolId::NIL,
    locals: SymbolTable::NIL,
    next_container: Node::NIL,
    flow_node: FlowNodeId::NIL,
    end_flow_node: FlowNodeId::NIL,
    return_flow_node: FlowNodeId::NIL,
    added_flags: NodeFlags::NONE,
};

/// The flow nodes of `loaded_file`; `None` before its binder built them.
#[inline]
fn flow_nodes_of(loaded_file: &LoadedFile) -> Option<&[FlowNode]> {
    loaded_file.flow_nodes.get().map(Vec::as_slice)
}

// ──────────────────────────────────────────────────────────────────────
// core.TextRange (internal/core/text.go)
// ──────────────────────────────────────────────────────────────────────

/// Go `core.TextRange`. Positions are Go positions (UTF-8 byte offsets).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextRange {
    pos: i32,
    end: i32,
}

impl TextRange {
    // Go: core/text.go:14 NewTextRange
    #[must_use]
    pub const fn new(pos: i32, end: i32) -> Self {
        Self { pos, end }
    }

    // Go: core/text.go:18 UndefinedTextRange
    #[must_use]
    pub const fn undefined() -> Self {
        Self { pos: -1, end: -1 }
    }

    // Go: core/text.go:22 Pos
    #[must_use]
    pub const fn pos(self) -> i32 {
        self.pos
    }

    // Go: core/text.go:26 End
    #[must_use]
    pub const fn end(self) -> i32 {
        self.end
    }

    // Go: core/text.go:30 Len
    /// Saturates where Go's 64-bit `int` holds the difference and `i32` does
    /// not (an end of `i32::MAX` from a pos of -1).
    #[must_use]
    pub const fn len(self) -> i32 {
        self.end.saturating_sub(self.pos)
    }

    // Go: core/text.go:34 IsValid
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.pos >= 0 || self.end >= 0
    }

    // Go: core/text.go:38 Contains
    #[must_use]
    pub const fn contains(self, pos: i32) -> bool {
        pos >= self.pos && pos < self.end
    }

    // Go: core/text.go:42 ContainsInclusive
    #[must_use]
    pub const fn contains_inclusive(self, pos: i32) -> bool {
        pos >= self.pos && pos <= self.end
    }

    // Go: core/text.go:46 ContainsExclusive
    #[must_use]
    pub const fn contains_exclusive(self, pos: i32) -> bool {
        self.pos < pos && pos < self.end
    }

    // Go: core/text.go:50 WithPos
    #[must_use]
    pub const fn with_pos(self, pos: i32) -> Self {
        Self { pos, end: self.end }
    }

    // Go: core/text.go:54 WithEnd
    #[must_use]
    pub const fn with_end(self, end: i32) -> Self {
        Self { pos: self.pos, end }
    }

    // Go: core/text.go:58 ContainedBy
    #[must_use]
    pub const fn contained_by(self, t2: TextRange) -> bool {
        t2.pos <= self.pos && t2.end >= self.end
    }

    // Go: core/text.go:62 Overlaps
    #[must_use]
    pub fn overlaps(self, t2: TextRange) -> bool {
        let start = self.pos.max(t2.pos);
        let end = self.end.min(t2.end);
        start < end
    }

    // Go: core/text.go:70 Intersects
    /// Like `overlaps`, but touching ranges intersect.
    #[must_use]
    pub fn intersects(self, t2: TextRange) -> bool {
        let start = self.pos.max(t2.pos);
        let end = self.end.min(t2.end);
        start <= end
    }
}

// Go: core/text.go:76 CompareTextRanges
#[must_use]
/// The differences saturate where Go's 64-bit `int` holds them and `i32`
/// does not; the sign, which is what callers read, is Go's.
pub fn compare_text_ranges(r1: TextRange, r2: TextRange) -> i32 {
    let c = r1.pos.saturating_sub(r2.pos);
    if c != 0 {
        return c;
    }
    r1.end.saturating_sub(r2.end)
}

/// A astdata range as a Go `core.TextRange` (`u32::MAX` is -1).
fn text_range_of(r: &crate::astdata::text::TextRange) -> TextRange {
    TextRange::new(r.start.get().cast_signed(), r.end.get().cast_signed())
}

/// Go `node.Text()` of Identifier or PrivateIdentifier `n`, whose data text
/// is `text`.
// PERF: U1 (d). A store node made by `alloc_store_name_node` or
// `alloc_store_shared_name_node` (S1) has an empty data text; its text is
// the name of its slot (`store_identifier_name`). A
// data text that is not empty is the text: synthetic and cloned nodes
// keep it, and a store slot whose data has one has that name.
#[inline]
fn name_node_text<'a>(ast: &'a Ast, n: Node, text: &'a str) -> &'a str {
    if !text.is_empty() {
        return text;
    }
    store_identifier_name(ast, n).map_or("", |name| ast.names.text(&name))
}

/// `name_node_text` for a data text that a borrow of a store or an arena holds
/// (an unpublished store node or a factory node): a text that is not empty is
/// interned.
fn scoped_name_text<'a>(ast: &'a Ast, n: Node, text: &str) -> &'a str {
    if !text.is_empty() {
        return ast.names.stored_text(text);
    }
    store_identifier_name(ast, n).map_or("", |name| ast.names.text(&name))
}

/// The last step of Go `QuestionToken`: the postfix token when it is `?`.
fn question_of_postfix(ast: &Ast, postfix: Node) -> Node {
    if postfix.is_some() && postfix.kind(ast) == SyntaxKind::QuestionToken {
        return postfix;
    }
    Node::NIL
}

// ──────────────────────────────────────────────────────────────────────
// NodeSlice: Go `[]*Node`
// ──────────────────────────────────────────────────────────────────────

/// Go `[]*Node`. It points at a astdata id list of one published file, at a
/// slice of `Node`s, at a list of an unpublished store or at a list of this
/// synthetic arena of an `Ast`. The default value is Go `nil`.
#[derive(Clone, Copy, Debug)]
pub struct NodeSlice<'a>(SliceRepr<'a>);

/// The variants that read a store or an arena at each use carry the context:
/// an iterator's `next` has no parameter to take it from.
#[derive(Clone, Copy, Debug)]
enum SliceRepr<'a> {
    /// Ts_ast ids in published `file`.
    Ids {
        ast: &'a Ast,
        file: u32,
        ids: &'a [crate::astdata::NodeId],
    },
    /// Nodes that live as long as the borrow, and the `Ast` that latches a
    /// read past them (`None` only for `NIL`).
    Nodes {
        nodes: &'a [Node],
        ast: Option<&'a Ast>,
    },
    /// The `len` nodes of a list of the synthetic arena of its `Ast`.
    Synthetic {
        ast: &'a Ast,
        list: SyntheticList,
        len: u32,
    },
    /// The lazy JSDoc that the caches of `ast` keep for `host`
    /// (`NodeSlice::from_lazy_js_doc`), read at each use.
    LazyJsDoc { ast: &'a Ast, host: Node, len: u32 },
    /// The JSDoc of `host` in the JSDoc cache of unpublished store `file`
    /// (`NodeSlice::from_file_js_doc`), read at each use (`file_list_node`): a
    /// borrow cannot leave a `RefCell`.
    FileList {
        ast: &'a Ast,
        file: u32,
        len: u32,
        host: Node,
    },
    /// The `len` nodes of a list of an unpublished store, read at each use
    /// (`with_store_list`).
    Store {
        ast: &'a Ast,
        list: StoreList,
        len: u32,
    },
}

impl Default for NodeSlice<'_> {
    fn default() -> Self {
        Self::NIL
    }
}

impl<'a> NodeSlice<'a> {
    /// Go `nil`.
    pub const NIL: Self = Self(SliceRepr::Nodes {
        nodes: &[],
        ast: None,
    });

    /// Go `nil`, whose reads latch an internal error of `ast` (`get` past
    /// the end).
    #[must_use]
    pub fn nil_in(ast: &'a Ast) -> Self {
        Self(SliceRepr::Nodes {
            nodes: &[],
            ast: Some(ast),
        })
    }

    /// A slice over astdata ids in `file`.
    #[must_use]
    pub fn from_ids(ast: &'a Ast, file: usize, ids: &'a [crate::astdata::NodeId]) -> Self {
        Self(SliceRepr::Ids {
            ast,
            file: file_word(file),
            ids,
        })
    }

    /// A slice over `nodes`, whose reads past the end latch an internal
    /// error of `ast`.
    #[must_use]
    pub fn from_nodes(ast: &'a Ast, nodes: &'a [Node]) -> Self {
        Self(SliceRepr::Nodes {
            nodes,
            ast: Some(ast),
        })
    }

    /// The JSDoc cache entry of `host` in unpublished store `file`, read at
    /// each use. `host` must be in the cache.
    #[must_use]
    pub fn from_file_js_doc(ast: &'a Ast, file: usize, host: Node) -> Self {
        ast.debug_ensure(|| host.is_some(), "the JSDoc of nil");
        Self(SliceRepr::FileList {
            ast,
            file: file_word(file),
            len: len_word(file_list_len(ast, file, host)),
            host,
        })
    }

    /// The `len` nodes of the lazy JSDoc that the caches of `ast` keep for
    /// `host`, read at each use.
    #[must_use]
    pub fn from_lazy_js_doc(ast: &'a Ast, host: Node, len: usize) -> Self {
        Self(SliceRepr::LazyJsDoc {
            ast,
            host,
            len: u32::try_from(len).unwrap_or(u32::MAX),
        })
    }

    /// The nodes of list `list` of a store.
    #[must_use]
    pub fn from_store(ast: &'a Ast, list: StoreList) -> Self {
        // A published list reads its ids once, with no store lookup per node.
        if let Some(published) = published_list(ast, list) {
            return Self::from_ids(ast, list.file(), published.ids());
        }
        Self(SliceRepr::Store {
            ast,
            list,
            len: len_word(list.len(ast)),
        })
    }

    /// The nodes of a list of the synthetic arena of its `Ast`.
    #[must_use]
    pub fn from_synthetic(ast: &'a Ast, list: SyntheticList) -> Self {
        Self(SliceRepr::Synthetic {
            ast,
            list,
            len: len_word(synthetic_list_len(ast, list)),
        })
    }

    /// The `Ast` of the slice, when it has one.
    #[inline]
    fn ast(self) -> Option<&'a Ast> {
        match self.0 {
            SliceRepr::Nodes { ast, .. } => ast,
            SliceRepr::Ids { ast, .. }
            | SliceRepr::Synthetic { ast, .. }
            | SliceRepr::LazyJsDoc { ast, .. }
            | SliceRepr::FileList { ast, .. }
            | SliceRepr::Store { ast, .. } => Some(ast),
        }
    }

    #[inline]
    #[must_use]
    pub fn len(self) -> usize {
        match self.0 {
            SliceRepr::Ids { ids, .. } => ids.len(),
            SliceRepr::Nodes { nodes, .. } => nodes.len(),
            SliceRepr::Synthetic { len, .. } => len as usize,
            SliceRepr::LazyJsDoc { len, .. } | SliceRepr::FileList { len, .. } => len as usize,
            SliceRepr::Store { len, .. } => len as usize,
        }
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// Go `nodes[i]`. Go panics when `i` is out of range; here that is nil,
    /// with an internal error latched in the `Ast` of the slice (a slice of
    /// `from_nodes` has none).
    #[inline]
    #[must_use]
    pub fn get(self, i: usize) -> Node {
        let node = match self.0 {
            SliceRepr::Ids { ast, file, ids } => {
                ids.get(i).map(|id| Node::new(ast, file as usize, *id))
            }
            SliceRepr::Nodes { nodes, .. } => nodes.get(i).copied(),
            SliceRepr::Synthetic { ast, list, len } => (i < len as usize)
                .then(|| synthetic_list_node(ast, list, i))
                .flatten(),
            SliceRepr::LazyJsDoc { ast, host, .. } => {
                cached_js_doc_nodes(ast, host).get(i).copied()
            }
            SliceRepr::FileList {
                ast, file, host, ..
            } => file_list_node(ast, file as usize, host, i),
            SliceRepr::Store { ast, list, .. } => store_list_node(ast, list, i),
        };
        match node {
            Some(node) => node,
            None => self.past_end(i),
        }
    }

    /// `get` of index `i` past the end of the slice.
    #[cold]
    #[inline(never)]
    fn past_end(self, i: usize) -> Node {
        if let Some(ast) = self.ast() {
            ast.fail(format!(
                "index {i} out of range for a slice of {}",
                self.len()
            ));
        }
        Node::NIL
    }

    #[must_use]
    pub fn first(self) -> Option<Node> {
        if self.is_empty() {
            None
        } else {
            Some(self.get(0))
        }
    }

    #[must_use]
    pub fn last(self) -> Option<Node> {
        self.len().checked_sub(1).map(|last| self.get(last))
    }

    #[must_use]
    #[inline]
    pub fn iter(self) -> NodeSliceIter<'a> {
        let ids = match self.0 {
            SliceRepr::Nodes { nodes, .. } => SliceIds::Nodes(nodes),
            // An empty slice reads no node, so it needs no store lookup.
            SliceRepr::Ids { ids, .. } if ids.is_empty() => SliceIds::Nodes(&[]),
            SliceRepr::Ids { ast, file, ids } => match frozen_store_ids(ast, file as usize) {
                Some(frozen) => SliceIds::Frozen(ids, frozen),
                None => SliceIds::Slow,
            },
            SliceRepr::Synthetic { .. }
            | SliceRepr::LazyJsDoc { .. }
            | SliceRepr::FileList { .. } => SliceIds::Slow,
            // An empty slice reads no node.
            SliceRepr::Store { len: 0, .. } => SliceIds::Nodes(&[]),
            // lsshells M3f: a short list is read once into the iterator; a
            // longer one is read at each step. Neither copies to the heap.
            SliceRepr::Store { ast, list, len } if len as usize <= INLINE_NODES => {
                SliceIds::Inline(read_store_list_first_nodes(ast, list))
            }
            SliceRepr::Store { ast, list, .. } => SliceIds::Store(ast, list),
        };
        NodeSliceIter {
            slice: self,
            ids,
            front: 0,
            back: self.len(),
        }
    }

    #[must_use]
    pub fn to_vec(self) -> Vec<Node> {
        self.iter().collect()
    }
}

/// The length of the list of `SliceRepr::FileList { file, host }`; 0, with
/// an internal error latched, when the store has no such entry.
fn file_list_len(ast: &Ast, file: usize, host: Node) -> usize {
    owned_store_js_doc(ast, file, host, <[Node]>::len).unwrap_or_default()
}

/// A file id of a slice: file ids are below `FILE_ID_LIMIT`, so they fit
/// (`u32::MAX`, which names no file, otherwise).
fn file_word(file: usize) -> u32 {
    u32::try_from(file).unwrap_or(u32::MAX)
}

/// A list length of a slice: a list of a store or the synthetic arena has
/// fewer than `u32::MAX` nodes (which it otherwise reads as).
fn len_word(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// The lazy JSDoc that the caches of `ast` keep for `host`.
#[cold]
#[inline(never)]
fn cached_js_doc_nodes(ast: &Ast, host: Node) -> Rc<[Node]> {
    ast.caches.lazy_js_doc.get(host).unwrap_or_default()
}

/// `read` on the JSDoc cache entry of `host` in unpublished store `file`.
/// `None`, with an internal error latched, for any other file.
#[cold]
#[inline(never)]
fn owned_store_js_doc<R>(
    ast: &Ast,
    file: usize,
    host: Node,
    read: impl FnOnce(&[Node]) -> R,
) -> Option<R> {
    let result = with_owned_store_js_doc(ast, file, host, read);
    if result.is_none() {
        ast.fail(format!("file {file} has no JSDoc of node {host:?}"));
    }
    result
}

/// Node `i` of `SliceRepr::FileList { file, host }`; `None` when `i` is out
/// of range.
// PERF: lsshells M3b. Out of line, so `NodeSlice::get` keeps the R134
// inline code for the other variants.
#[cold]
#[inline(never)]
fn file_list_node(ast: &Ast, file: usize, host: Node, i: usize) -> Option<Node> {
    owned_store_js_doc(ast, file, host, |jsdocs| jsdocs.get(i).copied()).flatten()
}

/// The most nodes of a store list that `NodeSliceIter` reads once
/// (`SliceIds::Inline`).
const INLINE_NODES: usize = 4;

/// The first `INLINE_NODES` nodes of `SliceRepr::Store { list }` (nil after
/// its end).
fn read_store_list_first_nodes(ast: &Ast, list: StoreList) -> [Node; INLINE_NODES] {
    let file = list.file();
    let mut nodes = [Node::NIL; INLINE_NODES];
    let _ = with_store_list(ast, list, |l| {
        for (node, &id) in nodes.iter_mut().zip(l.ids()) {
            *node = Node::new(ast, file, id);
        }
    });
    nodes
}

/// Node `i` of `SliceRepr::Store { list }`; `None` when `i` is out of
/// range.
#[cold]
#[inline(never)]
fn store_list_node(ast: &Ast, list: StoreList, i: usize) -> Option<Node> {
    let id = with_store_list(ast, list, |l| l.ids().get(i).copied()).flatten()?;
    Some(Node::new(ast, list.file(), id))
}

// PERF: 32 bytes with the context, and 24 without it. The synthetic list is a
// variant of `SyntheticList`, whose tag and index fit next to the length.
#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(std::mem::size_of::<NodeSlice<'_>>() == 32);

/// How a `NodeSliceIter` turns position `i` into a node, read once for the
/// whole loop.
#[derive(Clone, Copy, Debug)]
enum SliceIds<'a> {
    /// The nodes of the slice (`NodeSlice::from_nodes`).
    Nodes(&'a [Node]),
    /// The ids of the slice, of a frozen store (`frozen_store_ids`).
    Frozen(&'a [crate::astdata::NodeId], FrozenIds<'a>),
    /// A list of an unpublished store, read at each step (`store_list_node`,
    /// lsshells M3f).
    Store(&'a Ast, StoreList),
    /// The nodes of a short list of an unpublished store, read once
    /// (`read_store_list_first_nodes`, lsshells M3f).
    Inline([Node; INLINE_NODES]),
    /// `NodeSlice::get` per node: synthetic lists and the JSDoc lists of an
    /// unpublished store.
    Slow,
}

/// Iterator over a `NodeSlice`. Yields `Node` by value.
#[derive(Clone, Debug)]
pub struct NodeSliceIter<'a> {
    slice: NodeSlice<'a>,
    ids: SliceIds<'a>,
    front: usize,
    back: usize,
}

impl NodeSliceIter<'_> {
    /// `self.slice.get(i)`, without the per-node store lookup of a published store.
    // PERF: U1 (c). The store facts are read once in `NodeSlice::iter`. For
    // an alias-free store (most stores) each id then becomes its handle with
    // no table load (`FrozenIds::Direct`).
    /// `i` is below the length of the slice (`front` and `back`), so only a
    /// changed store list can read past it: that reads as `get` does.
    #[inline]
    fn at(&self, i: usize) -> Node {
        let node = match &self.ids {
            SliceIds::Nodes(nodes) => nodes.get(i).copied(),
            &SliceIds::Frozen(slice_ids, ids) => slice_ids.get(i).map(|id| {
                let n = ids.node(*id);
                if let Some(ast) = self.slice.ast() {
                    ast.debug_ensure(|| n == self.slice.get(i), "NodeSliceIter frozen ids");
                }
                n
            }),
            &SliceIds::Store(ast, list) => store_list_node(ast, list, i),
            SliceIds::Inline(nodes) => nodes.get(i).copied(),
            SliceIds::Slow => return self.slice.get(i),
        };
        node.unwrap_or_else(|| self.slice.past_end(i))
    }
}

impl Iterator for NodeSliceIter<'_> {
    type Item = Node;

    // `#[inline]` on the methods of this iterator and of `IntoIterator`: the
    // binder and the checker are other crates, which inline only marked or
    // generic functions (ARC-007, D-064).
    #[inline]
    fn next(&mut self) -> Option<Node> {
        if self.front >= self.back {
            return None;
        }
        let n = self.at(self.front);
        // `front < back`, so this does not wrap.
        self.front = self.front.wrapping_add(1);
        Some(n)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.back.saturating_sub(self.front);
        (n, Some(n))
    }
}

impl DoubleEndedIterator for NodeSliceIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Node> {
        if self.front >= self.back {
            return None;
        }
        // `front < back`, so this does not wrap.
        self.back = self.back.wrapping_sub(1);
        Some(self.at(self.back))
    }
}

impl ExactSizeIterator for NodeSliceIter<'_> {}

impl<'a> IntoIterator for NodeSlice<'a> {
    type Item = Node;
    type IntoIter = NodeSliceIter<'a>;

    #[inline]
    fn into_iter(self) -> NodeSliceIter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &NodeSlice<'a> {
    type Item = Node;
    type IntoIter = NodeSliceIter<'a>;

    #[inline]
    fn into_iter(self) -> NodeSliceIter<'a> {
        self.iter()
    }
}

// ──────────────────────────────────────────────────────────────────────
// NodeList
// ──────────────────────────────────────────────────────────────────────

/// Go `*ast.NodeList`. `NodeList::NIL` is Go `nil`. Equality is pointer
/// equality, like Go.
// PERF: astshrink1. Node data holds a list field as a 4-byte index into the
// list table of its owner (`crate::astdata::NodeList`); the handle names the
// table entry, so a list that the parser made and the same list read from
// node data are one list, like the Go pointer. The handle stays 16 bytes
// (tag, file or index, pointer), so it returns in registers.
#[derive(Clone, Copy, Debug, Default)]
pub struct NodeList(ListRef);

/// The list that a `NodeList` names.
#[derive(Clone, Copy, Debug, Default)]
enum ListRef {
    /// Go `nil`.
    #[default]
    Nil,
    /// A list of the synthetic arena of its `Ast` (`SyntheticList`): a
    /// factory list or a list field of synthetic node data.
    Own { index: u32 },
    /// A list of a store, read at each use (`with_store_list`).
    Store(StoreList),
}

#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(std::mem::size_of::<NodeList>() == 16);

impl ListRef {
    fn synthetic(list: SyntheticList) -> Self {
        Self::Own { index: list.index }
    }

    fn synthetic_list(self) -> Option<SyntheticList> {
        match self {
            Self::Own { index } => Some(SyntheticList { index }),
            Self::Nil | Self::Store(_) => None,
        }
    }
}

impl PartialEq for NodeList {
    fn eq(&self, other: &Self) -> bool {
        match (self.is_nil(), other.is_nil()) {
            (true, true) => true,
            (false, false) => match (self.0, other.0) {
                (ListRef::Store(a), ListRef::Store(b)) => a == b,
                (ListRef::Own { index: a }, ListRef::Own { index: b }) => a == b,
                _ => false,
            },
            _ => false,
        }
    }
}

impl Eq for NodeList {}

impl NodeList {
    /// Go `nil`.
    pub const NIL: Self = Self(ListRef::Nil);

    /// The handle of list field `list` (`None` is Go `nil`) of node data of
    /// store `file`, whose list table is `lists`. Nil, with an internal error
    /// latched, for a field past the table.
    #[inline]
    #[must_use]
    pub(crate) fn from_table(
        ast: &Ast,
        file: usize,
        lists: &[OwnedList],
        list: Option<&crate::astdata::NodeList>,
    ) -> Self {
        let Some(list) = list else {
            return Self::NIL;
        };
        match StoreList::in_table(file, lists, list) {
            Some(list) => Self::store(list),
            None => {
                ast.fail("a store list past its table");
                Self::NIL
            }
        }
    }

    /// The handle of a list of the synthetic arena of its `Ast`.
    #[must_use]
    pub fn synthetic(list: SyntheticList) -> Self {
        Self(ListRef::synthetic(list))
    }

    /// The handle of list `list` of a store.
    #[inline]
    #[must_use]
    pub fn store(list: StoreList) -> Self {
        Self(ListRef::Store(list))
    }

    /// The file of the list: a store id or `SYNTHETIC_NODE_FILE`. 0 for
    /// `NodeList::NIL`.
    #[inline]
    #[must_use]
    pub fn file(self) -> usize {
        match self.0 {
            ListRef::Nil => 0,
            ListRef::Store(list) => list.file(),
            ListRef::Own { .. } => SYNTHETIC_NODE_FILE,
        }
    }

    /// True for the Go `nil` handle (`NodeList::NIL`). Unlike `is_nil`,
    /// false for a nil marker list (`store::NIL_LIST_POS`).
    #[inline]
    #[must_use]
    pub(crate) const fn is_nil_handle(self) -> bool {
        matches!(self.0, ListRef::Nil)
    }

    /// The synthetic list of the handle, else `None`.
    #[inline]
    #[must_use]
    pub fn synthetic_list(self) -> Option<SyntheticList> {
        self.0.synthetic_list()
    }

    /// The list of a store, else `None`.
    #[inline]
    #[must_use]
    pub fn store_list(self) -> Option<StoreList> {
        match self.0 {
            ListRef::Store(list) => Some(list),
            _ => None,
        }
    }

    /// The address of the list, for Go pointer compares and keys. `None` for
    /// `NodeList::NIL`. A Go `nil` marker list (`store::NIL_LIST_POS`) has an
    /// address. A synthetic list keeps its address while its arena
    /// lives (`synthetic_list_ptr`), and a list of a published file while its
    /// `Ast` does: keep it only for keys of one compilation.
    #[must_use]
    pub fn list_ptr(self, ast: &Ast) -> Option<*const ()> {
        match self.0 {
            ListRef::Nil => None,
            // A list past its table latches; it has no address.
            ListRef::Store(list) => with_store_list(ast, list, OwnedList::ptr),
            ListRef::Own { index } => synthetic_list_ptr(ast, SyntheticList { index }),
        }
    }

    /// The astdata `has_trailing_comma` bit of the list, false for
    /// `NodeList::NIL`. Go computes `HasTrailingComma` from the list ends
    /// (`has_trailing_comma`). The parser sets this bit on an empty list as
    /// the missing-list marker (`with_missing_marker`), and synthetic copies
    /// keep it.
    #[must_use]
    pub fn stored_trailing_comma(self, ast: &Ast) -> bool {
        match self.0 {
            ListRef::Nil => false,
            ListRef::Store(list) => list.stored_trailing_comma(),
            ListRef::Own { index } => {
                with_synthetic_list(ast, SyntheticList { index }, |l| l.has_trailing_comma)
                    .unwrap_or(false)
            }
        }
    }

    /// Parser `createMissingList`: a new empty list at the `Loc` of this
    /// (empty) list, with the astdata `has_trailing_comma` bit set, the marker
    /// that parser.rs `is_missing_node_list` reads. Go `nil` stays nil.
    #[must_use]
    pub fn with_missing_marker(self, ast: &Ast) -> NodeList {
        match self.0 {
            ListRef::Nil => self,
            ListRef::Store(list) => {
                let made = with_store_list(ast, list, |l| l.range())
                    .and_then(|range| new_store_missing_list(ast, list.file(), range));
                // The internal error is latched; the list stays as it was.
                made.map_or(self, |made| Self(ListRef::Store(made)))
            }
            // A factory parse (lazy JSDoc): the synthetic arena owns the list.
            ListRef::Own { index } => {
                Self::synthetic(synthetic_missing_list(ast, SyntheticList { index }))
            }
        }
    }

    /// Go `list == nil`. A required astdata list field of a store node holds
    /// Go `nil` as a marker list (`store::NIL_LIST_POS`). A synthetic list is
    /// never a marker: synthetic data holds Go `nil` in a required list field
    /// as an empty list with an undefined `Loc` (`synthetic_req_list_value`).
    #[must_use]
    pub fn is_nil(self) -> bool {
        match self.0 {
            ListRef::Nil => true,
            ListRef::Store(list) => list.is_nil_marker(),
            ListRef::Own { .. } => false,
        }
    }

    #[must_use]
    pub fn is_some(self) -> bool {
        !self.is_nil()
    }

    /// Go `list.Nodes`. Empty when nil.
    #[must_use]
    pub fn nodes(self, ast: &Ast) -> NodeSlice<'_> {
        match self.0 {
            ListRef::Nil => NodeSlice::nil_in(ast),
            ListRef::Store(list) => NodeSlice::from_store(ast, list),
            ListRef::Own { index } => NodeSlice::from_synthetic(ast, SyntheticList { index }),
        }
    }

    /// Go `list.Loc`. Go dereferences nil; here a nil list has the undefined
    /// `Loc`, with an internal error latched.
    #[must_use]
    pub fn loc(self, ast: &Ast) -> TextRange {
        match self.0 {
            ListRef::Nil => nil_list_loc(ast),
            // Store lists hold the Go `Loc`.
            ListRef::Store(list) => match with_store_list(ast, list, |l| l.range()) {
                Some(range) if !is_nil_list_range(&range) => text_range_of(&range),
                Some(_) => nil_list_loc(ast),
                None => TextRange::undefined(),
            },
            // A synthetic list holds the Go `Loc`.
            ListRef::Own { index } => {
                with_synthetic_list(ast, SyntheticList { index }, |l| text_range_of(&l.range))
                    .unwrap_or_else(TextRange::undefined)
            }
        }
    }

    // Go: ast.go:135 Pos
    #[must_use]
    pub fn pos(self, ast: &Ast) -> i32 {
        self.loc(ast).pos()
    }

    // Go: ast.go:136 End
    #[must_use]
    pub fn end(self, ast: &Ast) -> i32 {
        self.loc(ast).end()
    }

    // Go: ast.go:138 HasTrailingComma
    #[must_use]
    pub fn has_trailing_comma(self, ast: &Ast) -> bool {
        let nodes = self.nodes(ast);
        match nodes.last() {
            None => false,
            Some(last) => last.end(ast) < self.end(ast),
        }
    }
}

/// `NodeList::loc` of a nil list: the undefined `Loc`, with the internal
/// error of Go's nil dereference latched.
#[cold]
#[inline(never)]
fn nil_list_loc(ast: &Ast) -> TextRange {
    ast.fail("nil NodeList dereference");
    TextRange::undefined()
}

// ──────────────────────────────────────────────────────────────────────
// ModifierList
// ──────────────────────────────────────────────────────────────────────

/// Go `*ast.ModifierList`. `ModifierList::NIL` is Go `nil`. Equality is
/// pointer equality, like Go. It names a list table entry like `NodeList`
/// (astshrink1); the entry holds Go `ModifiersToFlags`. 16 bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModifierList(NodeList);

#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(std::mem::size_of::<ModifierList>() == 16);

impl ModifierList {
    /// Go `nil`.
    pub const NIL: Self = Self(NodeList::NIL);

    /// `NodeList::from_table` for a modifier list field.
    #[inline]
    #[must_use]
    pub(crate) fn from_table(
        ast: &Ast,
        file: usize,
        lists: &[OwnedList],
        list: Option<&crate::astdata::ModifierList>,
    ) -> Self {
        Self(NodeList::from_table(
            ast,
            file,
            lists,
            list.map(|m| &m.list),
        ))
    }

    /// The handle of a modifier list of the synthetic arena of its `Ast`.
    #[must_use]
    pub fn synthetic(list: SyntheticList) -> Self {
        Self(NodeList::synthetic(list))
    }

    /// The handle of modifier list `list` of a store.
    #[inline]
    #[must_use]
    pub fn store(list: StoreList) -> Self {
        Self(NodeList::store(list))
    }

    /// The file of the list (see `NodeList::file`). 0 for
    /// `ModifierList::NIL`.
    #[inline]
    #[must_use]
    pub fn file(self) -> usize {
        self.0.file()
    }

    /// The synthetic list of the handle, else `None`.
    #[inline]
    #[must_use]
    pub fn synthetic_list(self) -> Option<SyntheticList> {
        self.0.synthetic_list()
    }

    /// The list of a store, else `None`.
    #[inline]
    #[must_use]
    pub fn store_list(self) -> Option<StoreList> {
        self.0.store_list()
    }

    #[must_use]
    pub const fn is_nil(self) -> bool {
        matches!(self.0.0, ListRef::Nil)
    }

    #[must_use]
    pub const fn is_some(self) -> bool {
        !self.is_nil()
    }

    /// Go `modifiers.NodeList`.
    #[must_use]
    pub fn node_list(self) -> NodeList {
        self.0
    }

    /// Go `modifiers.Nodes`. Empty when nil.
    #[must_use]
    pub fn nodes(self, ast: &Ast) -> NodeSlice<'_> {
        self.0.nodes(ast)
    }

    #[must_use]
    pub fn pos(self, ast: &Ast) -> i32 {
        self.0.pos(ast)
    }

    #[must_use]
    pub fn end(self, ast: &Ast) -> i32 {
        self.0.end(ast)
    }

    #[must_use]
    pub fn loc(self, ast: &Ast) -> TextRange {
        self.0.loc(ast)
    }

    // Go: ast.go:156 ModifierList.ModifierFlags (set at ast.go:163)
    /// Go `modifiers.ModifierFlags`. NONE when nil.
    // PERF: store and synthetic lists hold Go `ModifiersToFlags(nodes)`,
    // stored when the factory made the list (`new_store_modifier_list`,
    // `new_synthetic_modifier_list` and the `*_modifiers_value` copies), so
    // they read it like Go does instead of walking the modifier nodes.
    #[must_use]
    pub fn modifier_flags(self, ast: &Ast) -> ModifierFlags {
        match self.0.0 {
            ListRef::Nil => ModifierFlags::NONE,
            // A list past its table latches in `with_store_list`.
            ListRef::Store(list) => match with_store_list(ast, list, OwnedList::modifier_flags) {
                Some(Some(flags)) => flags,
                Some(None) => {
                    ast.fail("a node list read as a modifier list");
                    ModifierFlags::NONE
                }
                None => ModifierFlags::NONE,
            },
            ListRef::Own { index } => {
                with_synthetic_list(ast, SyntheticList { index }, |l| ModifierFlags(l.flags.0))
                    .unwrap_or(ModifierFlags::NONE)
            }
        }
    }
}

// ──────────────────────────────────────────────────────────────────────
// Visitor helpers
// ──────────────────────────────────────────────────────────────────────

// Go: ast.go:32 visit
fn visit(v: &mut dyn FnMut(Node) -> bool, node: Node) -> bool {
    if node.is_some() {
        return v(node);
    }
    false
}

// Go: ast.go:39 visitNodes
fn visit_nodes(v: &mut dyn FnMut(Node) -> bool, nodes: NodeSlice) -> bool {
    for node in nodes {
        if v(node) {
            return true;
        }
    }
    false
}

// Go: ast.go:48 visitNodeList
fn visit_node_list(ast: &Ast, v: &mut dyn FnMut(Node) -> bool, node_list: NodeList) -> bool {
    if node_list.is_some() {
        return visit_nodes(v, node_list.nodes(ast));
    }
    false
}

// Go: ast.go:55 visitModifiers
fn visit_modifiers(ast: &Ast, v: &mut dyn FnMut(Node) -> bool, modifiers: ModifierList) -> bool {
    if modifiers.is_some() {
        return visit_nodes(v, modifiers.nodes(ast));
    }
    false
}

// ──────────────────────────────────────────────────────────────────────
// Node core accessors
// ──────────────────────────────────────────────────────────────────────

/// The facts of a cache entry `facts`, or `None` when it has no `COMPUTED`
/// bit (no facts cached).
#[inline]
fn computed_facts(facts: SubtreeFacts) -> Option<SubtreeFacts> {
    facts
        .intersects(SubtreeFacts::COMPUTED)
        .then(|| facts.without(SubtreeFacts::COMPUTED))
}

/// The cached `Node::subtree_facts` of `n`, a node of a `CompositeBase`
/// kind, if any. A published node keeps them in the facts column of its file
/// (`published_facts_word`, factscol1b), a factory node in its arena slot
/// (emitast1 F1), any other node in the caches of the `Ast`.
#[cfg(test)]
fn cached_subtree_facts(ast: &Ast, n: Node) -> Option<SubtreeFacts> {
    if let Some(word) = super::store::published_facts_word(ast, n) {
        return computed_facts(SubtreeFacts(word.get()));
    }
    cached_unpublished_subtree_facts(ast, n)
}

/// `cached_subtree_facts` for a node with no facts column.
#[inline(never)]
fn cached_unpublished_subtree_facts(ast: &Ast, n: Node) -> Option<SubtreeFacts> {
    if is_synthetic_node(n) {
        return synthetic_subtree_facts(ast, n);
    }
    computed_facts(super::store::unpublished_subtree_facts(ast, n)?)
}

/// Caches `facts` as the `Node::subtree_facts` of `n`, a node with no facts
/// column (`cached_unpublished_subtree_facts`).
#[inline(never)]
fn cache_unpublished_subtree_facts(ast: &Ast, n: Node, facts: SubtreeFacts) {
    if is_synthetic_node(n) {
        return set_synthetic_subtree_facts(ast, n, facts);
    }
    super::store::set_unpublished_subtree_facts(ast, n, facts | SubtreeFacts::COMPUTED);
}
impl Node {
    /// Go `node.Kind`. Published store nodes read their node record inline;
    /// other nodes take `kind_slow`.
    #[inline]
    #[must_use]
    pub fn kind(self, ast: &Ast) -> SyntaxKind {
        match frozen_store_kind(ast, self) {
            Some(kind) => kind,
            None => self.kind_slow(ast),
        }
    }

    #[inline(never)]
    fn kind_slow(self, ast: &Ast) -> SyntaxKind {
        // PERF: perf15 S0. A synthetic node reads its kind in the arena, with
        // no store lookup and no data chunk clone (`synthetic_kind`).
        if is_synthetic_node(self) {
            return synthetic_kind(ast, self);
        }
        // PERF: storefast1. A node of a file being parsed reads its kind
        // column, with no whole header (as `flags_slow`).
        if let Some(kind) = unpublished_store_kind(ast, self) {
            return kind;
        }
        // A store node holds the Go kind in its header.
        if let Some(h) = try_store_header(ast, self) {
            return h.kind;
        }
        // Go reads the kind of a nil node (a nil dereference), or the handle
        // names no node of the `Ast`.
        crate::ast::store::no_node_read(ast, self);
        SyntaxKind::Unknown
    }

    /// Go `node.Flags`: parser flags plus the flags the binder adds.
    // PERF: AST node records, step 2. The bind ORs its flags into the record
    // (`bind_store_records`), so a published store node reads one word.
    #[inline]
    #[must_use]
    pub fn flags(self, ast: &Ast) -> NodeFlags {
        match frozen_store_flags(ast, self) {
            Some(flags) => flags,
            None => self.flags_slow(ast),
        }
    }

    /// Go `node.Flags & mask` for a `mask` without a binder-added bit
    /// (`BINDER_ADDED_FLAGS`). For such a mask the binder bits do not
    /// matter, so a published store node reads only its record flags.
    // PERF: U4 (CH7). When this was added, `Node::flags` loaded the binder
    // data of the file (`Node::bind`) for every test, also of a parser-only
    // bit such as `AMBIENT`, `OPTIONAL_CHAIN` or `HAS_JS_DOC`. Since AST
    // node records step 2a the bind ORs its flags into the record, so this
    // is now the same read as `Node::flags() & mask`.
    #[inline]
    #[must_use]
    pub fn parser_flags(self, ast: &Ast, mask: NodeFlags) -> NodeFlags {
        ast.debug_ensure(
            || !mask.intersects(BINDER_ADDED_FLAGS),
            "parser_flags mask has binder bits",
        );
        match frozen_store_flags(ast, self) {
            Some(flags) => {
                ast.debug_ensure(
                    || (flags & mask) == (self.flags(ast) & mask),
                    "parser flags of a record differ from Node::flags",
                );
                flags & mask
            }
            // `Node::flags` after its record missed.
            None => self.flags_slow(ast) & mask,
        }
    }

    #[inline(never)]
    fn flags_slow(self, ast: &Ast) -> NodeFlags {
        // PERF: a node of a file being parsed (query Q8). No program holds
        // that file yet, so there are no binder flags.
        // PERF: storefast1. Only the flags word of its record.
        if let Some(flags) = unpublished_store_flags(ast, self) {
            return flags;
        }
        if is_synthetic_node(self) {
            return synthetic_flags(ast, self);
        }
        if let Some(h) = try_store_header(ast, self) {
            // The parser reads flags before the file is published. The bind
            // of a published file ORs its flags into the record.
            return h.flags;
        }
        crate::ast::store::no_node_read(ast, self);
        NodeFlags::NONE
    }

    /// Go `node.Parent`.
    #[inline]
    #[must_use]
    pub fn parent(self, ast: &Ast) -> Node {
        match frozen_store_parent(ast, self) {
            Some(parent) => parent,
            None => self.parent_slow(ast),
        }
    }

    #[inline(never)]
    fn parent_slow(self, ast: &Ast) -> Node {
        if is_synthetic_node(self) {
            return synthetic_parent(ast, self);
        }
        if let Some(h) = try_store_header(ast, self) {
            return h.parent;
        }
        crate::ast::store::no_node_read(ast, self);
        Node::NIL
    }

    /// Go `node.Loc`.
    #[inline]
    #[must_use]
    pub fn loc(self, ast: &Ast) -> TextRange {
        match frozen_store_loc(ast, self) {
            Some(loc) => loc,
            None => self.loc_slow(ast),
        }
    }

    #[inline(never)]
    fn loc_slow(self, ast: &Ast) -> TextRange {
        if is_synthetic_node(self) {
            return synthetic_loc(ast, self);
        }
        if let Some(h) = try_store_header(ast, self) {
            return h.loc;
        }
        crate::ast::store::no_node_read(ast, self);
        TextRange::undefined()
    }

    // Go: ast.go:189 Pos
    #[must_use]
    pub fn pos(self, ast: &Ast) -> i32 {
        self.loc(ast).pos()
    }

    // Go: ast.go:190 End
    #[must_use]
    pub fn end(self, ast: &Ast) -> i32 {
        self.loc(ast).end()
    }

    /// The published file that holds this node.
    #[must_use]
    pub fn loaded_file(self, ast: &Ast) -> &LoadedFile {
        crate::ast::loaded_file(ast, self.file_index())
    }

    // Go: ast_generated.go:11710 Name
    // PERF: U4 (CH6). A published store node reads its name child from the
    // store column (`frozen_store_child`), not from its node data. Debug
    // builds compare it with the data read.
    #[must_use]
    pub fn name(self, ast: &Ast) -> Node {
        match frozen_store_child(ast, self, StoreChild::Name) {
            Some(name) => {
                ast.debug_ensure(|| name == self.name_data(ast), "U4 name column");
                name
            }
            None => self.name_data(ast),
        }
    }

    /// `Node::name` on `d`, the data of this node that the caller already
    /// loaded with `parsed_node_data` (see `data_accessor!`).
    #[must_use]
    pub fn name_in(self, ast: &Ast, d: LoadedData) -> Node {
        match frozen_store_child(ast, self, StoreChild::Name) {
            Some(name) => {
                ast.debug_ensure(|| name == self.name_data_in(ast, d), "U4 name column");
                name
            }
            None => self.name_data_in(ast, d),
        }
    }

    // `name_data` and `name_data_in`: Go `Name()` from the node data.
    name_arms!(name_data_accessor!(ast;), ast, opt, req);

    // Go: ast_generated.go:11835 Modifiers
    modifiers_variants!(modifiers_accessor! {});

    // Go: ast.go:200 ParameterList
    /// Go `FunctionLikeData().Parameters`. Nil for other nodes.
    // PORT: Go dereferences a nil FunctionLikeData here; we return nil.
    #[must_use]
    pub fn parameter_list(self, ast: &Ast) -> NodeList {
        list_by_data!(ast,
            self,
            list_of,
            NodeList::NIL,
            [
                ArrowFunction,
                CallSignatureDeclaration,
                ConstructSignatureDeclaration,
                ConstructorDeclaration,
                FunctionDeclaration,
                FunctionExpression,
                GetAccessorDeclaration,
                SetAccessorDeclaration,
                IndexSignatureDeclaration,
                JsDocSignature,
                MethodDeclaration,
                MethodSignatureDeclaration,
                FunctionTypeNode,
                ConstructorTypeNode,
            ] => req parameters,
        )
    }

    // Go: ast.go:201 Parameters
    #[must_use]
    pub fn parameters(self, ast: &Ast) -> NodeSlice<'_> {
        self.parameter_list(ast).nodes(ast)
    }

    // Go: ast_generated.go:9856 SubtreeFacts
    /// Go `node.SubtreeFacts()`: cached for a `CompositeBase` kind, computed
    /// on each call for any other kind (`subtree_facts_with_data`).
    #[must_use]
    pub fn subtree_facts(self, ast: &Ast) -> SubtreeFacts {
        with_data!(ast, self, |d| subtree_facts_with_data(ast, self, d))
    }

    // Go: ast.go:215 Symbol
    // PORT: Go reads `DeclarationData().Symbol`. The binder only sets the
    // symbol on declaration nodes, so reading the bind data directly is the
    // same.
    // PERF: AST node records, step 2. The symbol of a published store node
    // is in its record (`frozen_store_symbol`).
    #[must_use]
    pub fn symbol(self, ast: &Ast) -> SymbolId {
        match frozen_store_symbol(ast, self) {
            Some(symbol) => symbol,
            None => self.bind_miss(ast).symbol,
        }
    }

    // Go: ast.go:223 LocalSymbol
    #[must_use]
    pub fn local_symbol(self, ast: &Ast) -> SymbolId {
        self.bind_extra(ast, |e| e.local_symbol)
    }

    // Go: ast.go:231 Locals
    // PERF: U1 (d). Go `Locals()` is nil when `LocalsContainerData()` is nil.
    // A frozen store node whose kind is no locals container gives nil from
    // the kind table, without the binder data lookup. The binder sets locals
    // only on locals containers (debug_asserts in `binder/state.rs`).
    #[must_use]
    pub fn locals(self, ast: &Ast) -> SymbolTable {
        if locals_container_variants!(kind_lacks_data! { ast, self, }) {
            ast.debug_ensure(
                || self.bind_extra(ast, |e| e.locals.is_nil()),
                "a kind with no locals has locals",
            );
            return SymbolTable::NIL;
        }
        self.bind_extra(ast, |e| e.locals)
    }

    /// Go `LocalsContainerData().NextContainer`.
    // PERF: U1 (d), as `locals`.
    #[must_use]
    pub fn next_container(self, ast: &Ast) -> Node {
        if locals_container_variants!(kind_lacks_data! { ast, self, }) {
            ast.debug_ensure(
                || self.bind_extra(ast, |e| e.next_container.is_nil()),
                "a kind with no locals has a next container",
            );
            return Node::NIL;
        }
        self.bind_extra(ast, |e| e.next_container)
    }

    /// Go `FlowNodeData().FlowNode`.
    // PERF: AST node records, step 2. The flow node of a published store
    // node is its `bind` word, the low half of the id (the flow node is in
    // the same file). astmem1 P3: a node with an extras entry
    // (`BIND_EXTRA`) has it there.
    #[must_use]
    pub fn flow_node(self, ast: &Ast) -> FlowNodeId {
        match frozen_store_bind_word(ast, self) {
            Some(0) => FlowNodeId::NIL,
            Some(word) if word & BIND_EXTRA == 0 => {
                FlowNodeId((self.0 & !0xffff_ffff) | u64::from(word))
            }
            Some(_) => self.bind_extra(ast, |e| e.flow_node),
            None => self.bind_miss(ast).flow_node,
        }
    }

    /// Go `EndFlowNode` of a function-like or module node.
    #[must_use]
    pub fn end_flow_node(self, ast: &Ast) -> FlowNodeId {
        self.bind_extra(ast, |e| e.end_flow_node)
    }

    /// Go `ReturnFlowNode` of a function-like node or class static block.
    #[must_use]
    pub fn return_flow_node(self, ast: &Ast) -> FlowNodeId {
        self.bind_extra(ast, |e| e.return_flow_node)
    }

    /// AST node records, step 2: reads one field of the binder fields of
    /// this node that are not in its record (`NodeBindExtra`). A published
    /// store node reads the index in its `bind` word, and only a node that
    /// has an entry reads its `LoadedFile` (`FileNodeBind::extra`).
    // PERF: AST node records, step 3. The record and the `LoadedFile` of a
    // file come from one block lookup (`frozen_store_bind_and_file`).
    #[inline]
    fn bind_extra<T>(self, ast: &Ast, field: impl FnOnce(&NodeBindExtra) -> T) -> T {
        match frozen_store_bind_and_file(ast, self) {
            Some((word, loaded_file)) if word & BIND_EXTRA != 0 => {
                field(node_extra_in(ast, loaded_file, word & !BIND_EXTRA))
            }
            Some(_) => field(&NodeBindExtra::NONE),
            None => field(&NodeBindExtra::of(&self.bind_miss(ast))),
        }
    }

    /// AST node records, step 2: the binder data of a node that has no
    /// published record: a factory node (its data in the arena), or a store node
    /// of a file that is not bound yet (nil values). Panics as `loaded_file`
    /// for a store node of a file that is not published.
    #[cold]
    #[inline(never)]
    fn bind_miss(self, ast: &Ast) -> NodeBindData {
        if is_synthetic_node(self) {
            return synthetic_bind(ast, self);
        }
        let loaded_file = crate::ast::loaded_file(ast, self.file_index());
        ast.debug_ensure(
            || loaded_file.node_bind.get().is_none(),
            "a bound file with no published records",
        );
        NO_BIND
    }
}

/// AST node records, step 2: extras entry `extra` (index + 1) of the bound
/// file `loaded_file`. No extras, with an internal error latched, when the
/// file has no such entry.
#[inline]
fn node_extra_in<'a>(ast: &Ast, loaded_file: &'a LoadedFile, extra: u32) -> &'a NodeBindExtra {
    match loaded_file
        .node_bind
        .get()
        .and_then(|node_bind| node_bind.get_extra(extra))
    {
        Some(extra) => extra,
        None => {
            ast.fail("a record with binder extras that its file does not hold");
            &NodeBindExtra::NONE
        }
    }
}

/// A flow read: a flow node of a file, or a synthetic flow node, which the
/// reader holds.
pub enum FlowRef<'a> {
    File(&'a FlowNode),
    Synthetic(Rc<FlowNode>),
}

impl std::ops::Deref for FlowRef<'_> {
    type Target = FlowNode;

    #[inline]
    fn deref(&self) -> &FlowNode {
        match self {
            FlowRef::File(f) => f,
            FlowRef::Synthetic(f) => f,
        }
    }
}

impl FlowNodeId {
    /// Go `*FlowNode` dereference. The checker reads its synthetic flow nodes
    /// itself (`Checker::flow_ref`).
    #[inline]
    #[must_use]
    pub fn get_flow(self, ast: &Ast) -> &FlowNode {
        let flow = self
            .is_some()
            .then(|| flow_nodes_of(crate::ast::loaded_file(ast, self.file_index())))
            .flatten()
            .and_then(|flow_nodes| flow_nodes.get(self.local_index()));
        match flow {
            Some(flow) => flow,
            None => no_flow_node(ast, self),
        }
    }
}

/// The flow node that a read of a flow id that names none gets, after it
/// latched an internal error: an unreachable flow node, as the checker's
/// `synthetic_flow` gives (D-069).
static UNREACHABLE_FLOW: FlowNode = FlowNode {
    flags: FlowFlags::UNREACHABLE,
    node: Node::NIL,
    antecedent: FlowNodeId::NIL,
    antecedents: Vec::new(),
};

/// `FlowNodeId::get_flow` of an id that names no flow node: Go dereferences
/// nil or indexes past the flow nodes.
#[cold]
#[inline(never)]
fn no_flow_node(ast: &Ast, flow: FlowNodeId) -> &'static FlowNode {
    if flow.is_nil() {
        ast.fail("nil flow node dereference");
    } else {
        ast.fail(format!("flow node {flow:?} is not built"));
    }
    &UNREACHABLE_FLOW
}

/// Go `file.AsSourceFile()` fields that the parser and program set.
#[must_use]
pub fn source_file_info(ast: &Ast, file: Node) -> &crate::ast::SourceFileInfo {
    &published_loaded_file(ast, file).info
}

/// The `LoadedFile` of `published_source_file(file)`; the empty one of no
/// file, with an internal error latched, for a factory SourceFile whose path
/// names no file of the `Ast` (I-011: Go copies the fields onto the factory
/// node, so it has no such read).
fn published_loaded_file(ast: &Ast, file: Node) -> &LoadedFile {
    match published_source_file(ast, file) {
        Some(file) => crate::ast::loaded_file(ast, file.file_index()),
        None => {
            ast.fail("a factory SourceFile whose path names no file");
            crate::ast::loaded_file(ast, crate::ast::store::NO_STORE_FILE)
        }
    }
}

/// Runs `read` on `source_file_info(file)`.
#[inline]
pub fn with_source_file_info<R>(
    ast: &Ast,
    file: Node,
    read: impl FnOnce(&crate::ast::SourceFileInfo) -> R,
) -> R {
    read(source_file_info(ast, file))
}

/// The published SourceFile whose info `source_file_info(file)` reads:
/// `file`, or for a factory SourceFile the parsed file with its path (`None`
/// when the `Ast` has no file there).
// PORT: Go SourceFile.copyFrom copies the parsed fields onto a factory
// SourceFile. Here a factory SourceFile reads the parsed file with its path.
fn published_source_file(ast: &Ast, file: Node) -> Option<Node> {
    if is_synthetic_node(file) {
        let path = with_synthetic_source_file(ast, file, |d| d.path.clone()).unwrap_or_default();
        let index = ast.file_at_path(&path)?;
        return Some(crate::ast::loaded_file(ast, index).root);
    }
    Some(file)
}

/// Go `file.AsSourceFile()` fields that the binder sets.
#[must_use]
/// The binder data of no file, with an internal error latched, when the file
/// is not bound.
pub fn file_bind_data(ast: &Ast, file: Node) -> &FileBindData {
    match crate::ast::loaded_file(ast, file.file_index())
        .file_bind
        .get()
    {
        Some(data) => data,
        None => {
            ast.fail("source file is not bound");
            ast.no_file_bind()
        }
    }
}

// ──────────────────────────────────────────────────────────────────────
// Node field accessors (Go methods on *Node)
// ──────────────────────────────────────────────────────────────────────

/// Go `AsCaseOrDefaultClause().Expression`. Nil for a default clause.
// PORT: astdata stores a required expression id on both clause kinds. Go
// leaves it nil for `default:`, so the kind decides.
fn case_expression(ast: &Ast, n: Node, file: usize, id: crate::astdata::NodeId) -> Node {
    if n.kind(ast) == SyntaxKind::CaseClause {
        req(ast, file, id)
    } else {
        Node::NIL
    }
}

/// Caches a string that Go builds on each call, so `text()` can return a
/// `&str`. The text is interned (`Ast::names`), so the texts of the factory
/// nodes are kept once, not per node.
fn joined_text<'a>(ast: &'a Ast, n: Node, build: impl FnOnce() -> String) -> &'a str {
    if let Some(name) = ast.caches.joined_text.get(n) {
        return ast.names.text(&name);
    }
    let name = ast.names.intern(&build());
    ast.caches.joined_text.insert(n, name);
    ast.names.text(&name)
}

impl Node {
    // Go: ast.go:239 Body
    // PORT: also covers ClassStaticBlockDeclaration, whose Go `Body` field
    // has no generated accessor.
    #[must_use]
    pub fn body(self, ast: &Ast) -> Node {
        by_child_ids!(ast,
            self,
            Node::NIL,
            [
                FunctionDeclaration,
                MethodDeclaration,
                GetAccessorDeclaration,
                SetAccessorDeclaration,
                ConstructorDeclaration,
                ModuleDeclaration,
            ] => |ids, d| ids.opt(ast, d.body),
            [
                FunctionExpression,
                ArrowFunction,
                ClassStaticBlockDeclaration,
            ] => |ids, d| ids.node(ast, d.body),
        )
    }

    // Go: ast.go:247 Text
    // PORT: other kinds give "" instead of a panic.
    #[must_use]
    pub fn text(self, ast: &Ast) -> &str {
        let Some(data) = published_ast_node(ast, self) else {
            return self.scoped_node_text(ast);
        };
        match data {
            NodeData::Identifier(d) => name_node_text(ast, self, &d.text),
            NodeData::PrivateIdentifier(d) => name_node_text(ast, self, &d.text),
            NodeData::StringLiteral(d) => &d.text,
            NodeData::NumericLiteral(d) => &d.text,
            NodeData::BigIntLiteral(d) => &d.text,
            NodeData::MetaProperty(_) => self.name(ast).text(ast),
            NodeData::NoSubstitutionTemplateLiteral(d) => &d.text,
            NodeData::TemplateHead(d) => &d.text,
            NodeData::TemplateMiddle(d) => &d.text,
            NodeData::TemplateTail(d) => &d.text,
            NodeData::RegularExpressionLiteral(d) => &d.text,
            NodeData::JsDocText(d) => joined_text(ast, self, || d.text.concat()),
            NodeData::JsDocLink(d) => joined_text(ast, self, || d.text.concat()),
            NodeData::JsDocLinkCode(d) => joined_text(ast, self, || d.text.concat()),
            NodeData::JsDocLinkPlain(d) => joined_text(ast, self, || d.text.concat()),
            _ => "",
        }
    }

    /// `text` of a node that is not published, whose data is read in a scope
    /// (see `synthetic_text`): a factory node or an unpublished store node. A
    /// store is still parsed, so its text is interned at each read and not
    /// kept.
    #[cold]
    #[inline(never)]
    fn scoped_node_text(self, ast: &Ast) -> &str {
        let interned = |text: &str| ast.names.stored_text(text);
        read_scoped_ast_node(ast, self, |data| match data {
            // A store Identifier keeps its text in its name word
            // (`name_node_text`); a synthetic one in its data.
            NodeData::Identifier(d) => scoped_name_text(ast, self, &d.text),
            NodeData::PrivateIdentifier(d) => scoped_name_text(ast, self, &d.text),
            NodeData::StringLiteral(d) => interned(d.text.as_str()),
            NodeData::NumericLiteral(d) => interned(d.text.as_str()),
            NodeData::BigIntLiteral(d) => interned(d.text.as_str()),
            NodeData::MetaProperty(_) => interned(self.name(ast).text(ast)),
            NodeData::NoSubstitutionTemplateLiteral(d) => interned(d.text.as_str()),
            NodeData::TemplateHead(d) => interned(d.text.as_str()),
            NodeData::TemplateMiddle(d) => interned(d.text.as_str()),
            NodeData::TemplateTail(d) => interned(d.text.as_str()),
            NodeData::RegularExpressionLiteral(d) => interned(d.text.as_str()),
            NodeData::JsDocText(d) => joined_text(ast, self, || d.text.concat()),
            NodeData::JsDocLink(d) => joined_text(ast, self, || d.text.concat()),
            NodeData::JsDocLinkCode(d) => joined_text(ast, self, || d.text.concat()),
            NodeData::JsDocLinkPlain(d) => joined_text(ast, self, || d.text.concat()),
            _ => "",
        })
    }

    /// The interned Go `node.Text()`.
    // PERF: U1 (a). A frozen Identifier or PrivateIdentifier store node reads
    // the name interned when its slot was made (`frozen_store_text_name`),
    // without its node data and without an intern.
    #[inline]
    #[must_use]
    pub fn text_name(self, ast: &Ast) -> Name {
        if let Some(name) = frozen_store_text_name(ast, self) {
            ast.debug_ensure(
                || name == ast.names.intern(self.text(ast)),
                "U1 (a) text name column",
            );
            return name;
        }
        ast.names.intern(self.text(ast))
    }

    /// Go `node.Text() == name`.
    // PERF: U1 (a). A frozen Identifier or PrivateIdentifier store node
    // compares name ids (`frozen_store_text_name`). Other nodes compare the
    // text, so they do not intern it.
    #[inline]
    #[must_use]
    pub fn text_is(self, ast: &Ast, name: &Name) -> bool {
        match frozen_store_text_name(ast, self) {
            Some(own) => {
                ast.debug_ensure(
                    || (own == *name) == (self.text(ast) == ast.names.text(name)),
                    "U1 (a) text name column",
                );
                own == *name
            }
            None => self.text(ast) == ast.names.text(name),
        }
    }

    /// Go `scanner.GetIdentifierToken(node.Text()) != ast.KindIdentifier`:
    /// the text is a keyword.
    // PERF: U1 (a). A frozen Identifier or PrivateIdentifier store node reads
    // a record bit set when its slot was made
    // (`frozen_store_text_is_keyword`).
    #[inline]
    #[must_use]
    pub fn text_is_keyword(self, ast: &Ast) -> bool {
        if let Some(is_keyword) = frozen_store_text_is_keyword(ast, self) {
            ast.debug_ensure(
                || is_keyword == (get_identifier_token(self.text(ast)) != SyntaxKind::Identifier),
                "U1 (a) keyword bit",
            );
            return is_keyword;
        }
        get_identifier_token(self.text(ast)) != SyntaxKind::Identifier
    }

    // Go: ast.go:285 Expression
    // PERF: U4 (CH6). A published store node reads its expression child from
    // the store column (`frozen_store_child`), as `Node::name` does.
    #[must_use]
    pub fn expression(self, ast: &Ast) -> Node {
        match frozen_store_child(ast, self, StoreChild::Expression) {
            Some(expression) => {
                ast.debug_ensure(
                    || expression == self.expression_data(ast),
                    "U4 expression column",
                );
                expression
            }
            None => self.expression_data(ast),
        }
    }

    /// Go `Expression()` from the node data (`expression_arms!`).
    fn expression_data(self, ast: &Ast) -> Node {
        expression_arms!(
            by_data!(ast,
                self,
                Node::NIL,
                [CaseOrDefaultClause] => |f, d| case_expression(ast, self, f, d.expression),
                // PORT: a QualifiedName that Go parses as a PropertyAccessExpression.
                [QualifiedName] => |f, d| if self.kind(ast) == SyntaxKind::PropertyAccessExpression {
                    req(ast, f, d.left)
                } else {
                    Node::NIL
                },
            ),
            ast,
            opt,
            req
        )
    }

    // Go: ast.go:361 RawText
    // PORT: also covers NoSubstitutionTemplateLiteral, whose Go `RawText`
    // field has no generated accessor.
    #[must_use]
    pub fn raw_text(self, ast: &Ast) -> &str {
        fn raw_text_of(d: NodeData<'_>) -> Option<&str> {
            match d {
                NodeData::TemplateHead(d) => Some(&d.raw_text),
                NodeData::TemplateMiddle(d) => Some(&d.raw_text),
                NodeData::TemplateTail(d) => Some(&d.raw_text),
                NodeData::NoSubstitutionTemplateLiteral(d) => Some(&d.raw_text),
                _ => None,
            }
        }
        match published_ast_node(ast, self) {
            Some(data) => raw_text_of(data).unwrap_or(""),
            None => synthetic_text(ast, self, raw_text_of),
        }
    }

    // Go: ast.go:451 ArgumentList
    #[must_use]
    pub fn argument_list(self, ast: &Ast) -> NodeList {
        list_of!(ast, self, |d| match d {
            NodeData::CallExpression(d) => Some(sel_field!(req, d.arguments)),
            NodeData::NewExpression(d) => Some(sel_field!(opt, d.arguments)),
            _ => None,
        })
        .unwrap_or(NodeList::NIL)
    }

    // Go: ast.go:461 Arguments
    #[must_use]
    pub fn arguments(self, ast: &Ast) -> NodeSlice<'_> {
        self.argument_list(ast).nodes(ast)
    }

    // Go: ast.go:469 TypeArgumentList
    // PERF: C2. A published store node whose data has no list gives nil from
    // the store column (`frozen_store_lacks_type_arguments`), without its
    // node data. A node with a list reads it from the data.
    #[must_use]
    pub fn type_argument_list(self, ast: &Ast) -> NodeList {
        if frozen_store_lacks_type_arguments(ast, self) {
            ast.debug_ensure(
                || matches!(self.type_argument_list_data(ast).0, ListRef::Nil),
                "C2 type arguments column",
            );
            return NodeList::NIL;
        }
        self.type_argument_list_data(ast)
    }

    /// Go `TypeArgumentList()` from the node data (`type_arguments_arms!`).
    // The C2 column above already answers for a kind without the field, so
    // this has no `kind_lacks_data!` test.
    fn type_argument_list_data(self, ast: &Ast) -> NodeList {
        list_of!(ast, self, |d| type_arguments_arms!(
            match_data!(0, d, None,),
            sel_type_arguments
        ))
        .unwrap_or(NodeList::NIL)
    }

    // Go: ast.go:493 TypeArguments
    #[must_use]
    pub fn type_arguments(self, ast: &Ast) -> NodeSlice<'_> {
        self.type_argument_list(ast).nodes(ast)
    }

    // Go: ast.go:501 TypeParameterList
    #[must_use]
    pub fn type_parameter_list(self, ast: &Ast) -> NodeList {
        list_by_data!(ast,
            self,
            list_of,
            NodeList::NIL,
            [JsDocTemplateTag] => req type_parameters,
            [
                ClassDeclaration,
                ClassExpression,
                InterfaceDeclaration,
                TypeAliasDeclaration,
                ArrowFunction,
                CallSignatureDeclaration,
                ConstructSignatureDeclaration,
                ConstructorDeclaration,
                FunctionDeclaration,
                FunctionExpression,
                GetAccessorDeclaration,
                SetAccessorDeclaration,
                IndexSignatureDeclaration,
                JsDocSignature,
                MethodDeclaration,
                MethodSignatureDeclaration,
                FunctionTypeNode,
                ConstructorTypeNode,
            ] => opt type_parameters,
        )
    }

    // Go: ast.go:522 TypeParameters
    #[must_use]
    pub fn type_parameters(self, ast: &Ast) -> NodeSlice<'_> {
        self.type_parameter_list(ast).nodes(ast)
    }

    // Go: ast.go:530 MemberList
    #[must_use]
    pub fn member_list(self, ast: &Ast) -> NodeList {
        let list = list_by_data!(ast,
            self,
            list_of,
            NodeList::NIL,
            [MappedTypeNode] => opt members,
            [
                ClassDeclaration,
                ClassExpression,
                InterfaceDeclaration,
                EnumDeclaration,
                TypeLiteralNode,
            ] => req members,
        );
        list
    }

    // Go: ast.go:548 Members
    #[must_use]
    pub fn members(self, ast: &Ast) -> NodeSlice<'_> {
        self.member_list(ast).nodes(ast)
    }

    // Go: ast.go:556 StatementList
    #[must_use]
    pub fn statement_list(self, ast: &Ast) -> NodeList {
        list_by_data!(ast,
            self,
            list_of,
            NodeList::NIL,
            [SourceFile, Block, ModuleBlock, CaseOrDefaultClause] => req statements,
        )
    }

    // Go: ast.go:570 Statements
    #[must_use]
    pub fn statements(self, ast: &Ast) -> NodeSlice<'_> {
        self.statement_list(ast).nodes(ast)
    }

    // Go: ast.go:578 CanHaveStatements
    #[must_use]
    pub fn can_have_statements(self, ast: &Ast) -> bool {
        matches!(
            self.kind(ast),
            SyntaxKind::SourceFile
                | SyntaxKind::Block
                | SyntaxKind::ModuleBlock
                | SyntaxKind::CaseClause
                | SyntaxKind::DefaultClause
        )
    }

    // Go: ast.go:587 ModifierFlags
    // PERF: U1 (b). A frozen store node reads its flags from the store column
    // (`frozen_store_modifier_flags`), without its node data and list.
    #[must_use]
    pub fn modifier_flags(self, ast: &Ast) -> ModifierFlags {
        if let Some(flags) = frozen_store_modifier_flags(ast, self) {
            ast.debug_ensure(
                || flags == self.modifiers(ast).modifier_flags(ast),
                "U1 (b) modifier flags column",
            );
            return flags;
        }
        self.modifiers(ast).modifier_flags(ast)
    }

    // Go: ast.go:595 ModifierNodes
    #[must_use]
    pub fn modifier_nodes(self, ast: &Ast) -> NodeSlice<'_> {
        self.modifiers(ast).nodes(ast)
    }

    // Go: ast.go:603 Type
    // PORT: also covers JsDocVariadicType, whose Go `Type` field has no
    // generated accessor.
    // PERF: C2. A published store node reads its type child from the store
    // column (`frozen_store_child`), as `Node::name` does.
    #[must_use]
    pub fn type_(self, ast: &Ast) -> Node {
        match frozen_store_child(ast, self, StoreChild::Type) {
            Some(type_) => {
                ast.debug_ensure(|| type_ == self.type_data(ast), "C2 type column");
                type_
            }
            None => self.type_data(ast),
        }
    }

    /// Go `Type()` from the node data (`type_arms!`).
    fn type_data(self, ast: &Ast) -> Node {
        type_arms!(by_data!(ast, self, Node::NIL,), ast, opt, req)
    }

    // Go: ast.go:725 Initializer
    // PERF: C2, as `Node::type_`. A node with both a type and an
    // initializer keeps only the type in the column; its initializer reads
    // take the node data.
    #[must_use]
    pub fn initializer(self, ast: &Ast) -> Node {
        match frozen_store_child(ast, self, StoreChild::Initializer) {
            Some(initializer) => {
                ast.debug_ensure(
                    || initializer == self.initializer_data(ast),
                    "C2 initializer column",
                );
                initializer
            }
            None => self.initializer_data(ast),
        }
    }

    /// `Node::initializer` on `d`, the data of this node that the caller
    /// already loaded with `parsed_node_data` (see `data_accessor!`).
    #[must_use]
    pub fn initializer_in(self, ast: &Ast, d: LoadedData) -> Node {
        match frozen_store_child(ast, self, StoreChild::Initializer) {
            Some(initializer) => {
                ast.debug_ensure(
                    || initializer == self.initializer_data_in(ast, d),
                    "C2 initializer column",
                );
                initializer
            }
            None => self.initializer_data_in(ast, d),
        }
    }

    // `initializer_data` and `initializer_data_in`: Go `Initializer()` from
    // the node data.
    initializer_arms!(initializer_data_accessor!(ast;), ast, opt, req);

    // Go: ast.go:779 TagName
    #[must_use]
    pub fn tag_name(self, ast: &Ast) -> Node {
        by_child_ids!(ast,
            self,
            Node::NIL,
            [
                JsDocUnknownTag,
                JsDocAugmentsTag,
                JsDocImplementsTag,
                JsDocDeprecatedTag,
                JsDocPublicTag,
                JsDocPrivateTag,
                JsDocProtectedTag,
                JsDocReadonlyTag,
                JsDocOverrideTag,
                JsDocCallbackTag,
                JsDocOverloadTag,
                JsDocParameterOrPropertyTag,
                JsDocReturnTag,
                JsDocThisTag,
                JsDocTypeTag,
                JsDocTemplateTag,
                JsDocTypedefTag,
                JsDocSeeTag,
                JsDocSatisfiesTag,
                JsDocThrowsTag,
                JsDocImportTag,
            ] => |ids, d| ids.node(ast, d.tag_name),
        )
    }

    // Go: ast.go:833 PropertyName
    #[must_use]
    pub fn property_name(self, ast: &Ast) -> Node {
        by_child_ids!(ast,
            self,
            Node::NIL,
            [ImportSpecifier, ExportSpecifier, BindingElement] => |ids, d| ids.opt(ast, d.property_name),
        )
    }

    // Go: ast.go:845 PropertyNameOrName
    #[must_use]
    pub fn property_name_or_name(self, ast: &Ast) -> Node {
        let name = self.property_name(ast);
        if name.is_nil() {
            return self.name(ast);
        }
        name
    }

    // Go: ast.go:853 IsTypeOnly
    #[must_use]
    pub fn is_type_only(self, ast: &Ast) -> bool {
        with_data!(ast, self, |d| match d {
            NodeData::ImportEqualsDeclaration(d) => d.is_type_only,
            NodeData::ImportSpecifier(d) => d.is_type_only,
            NodeData::ImportClause(d) => d.phase_modifier == Some(SyntaxKind::TypeKeyword),
            NodeData::ExportDeclaration(d) => d.is_type_only,
            NodeData::ExportSpecifier(d) => d.is_type_only,
            _ => false,
        })
    }

    // Go: ast.go:870 CommentList
    #[must_use]
    pub fn comment_list(self, ast: &Ast) -> NodeList {
        list_by_data!(ast,
            self,
            list_of,
            NodeList::NIL,
            [JsDoc] => req comment,
            [
                JsDocUnknownTag,
                JsDocAugmentsTag,
                JsDocImplementsTag,
                JsDocDeprecatedTag,
                JsDocPublicTag,
                JsDocPrivateTag,
                JsDocProtectedTag,
                JsDocReadonlyTag,
                JsDocOverrideTag,
                JsDocCallbackTag,
                JsDocOverloadTag,
                JsDocParameterOrPropertyTag,
                JsDocReturnTag,
                JsDocThisTag,
                JsDocTypeTag,
                JsDocTemplateTag,
                JsDocTypedefTag,
                JsDocSeeTag,
                JsDocSatisfiesTag,
                JsDocThrowsTag,
                JsDocImportTag,
            ] => opt comment,
        )
    }

    // Go: ast.go:920 Comments
    #[must_use]
    pub fn comments(self, ast: &Ast) -> NodeSlice<'_> {
        self.comment_list(ast).nodes(ast)
    }

    // Go: ast.go:928 Label
    #[must_use]
    pub fn label(self, ast: &Ast) -> Node {
        let f = self.file_index();
        with_data!(ast, self, |d| match d {
            NodeData::LabeledStatement(d) => req(ast, f, d.label),
            NodeData::BreakStatement(d) => opt(ast, f, d.label),
            NodeData::ContinueStatement(d) => opt(ast, f, d.label),
            _ => Node::NIL,
        })
    }

    // Go: ast.go:940 Attributes
    // PORT: also covers the `Attributes` fields of ImportDeclaration,
    // ExportDeclaration, ImportTypeNode and JSDocImportTag, which have no
    // generated accessor.
    #[must_use]
    pub fn attributes(self, ast: &Ast) -> Node {
        by_child_ids!(ast,
            self,
            Node::NIL,
            [
                ModuleDeclaration,
                ImportDeclaration,
                ExportDeclaration,
                ImportTypeNode,
                JsDocImportTag,
            ] => |ids, d| ids.opt(ast, d.attributes),
        )
    }

    // Go: ast.go:962 ModuleSpecifier
    #[must_use]
    pub fn module_specifier(self, ast: &Ast) -> Node {
        let f = self.file_index();
        with_data!(ast, self, |d| match d {
            NodeData::ImportDeclaration(d) => req(ast, f, d.module_specifier),
            NodeData::ExportDeclaration(d) => opt(ast, f, d.module_specifier),
            NodeData::JsDocImportTag(d) => req(ast, f, d.module_specifier),
            _ => Node::NIL,
        })
    }

    // Go: ast.go:974 ImportClause
    #[must_use]
    pub fn import_clause(self, ast: &Ast) -> Node {
        by_child_ids!(ast,
            self,
            Node::NIL,
            [ImportDeclaration, JsDocImportTag] => |ids, d| ids.opt(ast, d.import_clause),
        )
    }

    // Go: ast.go:984 Statement
    #[must_use]
    pub fn statement(self, ast: &Ast) -> Node {
        by_child_ids!(ast,
            self,
            Node::NIL,
            [
                DoStatement,
                WhileStatement,
                ForStatement,
                ForInOrOfStatement,
                WithStatement,
                LabeledStatement,
            ] => |ids, d| ids.node(ast, d.statement),
        )
    }

    // Go: ast.go:1002 PropertyList
    #[must_use]
    pub fn property_list(self, ast: &Ast) -> NodeList {
        list_by_data!(ast,
            self,
            list_of,
            NodeList::NIL,
            [ObjectLiteralExpression] => req properties,
        )
    }

    // Go: ast_generated.go ImportAttributes.Attributes
    #[must_use]
    pub fn attribute_list(self, ast: &Ast) -> NodeList {
        list_by_data!(ast,
            self,
            list_of,
            NodeList::NIL,
            [ImportAttributes] => req attributes,
        )
    }

    // Go: ast.go:1012 Properties
    #[must_use]
    pub fn properties(self, ast: &Ast) -> NodeSlice<'_> {
        self.property_list(ast).nodes(ast)
    }

    // Go: ast.go:1020 ElementList
    #[must_use]
    pub fn element_list(self, ast: &Ast) -> NodeList {
        list_by_data!(ast,
            self,
            list_of,
            NodeList::NIL,
            [
                NamedImports,
                NamedExports,
                BindingPattern,
                ArrayLiteralExpression,
                TupleTypeNode,
            ] => req elements,
        )
    }

    // Go: ast.go:1036 Elements
    #[must_use]
    pub fn elements(self, ast: &Ast) -> NodeSlice<'_> {
        self.element_list(ast).nodes(ast)
    }

    // Go: ast.go:1044 PostfixToken
    // PERF: U4 (bind A). A published store node reads the token from the store
    // column (`frozen_store_child`), as `Node::name` does.
    #[must_use]
    pub fn postfix_token(self, ast: &Ast) -> Node {
        match frozen_store_child(ast, self, StoreChild::PostfixToken) {
            Some(token) => {
                ast.debug_ensure(
                    || token == self.postfix_token_data(ast),
                    "U4 postfix column",
                );
                token
            }
            None => self.postfix_token_data(ast),
        }
    }

    /// `Node::postfix_token` on `d`, the data of this node that the caller
    /// already loaded with `parsed_node_data` (see `data_accessor!`).
    #[must_use]
    pub fn postfix_token_in(self, ast: &Ast, d: LoadedData) -> Node {
        match frozen_store_child(ast, self, StoreChild::PostfixToken) {
            Some(token) => {
                ast.debug_ensure(
                    || token == self.postfix_token_data_in(ast, d),
                    "U4 postfix column",
                );
                token
            }
            None => self.postfix_token_data_in(ast, d),
        }
    }

    // `postfix_token_data` and `postfix_token_data_in`: Go `PostfixToken()`
    // from the node data.
    postfix_arms!(postfix_token_data_accessor!(ast;), ast, opt);

    // Go: ast.go:1068 QuestionToken
    // PERF: U4 (bind A), as `Node::postfix_token`.
    #[must_use]
    pub fn question_token(self, ast: &Ast) -> Node {
        match frozen_store_child(ast, self, StoreChild::QuestionToken) {
            Some(token) => {
                ast.debug_ensure(
                    || token == self.question_token_data(ast),
                    "U4 question column",
                );
                token
            }
            None => self.question_token_data(ast),
        }
    }

    /// `Node::question_token` on `d`, the data of this node that the caller
    /// already loaded with `parsed_node_data` (see `data_accessor!`).
    #[must_use]
    pub fn question_token_in(self, ast: &Ast, d: LoadedData) -> Node {
        match frozen_store_child(ast, self, StoreChild::QuestionToken) {
            Some(token) => {
                ast.debug_ensure(
                    || token == self.question_token_data_in(ast, d),
                    "U4 question column",
                );
                token
            }
            None => self.question_token_data_in(ast, d),
        }
    }

    /// Go `QuestionToken()` from the node data.
    fn question_token_data(self, ast: &Ast) -> Node {
        match self.own_question_token(ast) {
            Some(token) => token,
            None => question_of_postfix(ast, self.postfix_token_data(ast)),
        }
    }

    /// `question_token_data` on `d` (see `data_accessor!`).
    fn question_token_data_in(self, ast: &Ast, d: LoadedData) -> Node {
        match self.own_question_token_in(ast, d) {
            Some(token) => token,
            None => question_of_postfix(ast, self.postfix_token_data_in(ast, d)),
        }
    }

    // `own_question_token` and `own_question_token_in`: the first step of Go
    // `QuestionToken`.
    question_arms!(own_question_token_accessor!(ast;), ast, some_opt, some_req);

    // Go: ast.go:1086 QuestionDotToken
    #[must_use]
    pub fn question_dot_token(self, ast: &Ast) -> Node {
        by_child_ids!(ast,
            self,
            Node::NIL,
            [
                ElementAccessExpression,
                PropertyAccessExpression,
                CallExpression,
                TaggedTemplateExpression,
            ] => |ids, d| ids.opt(ast, d.question_dot_token),
        )
    }

    // Go: ast.go:1100 TypeExpression
    // PORT: also covers the JSDoc `@this` and `@overload` tags, whose Go
    // `TypeExpression` fields have no generated accessor.
    #[must_use]
    pub fn type_expression(self, ast: &Ast) -> Node {
        by_child_ids!(ast,
            self,
            Node::NIL,
            [
                JsDocParameterOrPropertyTag,
                JsDocReturnTag,
                JsDocTypedefTag,
                JsDocThrowsTag,
            ] => |ids, d| ids.opt(ast, d.type_expression),
            [
                JsDocTypeTag,
                JsDocCallbackTag,
                JsDocSatisfiesTag,
                JsDocThisTag,
                JsDocOverloadTag,
            ] => |ids, d| ids.node(ast, d.type_expression),
        )
    }

    // Go: ast.go:1120 ClassName
    #[must_use]
    pub fn class_name(self, ast: &Ast) -> Node {
        by_child_ids!(ast,
            self,
            Node::NIL,
            [JsDocAugmentsTag, JsDocImplementsTag] => |ids, d| ids.node(ast, d.class_name),
        )
    }

    // Go: ast.go:1132 Contains
    /// Reports whether `self` contains `descendant` by walking up the parent
    /// links. Panics if a non-SourceFile ancestor has no parent.
    #[must_use]
    pub fn contains(self, ast: &Ast, mut descendant: Node) -> bool {
        while descendant.is_some() {
            if descendant == self {
                return true;
            }
            let parent = descendant.parent(ast);
            if parent.is_nil() && !is_source_file(ast, descendant) {
                ast.fail("descendant is not parented");
                return false;
            }
            descendant = parent;
        }
        false
    }
}

// ──────────────────────────────────────────────────────────────────────
// ForEachChild / IterChildren
// ──────────────────────────────────────────────────────────────────────

impl Node {
    // Go: ast_generated.go:8769 ForEachChild
    /// Calls `v` on each child in Go source order. Stops and returns true
    /// when `v` returns true.
    pub fn for_each_child(self, ast: &Ast, mut v: impl FnMut(Node) -> bool) -> bool {
        for_each_child_dyn(ast, self, &mut v)
    }

    // Go: ast.go:191 IterChildren
    /// The children that `for_each_child` visits, in the same order.
    #[must_use]
    pub fn iter_children(self, ast: &Ast) -> std::vec::IntoIter<Node> {
        let mut out = Vec::new();
        for_each_child_dyn(ast, self, &mut |c| {
            out.push(c);
            false
        });
        out.into_iter()
    }
}

// Go: ast_generated.go ForEachChild (one method per node struct)
// PORT: the per-struct Go methods are merged into one match. The order of
// each arm follows the generated Go code.
fn for_each_child_dyn(ast: &Ast, n: Node, v: &mut dyn FnMut(Node) -> bool) -> bool {
    // Go `switch n.Kind`: a kind with no case returns false and never reads
    // `n.data`.
    // PERF: noderef1 W1. 35 to 48% of the walk entries are tokens and
    // identifiers (getsym1 report). Their kind is one load from the block
    // that the node data read needs anyway.
    // PORT: every walk of the tree passes here, and ends where the program is
    // out of work (D-2112).
    if ast.out_of_work() {
        return false;
    }
    if let Some(f) = frozen_store_node(ast, n) {
        let kind = f.kind();
        if has_no_child_fields(kind) {
            ast.debug_ensure(
                || {
                    let mut fields = 0usize;
                    if let Some(data) = f.data() {
                        for_each_child_field(ast, kind, n, data, |_| {
                            fields = fields.saturating_add(1);
                        });
                    }
                    fields == 0
                },
                "a kind with no child fields has child fields",
            );
            return false;
        }
        // PERF: perfP1 item 1 (perfscan2). A node whose child chain is
        // known (R2-5 `SlotLinks`, Go `ForEachChild` order; the binder walks
        // it) walks the chain: two loads per child from one column, no
        // node data match. Debug builds compare it with the data walk.
        if let Some(children) = f.children() {
            ast.debug_ensure(
                || children.eq(children_by_data(ast, n)),
                "child links differ from the data walk",
            );
            for child in children {
                if v(child) {
                    return true;
                }
            }
            return false;
        }
        // A node slot with no data of its own that is no name slot (a nil
        // or alias slot) reads through the slow path, which latches.
        if let Some(data) = f.data() {
            let mut visit = FrozenChildVisit {
                kind,
                id_map: f.ids(),
                lists: f.lists(),
                file: n.file_index(),
                v,
            };
            return walk_children(ast, data, &mut visit);
        }
    }
    for_each_child_impl(ast, n, v, None)
}

/// The children of `n` from its node data (`for_each_child_impl`), not
/// from its child chain: the debug check of the chain walk.
fn children_by_data(ast: &Ast, n: Node) -> std::vec::IntoIter<Node> {
    let mut out = Vec::new();
    for_each_child_impl(
        ast,
        n,
        &mut |c| {
            out.push(c);
            false
        },
        None,
    );
    out.into_iter()
}

/// A list slot seen by `for_each_child_and_lists`: the list and whether it
/// is a modifier list.
pub type ListHook<'a> = &'a mut dyn FnMut(NodeList, bool);

impl Node {
    /// `for_each_child` that also reports each non-nil NodeList and
    /// ModifierList slot to `lists` before its nodes are visited. Used by the
    /// `astdump` parity tool.
    pub fn for_each_child_and_lists(
        self,
        ast: &Ast,
        v: &mut dyn FnMut(Node) -> bool,
        lists: ListHook,
    ) -> bool {
        for_each_child_impl(ast, self, v, Some(lists))
    }
}

/// The walk of `for_each_child_dyn` for a node that is not a published
/// store node with node data, and the walk of `for_each_child_and_lists`.
fn for_each_child_impl(
    ast: &Ast,
    n: Node,
    v: &mut dyn FnMut(Node) -> bool,
    lists: Option<ListHook>,
) -> bool {
    let Some(data) = published_ast_node(ast, n) else {
        return for_each_scoped_child(ast, n, v, lists);
    };
    let mut visit = NodeChildVisit {
        n,
        file: n.file_index(),
        v,
        lists,
    };
    walk_children(ast, data, &mut visit)
}

/// `for_each_child_impl` for a node that is not published (a factory node or an
/// unpublished store node), whose data is read in a scope
/// (`ScopedChildVisit`). The node is held, so `v` can make and change nodes.
#[cold]
#[inline(never)]
fn for_each_scoped_child(
    ast: &Ast,
    n: Node,
    v: &mut dyn FnMut(Node) -> bool,
    lists: Option<ListHook>,
) -> bool {
    with_scoped_ast_node(ast, n, |data| {
        walk_children(
            ast,
            data,
            &mut ScopedChildVisit {
                n,
                file: n.file_index(),
                v,
                lists,
            },
        )
    })
}

/// R3-2: calls `v` with the slot index of each child id in `data`, the
/// data of a store node of Go kind `kind`, in Go `ForEachChild` order, and
/// stops when `v` returns true. It reads only the node data: no store and
/// no node read. A nil single child field is skipped, as Go `visit` skips
/// nil; list entries are all passed, so `v` sees slot 0 (nil) for a nil
/// list entry. `v` must resolve each index in the store of `node`: a node
/// slot is that node, and any other slot (nil, alias) is not.
// PERF: R3-2. The parser sets the parents of the children of each node it
// finishes (`set_parent_in_store_children`). The generic walk read the
// data and every child through the node reads (`read_scoped_ast_node`,
// `Node::new_slow`), a store lookup each.
pub(crate) fn for_each_store_child_id(
    ast: &Ast,
    kind: SyntaxKind,
    data: NodeData<'_>,
    lists: ListIds<'_>,
    v: impl StoreChildSink,
) -> bool {
    walk_children(ast, data, &mut StoreChildIds { kind, lists, v })
}

/// R3-2: what `for_each_store_child_id` calls with the slot index of each
/// child (`child` returns true to stop the walk). A closure is one.
// PERF: storefast1. A sink whose `child` is `#[inline(always)]` (the
// parser's parent writes, `ParentLinks` in store.rs) is inlined into each
// arm of `walk_children`, as the generic walk is (`NodeChildVisit`). A
// closure stays a call per child.
pub(crate) trait StoreChildSink {
    fn child(&mut self, index: u32) -> bool;
}

impl<F: FnMut(u32) -> bool> StoreChildSink for F {
    #[inline(always)]
    fn child(&mut self, index: u32) -> bool {
        self(index)
    }
}

/// R3-2: the fields that one arm of `walk_children` visits, in Go
/// `ForEachChild` order. Each method returns true to stop the walk. The
/// generic walk (`NodeChildVisit`) turns the ids into `Node` handles; the
/// parser's walk over a store node (`StoreChildIds`) keeps the slot
/// indexes. One match serves both, so they visit the same fields. `'d` is
/// the lifetime of the node data: the borrow of the `Ast` for a published node,
/// a read scope for a factory node and an unpublished store node
/// (`ScopedChildVisit`, `StoreChildIds`).
trait ChildVisit<'d> {
    /// A required child field (Go `visit`).
    fn node(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool;
    /// An optional child field (Go `visit`).
    fn opt(&mut self, ast: &Ast, id: Option<crate::astdata::NodeId>) -> bool;
    /// A required list field (Go `visitNodeList`).
    fn list(&mut self, ast: &Ast, l: &'d crate::astdata::NodeList) -> bool;
    /// An optional list field (Go `visitNodeList`).
    fn opt_list(&mut self, ast: &Ast, l: &'d Option<crate::astdata::NodeList>) -> bool;
    /// A modifier list field (Go `visitModifiers`).
    fn mods(&mut self, ast: &Ast, m: &'d Option<crate::astdata::ModifierList>) -> bool;
    /// A Go `[]*Node` field with no list (Go `visitNodes`).
    fn ids(&mut self, ast: &Ast, ids: &'d [crate::astdata::NodeId]) -> bool;
    /// Go `CaseOrDefaultClause.Expression` (see `case_expression`).
    fn case_expression(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool;
}

/// The generic walk of `for_each_child_impl`: the nodes that are not
/// published store nodes, and the list hook of `for_each_child_and_lists`.
// PERF: the methods are always inlined, so each arm of `walk_children`
// compiles to the same code as the macros of the old single match.
struct NodeChildVisit<'a, 'b> {
    n: Node,
    file: usize,
    v: &'a mut dyn FnMut(Node) -> bool,
    lists: Option<ListHook<'b>>,
}

impl NodeChildVisit<'_, '_> {
    #[inline(always)]
    fn report(&mut self, l: NodeList, is_mod: bool) {
        if let Some(h) = self.lists.as_mut() {
            if l.is_some() {
                h(l, is_mod);
            }
        }
    }

    #[inline(always)]
    fn visit_list(&mut self, ast: &Ast, l: NodeList) -> bool {
        self.report(l, false);
        visit_node_list(ast, self.v, l)
    }
}

impl<'d> ChildVisit<'d> for NodeChildVisit<'_, '_> {
    #[inline(always)]
    fn node(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool {
        visit(self.v, req(ast, self.file, id))
    }

    #[inline(always)]
    fn opt(&mut self, ast: &Ast, id: Option<crate::astdata::NodeId>) -> bool {
        visit(self.v, opt(ast, self.file, id))
    }

    #[inline(always)]
    fn list(&mut self, ast: &Ast, l: &'d crate::astdata::NodeList) -> bool {
        self.visit_list(ast, data_list(ast, self.n, *l))
    }

    #[inline(always)]
    fn opt_list(&mut self, ast: &Ast, l: &'d Option<crate::astdata::NodeList>) -> bool {
        self.visit_list(ast, l.map_or(NodeList::NIL, |l| data_list(ast, self.n, l)))
    }

    #[inline(always)]
    fn mods(&mut self, ast: &Ast, m: &'d Option<crate::astdata::ModifierList>) -> bool {
        let m = m.map_or(ModifierList::NIL, |m| data_modifiers(ast, self.n, m));
        self.report(m.node_list(), true);
        visit_modifiers(ast, self.v, m)
    }

    #[inline(always)]
    fn ids(&mut self, ast: &Ast, ids: &'d [crate::astdata::NodeId]) -> bool {
        // The ids of the data need not outlive `ast`, so no `NodeSlice`.
        ids.iter()
            .any(|&id| (self.v)(Node::new(ast, self.file, id)))
    }

    #[inline(always)]
    fn case_expression(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool {
        visit(self.v, case_expression(ast, self.n, self.file, id))
    }
}

/// The walk of `for_each_child_dyn` over the data of a published store
/// node (`FrozenNode`). It visits like `NodeChildVisit`, and makes each
/// child handle from the id map of the store (`FrozenIds`) that the node
/// lookup read. It has no list hook: `for_each_child_and_lists` walks with
/// `NodeChildVisit`.
// PERF: noderef1 W2. `NodeChildVisit` makes each child with an out-of-line
// `req` or `opt` call, a block lookup each (about 25 instructions per
// field, Go 7, getsym1 report), and each list with a third lookup
// (`NodeSlice::iter`).
// PERF: noderef1 W3. Without the hook, the walk has no run-time hook test
// and no `NodeList` handles on the stack (Go: one `ForEachChild`, no hook).
struct FrozenChildVisit<'d, 'a> {
    /// Go `n.Kind` (`case_expression`).
    kind: SyntaxKind,
    id_map: FrozenIds<'d>,
    /// The list table of the node data (`BlockFile::lists`).
    lists: &'d [OwnedList],
    file: usize,
    v: &'a mut dyn FnMut(Node) -> bool,
}

impl<'d> FrozenChildVisit<'d, '_> {
    /// Go `visitNodeList` of a list field.
    #[inline(always)]
    fn visit_list(&mut self, ast: &Ast, l: &'d crate::astdata::NodeList) -> bool {
        let Some(l) = self.table_list(ast, l) else {
            return false;
        };
        !is_nil_list_range(&l.range()) && self.ids(ast, l.ids())
    }

    /// List field `l` in the list table; `None`, with an internal error
    /// latched, past the table.
    #[inline(always)]
    fn table_list(&self, ast: &Ast, l: &crate::astdata::NodeList) -> Option<&'d OwnedList> {
        let list = self.lists.get(l.index());
        if list.is_none() {
            ast.fail("a store list past its table");
        }
        list
    }
}

impl<'d> ChildVisit<'d> for FrozenChildVisit<'d, '_> {
    #[inline(always)]
    fn node(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool {
        let child = self.id_map.node(id);
        ast.debug_ensure(
            || child == Node::new(ast, self.file, id),
            "FrozenChildVisit child id",
        );
        visit(self.v, child)
    }

    #[inline(always)]
    fn opt(&mut self, ast: &Ast, id: Option<crate::astdata::NodeId>) -> bool {
        id.is_some_and(|id| self.node(ast, id))
    }

    #[inline(always)]
    fn list(&mut self, ast: &Ast, l: &'d crate::astdata::NodeList) -> bool {
        self.visit_list(ast, l)
    }

    #[inline(always)]
    fn opt_list(&mut self, ast: &Ast, l: &'d Option<crate::astdata::NodeList>) -> bool {
        l.as_ref().is_some_and(|l| self.visit_list(ast, l))
    }

    // Go `visitModifiers`: `ModifierList::is_some` has no nil marker.
    #[inline(always)]
    fn mods(&mut self, ast: &Ast, m: &'d Option<crate::astdata::ModifierList>) -> bool {
        m.as_ref()
            .and_then(|m| self.table_list(ast, &m.list))
            .is_some_and(|list| self.ids(ast, list.ids()))
    }

    /// Go `visitNodes`: no nil test.
    #[inline(always)]
    fn ids(&mut self, ast: &Ast, ids: &'d [crate::astdata::NodeId]) -> bool {
        let (map, file) = (self.id_map, self.file);
        ids.iter().any(|&id| {
            let child = map.node(id);
            ast.debug_ensure(
                || child == Node::new(ast, file, id),
                "FrozenChildVisit modifier child id",
            );
            (self.v)(child)
        })
    }

    #[inline(always)]
    fn case_expression(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool {
        self.kind == SyntaxKind::CaseClause && self.node(ast, id)
    }
}

/// The walk of `for_each_child_impl` over the data of a node of `file`
/// that is not published: a factory node or an unpublished store node. The data
/// is read in a scope, so each list is read through its handle (`DataList`). Otherwise it visits like
/// `NodeChildVisit`.
struct ScopedChildVisit<'a, 'b> {
    n: Node,
    /// `SYNTHETIC_NODE_FILE` or the store id of `n`.
    file: usize,
    v: &'a mut dyn FnMut(Node) -> bool,
    lists: Option<ListHook<'b>>,
}

impl ScopedChildVisit<'_, '_> {
    /// `NodeChildVisit::report` for a list read in place.
    fn report(&mut self, l: DataList, is_mod: bool) {
        if let Some(h) = self.lists.as_mut()
            && l.is_some()
        {
            h(l.list, is_mod);
        }
    }

    /// Go `visitNodes` over the nodes of `l`.
    fn visit_nodes(&mut self, ast: &Ast, l: DataList) -> bool {
        for node in l.nodes(ast) {
            if (self.v)(node) {
                return true;
            }
        }
        false
    }

    /// Go `visitNodeList` for a list read in place.
    fn visit_list(&mut self, ast: &Ast, l: DataList) -> bool {
        self.report(l, false);
        l.is_some() && self.visit_nodes(ast, l)
    }
}

impl<'d> ChildVisit<'d> for ScopedChildVisit<'_, '_> {
    fn node(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool {
        visit(self.v, req(ast, self.file, id))
    }

    fn opt(&mut self, ast: &Ast, id: Option<crate::astdata::NodeId>) -> bool {
        visit(self.v, opt(ast, self.file, id))
    }

    fn list(&mut self, ast: &Ast, l: &'d crate::astdata::NodeList) -> bool {
        self.visit_list(ast, DataList::req(ast, self.n, l))
    }

    fn opt_list(&mut self, ast: &Ast, l: &'d Option<crate::astdata::NodeList>) -> bool {
        self.visit_list(ast, DataList::opt(ast, self.n, l))
    }

    // Go `visitModifiers`: `ModifierList::is_some` has no nil marker.
    fn mods(&mut self, ast: &Ast, m: &'d Option<crate::astdata::ModifierList>) -> bool {
        let l = DataList::mods(ast, self.n, m);
        self.report(l, true);
        l.is_some() && self.visit_nodes(ast, l)
    }

    fn ids(&mut self, ast: &Ast, ids: &'d [crate::astdata::NodeId]) -> bool {
        let file = self.file;
        ids.iter().any(|&id| (self.v)(Node::new(ast, file, id)))
    }

    fn case_expression(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool {
        visit(self.v, case_expression(ast, self.n, self.file, id))
    }
}

/// One child field of node data, in Go `ForEachChild` order
/// (`for_each_child_field`).
pub enum ChildField<'d> {
    /// A single child (Go `visit`). `Node::NIL` for Go `nil`.
    Node(Node),
    /// A list (Go `visitNodeList`). `NodeList::NIL` for Go `nil`: no list,
    /// or the nil marker of a required list field.
    List(NodeList),
    /// A modifier list (Go `visitModifiers`). `ModifierList::NIL` for Go
    /// `nil`.
    Modifiers(ModifierList),
    /// A Go `[]*Node` field with no list (Go `visitNodes`): the children of
    /// a SyntaxList and the property tags of a JSDocTypeLiteral.
    Ids(&'d [crate::astdata::NodeId]),
}

/// Calls `f` with each child field of `data`, the node data of node `n` of
/// Go kind `kind`, in Go `ForEachChild` order. Each child id becomes a
/// `Node` as the field accessors make it (`Node::new`), and each list a
/// handle (`data_list`).
/// Not in Go (perf, apiperf2): the API encoder (`encode_tree`) reads the
/// fields of a node of the encoded file once for its property mask and its
/// children. Go `VisitEachChild` visits the same fields in the same order,
/// except in a SyntaxList, a JSDocTypeLiteral and a JSDoc parameter or
/// property tag.
pub fn for_each_child_field<'d>(
    ast: &Ast,
    kind: SyntaxKind,
    n: Node,
    data: NodeData<'d>,
    f: impl FnMut(ChildField<'d>),
) {
    let file = n.file_index();
    walk_children(ast, data, &mut ChildFields { kind, n, file, f });
}

/// The walk of `for_each_child_field`. It never stops early.
struct ChildFields<F> {
    /// The Go kind of the node (`case_expression`).
    kind: SyntaxKind,
    n: Node,
    file: usize,
    f: F,
}

impl<'d, F: FnMut(ChildField<'d>)> ChildVisit<'d> for ChildFields<F> {
    #[inline(always)]
    fn node(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool {
        (self.f)(ChildField::Node(Node::new(ast, self.file, id)));
        false
    }

    #[inline(always)]
    fn opt(&mut self, ast: &Ast, id: Option<crate::astdata::NodeId>) -> bool {
        (self.f)(ChildField::Node(
            id.map_or(Node::NIL, |id| Node::new(ast, self.file, id)),
        ));
        false
    }

    #[inline(always)]
    fn list(&mut self, ast: &Ast, l: &'d crate::astdata::NodeList) -> bool {
        let l = data_list(ast, self.n, *l);
        (self.f)(ChildField::List(if l.is_nil() { NodeList::NIL } else { l }));
        false
    }

    #[inline(always)]
    fn opt_list(&mut self, ast: &Ast, l: &'d Option<crate::astdata::NodeList>) -> bool {
        let l = l.map_or(NodeList::NIL, |l| data_list(ast, self.n, l));
        (self.f)(ChildField::List(if l.is_nil() { NodeList::NIL } else { l }));
        false
    }

    #[inline(always)]
    fn mods(&mut self, ast: &Ast, m: &'d Option<crate::astdata::ModifierList>) -> bool {
        let m = m.map_or(ModifierList::NIL, |m| data_modifiers(ast, self.n, m));
        (self.f)(ChildField::Modifiers(m));
        false
    }

    #[inline(always)]
    fn ids(&mut self, _ast: &Ast, ids: &'d [crate::astdata::NodeId]) -> bool {
        (self.f)(ChildField::Ids(ids));
        false
    }

    // Go `CaseOrDefaultClause.Expression`: nil for `default:`.
    #[inline(always)]
    fn case_expression(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool {
        let n = if self.kind == SyntaxKind::CaseClause {
            Node::new(ast, self.file, id)
        } else {
            Node::NIL
        };
        (self.f)(ChildField::Node(n));
        false
    }
}

/// R3-2: the walk of `for_each_store_child_id`. The ids are slot indexes of
/// the store of the node. Slot 0 resolves to Go `nil`
/// (`resolve_store_id`), so a single child field with id 0 is skipped.
struct StoreChildIds<'l, F> {
    /// The Go kind of the node (`case_expression` reads it).
    kind: SyntaxKind,
    /// The list table of the node data.
    lists: ListIds<'l>,
    v: F,
}

impl<'d, F: StoreChildSink> ChildVisit<'d> for StoreChildIds<'_, F> {
    #[inline(always)]
    fn node(&mut self, _ast: &Ast, id: crate::astdata::NodeId) -> bool {
        id.index() != 0 && u32::try_from(id.index()).is_ok_and(|slot| self.v.child(slot))
    }

    #[inline(always)]
    fn opt(&mut self, ast: &Ast, id: Option<crate::astdata::NodeId>) -> bool {
        id.is_some_and(|id| self.node(ast, id))
    }

    // `NodeList::is_nil` of a store list: the nil marker list.
    #[inline(always)]
    fn list(&mut self, _ast: &Ast, l: &'d crate::astdata::NodeList) -> bool {
        self.lists.ids(*l).is_some_and(|ids| self.slots(ids))
    }

    #[inline(always)]
    fn opt_list(&mut self, ast: &Ast, l: &'d Option<crate::astdata::NodeList>) -> bool {
        l.as_ref().is_some_and(|l| self.list(ast, l))
    }

    // `ModifierList::is_nil` is only `None`.
    #[inline(always)]
    fn mods(&mut self, _ast: &Ast, m: &'d Option<crate::astdata::ModifierList>) -> bool {
        m.as_ref()
            .is_some_and(|m| self.lists.ids(m.list).is_some_and(|ids| self.slots(ids)))
    }

    #[inline(always)]
    fn ids(&mut self, _ast: &Ast, ids: &'d [crate::astdata::NodeId]) -> bool {
        self.slots(ids)
    }

    #[inline(always)]
    fn case_expression(&mut self, ast: &Ast, id: crate::astdata::NodeId) -> bool {
        self.kind == SyntaxKind::CaseClause && self.node(ast, id)
    }
}

impl<F: StoreChildSink> StoreChildIds<'_, F> {
    /// `v` on each slot index of `ids`, until it returns true.
    #[inline(always)]
    fn slots(&mut self, ids: &[crate::astdata::NodeId]) -> bool {
        ids.iter()
            .any(|id| u32::try_from(id.index()).is_ok_and(|slot| self.v.child(slot)))
    }
}

/// The Go `ForEachChild` fields of node data `data`, in Go order, for `w`.
// Go: ast_generated.go ForEachChild (one method per node struct)
// PORT: the per-struct Go methods are merged into one match. The order of
// each arm follows the generated Go code.
fn walk_children<'d>(ast: &Ast, data: NodeData<'d>, w: &mut impl ChildVisit<'d>) -> bool {
    macro_rules! n {
        ($x:expr) => {
            w.node(ast, $x)
        };
    }
    macro_rules! o {
        ($x:expr) => {
            w.opt(ast, $x)
        };
    }
    macro_rules! l {
        ($x:expr) => {
            w.list(ast, &$x)
        };
    }
    macro_rules! ol {
        ($x:expr) => {
            w.opt_list(ast, &$x)
        };
    }
    macro_rules! m {
        ($x:expr) => {
            w.mods(ast, &$x)
        };
    }
    match data {
        NodeData::QualifiedName(d) => n!(d.left) || n!(d.right),
        NodeData::ComputedPropertyName(d) => n!(d.expression),
        NodeData::Decorator(d) => n!(d.expression),
        NodeData::IfStatement(d) => {
            n!(d.expression) || n!(d.then_statement) || o!(d.else_statement)
        }
        NodeData::DoStatement(d) => n!(d.statement) || n!(d.expression),
        NodeData::WhileStatement(d) => n!(d.expression) || n!(d.statement),
        NodeData::ForStatement(d) => {
            o!(d.initializer) || o!(d.condition) || o!(d.incrementor) || n!(d.statement)
        }
        NodeData::ForInOrOfStatement(d) => {
            o!(d.await_modifier) || n!(d.initializer) || n!(d.expression) || n!(d.statement)
        }
        NodeData::BreakStatement(d) => o!(d.label),
        NodeData::ContinueStatement(d) => o!(d.label),
        NodeData::ReturnStatement(d) => o!(d.expression),
        NodeData::WithStatement(d) => n!(d.expression) || n!(d.statement),
        NodeData::SwitchStatement(d) => n!(d.expression) || n!(d.case_block),
        NodeData::CaseBlock(d) => l!(d.clauses),
        NodeData::CaseOrDefaultClause(d) => {
            w.case_expression(ast, d.expression) || l!(d.statements)
        }
        NodeData::ThrowStatement(d) => n!(d.expression),
        // SUBMILLI INTERVENTION (O-96): the later catch clauses, after
        // the first (none in `pin` mode); Go: ast/ast_generated.go:
        // (*TryStatement).ForEachChild
        NodeData::TryStatement(d) => {
            n!(d.try_block)
                || o!(d.catch_clause)
                || ol!(d.later_catch_clauses)
                || o!(d.finally_block)
        }
        NodeData::CatchClause(d) => o!(d.variable_declaration) || n!(d.block),
        NodeData::LabeledStatement(d) => n!(d.label) || n!(d.statement),
        NodeData::ExpressionStatement(d) => n!(d.expression),
        NodeData::Block(d) => l!(d.statements),
        NodeData::VariableStatement(d) => m!(d.modifiers) || n!(d.declaration_list),
        NodeData::VariableDeclaration(d) => {
            n!(d.name) || o!(d.exclamation_token) || o!(d.type_) || o!(d.initializer)
        }
        NodeData::VariableDeclarationList(d) => l!(d.declarations),
        NodeData::BindingPattern(d) => l!(d.elements),
        NodeData::ParameterDeclaration(d) => {
            m!(d.modifiers)
                || o!(d.dot_dot_dot_token)
                || n!(d.name)
                || o!(d.question_token)
                || o!(d.type_)
                || o!(d.initializer)
        }
        NodeData::BindingElement(d) => {
            o!(d.dot_dot_dot_token) || o!(d.property_name) || o!(d.name) || o!(d.initializer)
        }
        NodeData::MissingDeclaration(d) => m!(d.modifiers),
        NodeData::FunctionDeclaration(d) => {
            m!(d.modifiers)
                || o!(d.asterisk_token)
                || o!(d.name)
                || ol!(d.type_parameters)
                || l!(d.parameters)
                || o!(d.type_)
                || o!(d.body)
        }
        NodeData::ClassDeclaration(d) => {
            m!(d.modifiers)
                || o!(d.name)
                || ol!(d.type_parameters)
                || ol!(d.heritage_clauses)
                || l!(d.members)
        }
        NodeData::ClassExpression(d) => {
            m!(d.modifiers)
                || o!(d.name)
                || ol!(d.type_parameters)
                || ol!(d.heritage_clauses)
                || l!(d.members)
        }
        NodeData::InterfaceDeclaration(d) => {
            m!(d.modifiers)
                || n!(d.name)
                || ol!(d.type_parameters)
                || ol!(d.heritage_clauses)
                || l!(d.members)
        }
        NodeData::HeritageClause(d) => l!(d.types),
        NodeData::TypeAliasDeclaration(d) => {
            m!(d.modifiers) || n!(d.name) || ol!(d.type_parameters) || n!(d.type_)
        }
        NodeData::EnumMember(d) => n!(d.name) || o!(d.initializer),
        NodeData::EnumDeclaration(d) => m!(d.modifiers) || n!(d.name) || l!(d.members),
        NodeData::ModuleBlock(d) => l!(d.statements),
        NodeData::ImportDeclaration(d) => {
            m!(d.modifiers) || o!(d.import_clause) || n!(d.module_specifier) || o!(d.attributes)
        }
        NodeData::ExternalModuleReference(d) => n!(d.expression),
        NodeData::NamespaceImport(d) => n!(d.name),
        NodeData::NamedImports(d) => l!(d.elements),
        NodeData::ExportAssignment(d) => m!(d.modifiers) || n!(d.expression),
        NodeData::NamespaceExportDeclaration(d) => m!(d.modifiers) || n!(d.name),
        NodeData::NamespaceExport(d) => n!(d.name),
        NodeData::NamedExports(d) => l!(d.elements),
        NodeData::ExportSpecifier(d) => o!(d.property_name) || n!(d.name),
        NodeData::CallSignatureDeclaration(d) => {
            ol!(d.type_parameters) || l!(d.parameters) || o!(d.type_)
        }
        NodeData::ConstructSignatureDeclaration(d) => {
            ol!(d.type_parameters) || l!(d.parameters) || o!(d.type_)
        }
        NodeData::ConstructorDeclaration(d) => {
            m!(d.modifiers)
                || ol!(d.type_parameters)
                || l!(d.parameters)
                || o!(d.type_)
                || o!(d.body)
        }
        NodeData::GetAccessorDeclaration(d) => {
            m!(d.modifiers)
                || n!(d.name)
                || ol!(d.type_parameters)
                || l!(d.parameters)
                || o!(d.type_)
                || o!(d.body)
        }
        NodeData::SetAccessorDeclaration(d) => {
            m!(d.modifiers)
                || n!(d.name)
                || ol!(d.type_parameters)
                || l!(d.parameters)
                || o!(d.type_)
                || o!(d.body)
        }
        NodeData::IndexSignatureDeclaration(d) => {
            m!(d.modifiers) || l!(d.parameters) || n!(d.type_)
        }
        NodeData::MethodSignatureDeclaration(d) => {
            m!(d.modifiers)
                || n!(d.name)
                || o!(d.postfix_token)
                || ol!(d.type_parameters)
                || l!(d.parameters)
                || o!(d.type_)
        }
        NodeData::MethodDeclaration(d) => {
            m!(d.modifiers)
                || o!(d.asterisk_token)
                || n!(d.name)
                || o!(d.postfix_token)
                || ol!(d.type_parameters)
                || l!(d.parameters)
                || o!(d.type_)
                || o!(d.body)
        }
        NodeData::PropertySignatureDeclaration(d) => {
            m!(d.modifiers) || n!(d.name) || o!(d.postfix_token) || n!(d.type_) || n!(d.initializer)
        }
        NodeData::PropertyDeclaration(d) => {
            m!(d.modifiers) || n!(d.name) || o!(d.postfix_token) || o!(d.type_) || o!(d.initializer)
        }
        NodeData::ClassStaticBlockDeclaration(d) => m!(d.modifiers) || n!(d.body),
        NodeData::BinaryExpression(d) => n!(d.left) || n!(d.operator_token) || n!(d.right),
        NodeData::PrefixUnaryExpression(d) => n!(d.operand),
        NodeData::PostfixUnaryExpression(d) => n!(d.operand),
        NodeData::YieldExpression(d) => o!(d.asterisk_token) || o!(d.expression),
        NodeData::ArrowFunction(d) => {
            m!(d.modifiers)
                || ol!(d.type_parameters)
                || l!(d.parameters)
                || o!(d.type_)
                || n!(d.equals_greater_than_token)
                || n!(d.body)
        }
        NodeData::FunctionExpression(d) => {
            m!(d.modifiers)
                || o!(d.asterisk_token)
                || o!(d.name)
                || ol!(d.type_parameters)
                || l!(d.parameters)
                || o!(d.type_)
                || n!(d.body)
        }
        NodeData::AsExpression(d) => n!(d.expression) || n!(d.type_),
        NodeData::SatisfiesExpression(d) => n!(d.expression) || n!(d.type_),
        NodeData::ConditionalExpression(d) => {
            n!(d.condition)
                || n!(d.question_token)
                || n!(d.when_true)
                || n!(d.colon_token)
                || n!(d.when_false)
        }
        NodeData::PropertyAccessExpression(d) => {
            n!(d.expression) || o!(d.question_dot_token) || n!(d.name)
        }
        NodeData::ElementAccessExpression(d) => {
            n!(d.expression) || o!(d.question_dot_token) || n!(d.argument_expression)
        }
        NodeData::CallExpression(d) => {
            n!(d.expression) || o!(d.question_dot_token) || ol!(d.type_arguments) || l!(d.arguments)
        }
        NodeData::NewExpression(d) => n!(d.expression) || ol!(d.type_arguments) || ol!(d.arguments),
        NodeData::MetaProperty(d) => n!(d.name),
        NodeData::NonNullExpression(d) => n!(d.expression),
        NodeData::SpreadElement(d) => n!(d.expression),
        NodeData::TemplateExpression(d) => n!(d.head) || l!(d.template_spans),
        NodeData::TemplateSpan(d) => n!(d.expression) || n!(d.literal),
        NodeData::TaggedTemplateExpression(d) => {
            n!(d.tag) || o!(d.question_dot_token) || ol!(d.type_arguments) || n!(d.template)
        }
        NodeData::ParenthesizedExpression(d) => n!(d.expression),
        NodeData::ArrayLiteralExpression(d) => l!(d.elements),
        NodeData::ObjectLiteralExpression(d) => l!(d.properties),
        NodeData::SpreadAssignment(d) => n!(d.expression),
        NodeData::PropertyAssignment(d) => {
            m!(d.modifiers) || n!(d.name) || o!(d.postfix_token) || n!(d.initializer)
        }
        NodeData::ShorthandPropertyAssignment(d) => {
            m!(d.modifiers)
                || n!(d.name)
                || o!(d.postfix_token)
                || o!(d.equals_token)
                || o!(d.object_assignment_initializer)
        }
        NodeData::DeleteExpression(d) => n!(d.expression),
        NodeData::TypeOfExpression(d) => n!(d.expression),
        NodeData::VoidExpression(d) => n!(d.expression),
        NodeData::AwaitExpression(d) => n!(d.expression),
        NodeData::TypeAssertion(d) => n!(d.type_) || n!(d.expression),
        NodeData::UnionTypeNode(d) => l!(d.types),
        NodeData::IntersectionTypeNode(d) => l!(d.types),
        NodeData::ConditionalTypeNode(d) => {
            n!(d.check_type) || n!(d.extends_type) || n!(d.true_type) || n!(d.false_type)
        }
        NodeData::TypeOperatorNode(d) => n!(d.type_),
        NodeData::InferTypeNode(d) => n!(d.type_parameter),
        NodeData::ArrayTypeNode(d) => n!(d.element_type),
        NodeData::IndexedAccessTypeNode(d) => n!(d.object_type) || n!(d.index_type),
        NodeData::TypeReferenceNode(d) => n!(d.type_name) || ol!(d.type_arguments),
        NodeData::ExpressionWithTypeArguments(d) => n!(d.expression) || ol!(d.type_arguments),
        NodeData::LiteralTypeNode(d) => n!(d.literal),
        NodeData::TypePredicateNode(d) => {
            o!(d.asserts_modifier) || n!(d.parameter_name) || o!(d.type_)
        }
        NodeData::ImportAttribute(d) => n!(d.name) || n!(d.value),
        NodeData::ImportAttributes(d) => l!(d.attributes),
        NodeData::TypeQueryNode(d) => n!(d.expr_name) || ol!(d.type_arguments),
        NodeData::MappedTypeNode(d) => {
            o!(d.readonly_token)
                || n!(d.type_parameter)
                || o!(d.name_type)
                || o!(d.question_token)
                || o!(d.type_)
                || ol!(d.members)
        }
        NodeData::TypeLiteralNode(d) => l!(d.members),
        NodeData::TupleTypeNode(d) => l!(d.elements),
        NodeData::NamedTupleMember(d) => {
            o!(d.dot_dot_dot_token) || n!(d.name) || o!(d.question_token) || n!(d.type_)
        }
        NodeData::OptionalTypeNode(d) => n!(d.type_),
        NodeData::RestTypeNode(d) => n!(d.type_),
        NodeData::ParenthesizedTypeNode(d) => n!(d.type_),
        NodeData::FunctionTypeNode(d) => ol!(d.type_parameters) || l!(d.parameters) || o!(d.type_),
        NodeData::ConstructorTypeNode(d) => {
            m!(d.modifiers) || ol!(d.type_parameters) || l!(d.parameters) || o!(d.type_)
        }
        NodeData::TemplateLiteralTypeNode(d) => n!(d.head) || l!(d.template_spans),
        NodeData::TemplateLiteralTypeSpan(d) => n!(d.type_) || n!(d.literal),
        NodeData::SyntheticExpression(d) => o!(d.tuple_name_source),
        NodeData::PartiallyEmittedExpression(d) => n!(d.expression),
        NodeData::SyntaxList(d) => w.ids(ast, &d.children),
        NodeData::JsDoc(d) => l!(d.comment) || ol!(d.tags),
        NodeData::JsDocTypeExpression(d) => n!(d.type_),
        NodeData::JsDocNonNullableType(d) => n!(d.type_),
        NodeData::JsDocNullableType(d) => n!(d.type_),
        NodeData::JsDocVariadicType(d) => n!(d.type_),
        NodeData::JsDocOptionalType(d) => n!(d.type_),
        NodeData::JsDocTypeTag(d) => n!(d.tag_name) || n!(d.type_expression) || ol!(d.comment),
        NodeData::JsDocReturnTag(d) => n!(d.tag_name) || o!(d.type_expression) || ol!(d.comment),
        NodeData::JsDocSatisfiesTag(d) => n!(d.tag_name) || n!(d.type_expression) || ol!(d.comment),
        NodeData::JsDocThrowsTag(d) => n!(d.tag_name) || o!(d.type_expression) || ol!(d.comment),
        NodeData::JsDocThisTag(d) => n!(d.tag_name) || n!(d.type_expression) || ol!(d.comment),
        NodeData::JsDocOverloadTag(d) => n!(d.tag_name) || n!(d.type_expression) || ol!(d.comment),
        NodeData::JsDocUnknownTag(d) => n!(d.tag_name) || ol!(d.comment),
        NodeData::JsDocPublicTag(d) => n!(d.tag_name) || ol!(d.comment),
        NodeData::JsDocPrivateTag(d) => n!(d.tag_name) || ol!(d.comment),
        NodeData::JsDocProtectedTag(d) => n!(d.tag_name) || ol!(d.comment),
        NodeData::JsDocReadonlyTag(d) => n!(d.tag_name) || ol!(d.comment),
        NodeData::JsDocOverrideTag(d) => n!(d.tag_name) || ol!(d.comment),
        NodeData::JsDocDeprecatedTag(d) => n!(d.tag_name) || ol!(d.comment),
        NodeData::JsDocTemplateTag(d) => {
            n!(d.tag_name) || n!(d.constraint) || l!(d.type_parameters) || ol!(d.comment)
        }
        NodeData::JsDocSeeTag(d) => n!(d.tag_name) || n!(d.name_expression) || ol!(d.comment),
        NodeData::JsDocImplementsTag(d) => n!(d.tag_name) || n!(d.class_name) || ol!(d.comment),
        NodeData::JsDocAugmentsTag(d) => n!(d.tag_name) || n!(d.class_name) || ol!(d.comment),
        NodeData::JsDocImportTag(d) => {
            n!(d.tag_name)
                || o!(d.import_clause)
                || n!(d.module_specifier)
                || o!(d.attributes)
                || ol!(d.comment)
        }
        NodeData::JsDocCallbackTag(d) => {
            n!(d.tag_name) || n!(d.type_expression) || o!(d.name) || ol!(d.comment)
        }
        NodeData::JsDocTypedefTag(d) => {
            n!(d.tag_name) || o!(d.type_expression) || o!(d.name) || ol!(d.comment)
        }
        NodeData::JsDocSignature(d) => ol!(d.type_parameters) || l!(d.parameters) || o!(d.type_),
        NodeData::JsDocNameReference(d) => n!(d.name),
        // Go: ast.go:3097 forEachChild_JSDocParameterOrPropertyTag
        NodeData::JsDocParameterOrPropertyTag(d) => {
            n!(d.tag_name)
                || (d.is_name_first && (n!(d.name) || o!(d.type_expression)))
                || (!d.is_name_first && (o!(d.type_expression) || n!(d.name)))
                || ol!(d.comment)
        }
        NodeData::ModuleDeclaration(d) => {
            m!(d.modifiers) || n!(d.name) || o!(d.attributes) || o!(d.body)
        }
        NodeData::ImportEqualsDeclaration(d) => {
            m!(d.modifiers) || n!(d.name) || n!(d.module_reference)
        }
        NodeData::ExportDeclaration(d) => {
            m!(d.modifiers) || o!(d.export_clause) || o!(d.module_specifier) || o!(d.attributes)
        }
        NodeData::ImportTypeNode(d) => {
            n!(d.argument) || o!(d.attributes) || o!(d.qualifier) || ol!(d.type_arguments)
        }
        NodeData::ImportClause(d) => o!(d.name) || o!(d.named_bindings),
        NodeData::ImportSpecifier(d) => o!(d.property_name) || n!(d.name),
        NodeData::JsDocLink(d) => o!(d.name),
        NodeData::JsDocLinkCode(d) => o!(d.name),
        NodeData::JsDocLinkPlain(d) => o!(d.name),
        NodeData::TypeParameterDeclaration(d) => {
            m!(d.modifiers)
                || n!(d.name)
                || o!(d.constraint)
                || o!(d.expression)
                || o!(d.default_type)
        }
        NodeData::SyntheticReferenceExpression(d) => n!(d.expression) || n!(d.this_arg),
        NodeData::JsDocTypeLiteral(d) => match &d.js_doc_property_tags {
            Some(tags) => w.ids(ast, tags),
            None => false,
        },
        NodeData::SourceFile(d) => l!(d.statements) || n!(d.end_of_file_token),
        // The data of the kinds of `has_no_child_fields`. Every variant is
        // listed, so a new variant must pick an arm.
        NodeData::Token(_)
        | NodeData::Identifier(_)
        | NodeData::PrivateIdentifier(_)
        | NodeData::KeywordExpression(_)
        | NodeData::KeywordTypeNode(_)
        | NodeData::NumericLiteral(_)
        | NodeData::BigIntLiteral(_)
        | NodeData::StringLiteral(_)
        | NodeData::RegularExpressionLiteral(_)
        | NodeData::NoSubstitutionTemplateLiteral(_)
        | NodeData::TemplateHead(_)
        | NodeData::TemplateMiddle(_)
        | NodeData::TemplateTail(_)
        | NodeData::ThisTypeNode(_)
        | NodeData::OmittedExpression(_)
        | NodeData::SemicolonClassElement(_)
        | NodeData::EmptyStatement(_)
        | NodeData::DebuggerStatement(_)
        | NodeData::JsDocAllType(_)
        | NodeData::JsDocText(_)
        | NodeData::NotEmittedStatement(_)
        | NodeData::NotEmittedTypeElement(_) => false,
    }
}

/// Go `(*Node).ForEachChild` (ast_generated.go:8693) has no case for these
/// kinds and returns false: every token kind (identifiers, literals,
/// punctuation, keywords) and the node kinds with no child field. Their
/// data is a variant of the last arm of `walk_children`, which visits
/// nothing.
#[inline]
pub(crate) const fn has_no_child_fields(kind: SyntaxKind) -> bool {
    kind.is_token()
        || matches!(
            kind,
            SyntaxKind::ThisType
                | SyntaxKind::OmittedExpression
                | SyntaxKind::SemicolonClassElement
                | SyntaxKind::EmptyStatement
                | SyntaxKind::DebuggerStatement
                | SyntaxKind::JsDocAllType
                | SyntaxKind::JsDocText
                | SyntaxKind::NotEmittedStatement
                | SyntaxKind::NotEmittedTypeElement
        )
}

// ──────────────────────────────────────────────────────────────────────
// Subtree facts (ast.go computeSubtreeFacts / propagateSubtreeFacts)
// ──────────────────────────────────────────────────────────────────────

// Go: subtreefacts.go SubtreeExclusions*
const EXCL_NODE: SubtreeFacts = SubtreeFacts::COMPUTED;
const EXCL_ARROW_FUNCTION: SubtreeFacts = EXCL_NODE
    .union(SubtreeFacts::SUBTREE_CONTAINS_AWAIT)
    .union(SubtreeFacts::SUBTREE_CONTAINS_OBJECT_REST_OR_SPREAD);
const EXCL_FUNCTION: SubtreeFacts = EXCL_NODE
    .union(SubtreeFacts::SUBTREE_CONTAINS_LEXICAL_THIS)
    .union(SubtreeFacts::SUBTREE_CONTAINS_LEXICAL_SUPER)
    .union(SubtreeFacts::SUBTREE_CONTAINS_AWAIT)
    .union(SubtreeFacts::SUBTREE_CONTAINS_OBJECT_REST_OR_SPREAD);
const EXCL_CONSTRUCTOR: SubtreeFacts = EXCL_FUNCTION;
const EXCL_METHOD: SubtreeFacts = EXCL_FUNCTION;
const EXCL_ACCESSOR: SubtreeFacts = EXCL_FUNCTION;
const EXCL_PROPERTY: SubtreeFacts = EXCL_NODE
    .union(SubtreeFacts::SUBTREE_CONTAINS_LEXICAL_THIS)
    .union(SubtreeFacts::SUBTREE_CONTAINS_LEXICAL_SUPER);
const EXCL_MODULE: SubtreeFacts = EXCL_PROPERTY;
const EXCL_OBJECT_LITERAL: SubtreeFacts =
    EXCL_NODE.union(SubtreeFacts::SUBTREE_CONTAINS_OBJECT_REST_OR_SPREAD);
const EXCL_VARIABLE_DECLARATION_LIST: SubtreeFacts = EXCL_OBJECT_LITERAL;
const EXCL_CATCH_CLAUSE: SubtreeFacts = EXCL_OBJECT_LITERAL;
const EXCL_BINDING_PATTERN: SubtreeFacts =
    EXCL_NODE.union(SubtreeFacts::SUBTREE_CONTAINS_REST_OR_SPREAD);

const TS: SubtreeFacts = SubtreeFacts::SUBTREE_CONTAINS_TYPE_SCRIPT;
const NONE_FACTS: SubtreeFacts = SubtreeFacts::NONE;

/// Go `core.IfElse(cond, facts, SubtreeFactsNone)`.
fn facts_if(cond: bool, facts: SubtreeFacts) -> SubtreeFacts {
    if cond { facts } else { NONE_FACTS }
}

// Go: subtreefacts.go:89 propagateEraseableSyntaxListSubtreeFacts
fn propagate_eraseable_list(children: DataList) -> SubtreeFacts {
    facts_if(children.is_some(), TS)
}

// Go: subtreefacts.go:93 propagateEraseableSyntaxSubtreeFacts
fn propagate_eraseable(child: Node) -> SubtreeFacts {
    facts_if(child.is_some(), TS)
}

// Go: subtreefacts.go:97 propagateObjectBindingElementSubtreeFacts
fn propagate_object_binding_element(ast: &Ast, child: Node) -> SubtreeFacts {
    let mut facts = propagate_subtree_facts(ast, child);
    if facts.intersects(SubtreeFacts::SUBTREE_CONTAINS_REST_OR_SPREAD) {
        facts = facts.without(SubtreeFacts::SUBTREE_CONTAINS_REST_OR_SPREAD);
        facts |= SubtreeFacts::SUBTREE_CONTAINS_OBJECT_REST_OR_SPREAD
            | SubtreeFacts::SUBTREE_CONTAINS_ES_OBJECT_REST_OR_SPREAD;
    }
    facts
}

// Go: subtreefacts.go:106 propagateBindingElementSubtreeFacts
fn propagate_binding_element(ast: &Ast, child: Node) -> SubtreeFacts {
    propagate_subtree_facts(ast, child).without(SubtreeFacts::SUBTREE_CONTAINS_REST_OR_SPREAD)
}

// Go: subtreefacts.go:110 propagateSubtreeFacts
/// The facts a child adds to its parent. None for a nil child.
fn propagate_subtree_facts(ast: &Ast, child: Node) -> SubtreeFacts {
    if child.is_nil() {
        return NONE_FACTS;
    }
    propagate_node_facts(ast, child)
}

// Go: subtreefacts.go:117 propagateNodeListSubtreeFacts
// Go: subtreefacts.go:128 propagateModifierListSubtreeFacts (with
// `propagate_subtree_facts`)
// PORT: the list is read from the node data as a handle (`DataList`).
fn propagate_node_list(
    ast: &Ast,
    children: DataList,
    propagate: fn(&Ast, Node) -> SubtreeFacts,
) -> SubtreeFacts {
    let mut facts = NONE_FACTS;
    for child in children.nodes(ast) {
        facts |= propagate(ast, child);
    }
    facts
}

/// True for Go node types that embed `CompositeBase` (directly, or through
/// `ClassLikeBase` or `AccessorDeclarationBase`), on the data `d` of node
/// `n`. Go caches `SubtreeFacts()` only for these types (`ast.go:1602`).
#[inline]
fn is_composite_data(ast: &Ast, n: Node, d: NodeData<'_>) -> bool {
    match d {
        // PORT: a PropertyDeclaration that Go parses as a PropertySignature
        // (`is_type_syntax_data`).
        NodeData::PropertyDeclaration(_) => n.kind(ast) != SyntaxKind::PropertySignature,
        NodeData::ClassDeclaration(_)
        | NodeData::ClassExpression(_)
        | NodeData::GetAccessorDeclaration(_)
        | NodeData::SetAccessorDeclaration(_)
        | NodeData::QualifiedName(_)
        | NodeData::ComputedPropertyName(_)
        | NodeData::Decorator(_)
        | NodeData::IfStatement(_)
        | NodeData::DoStatement(_)
        | NodeData::WhileStatement(_)
        | NodeData::ForStatement(_)
        | NodeData::ForInOrOfStatement(_)
        | NodeData::ReturnStatement(_)
        | NodeData::WithStatement(_)
        | NodeData::SwitchStatement(_)
        | NodeData::CaseBlock(_)
        | NodeData::CaseOrDefaultClause(_)
        | NodeData::ThrowStatement(_)
        | NodeData::TryStatement(_)
        | NodeData::CatchClause(_)
        | NodeData::Block(_)
        | NodeData::VariableStatement(_)
        | NodeData::VariableDeclaration(_)
        | NodeData::VariableDeclarationList(_)
        | NodeData::BindingPattern(_)
        | NodeData::ParameterDeclaration(_)
        | NodeData::BindingElement(_)
        | NodeData::FunctionDeclaration(_)
        | NodeData::HeritageClause(_)
        | NodeData::EnumMember(_)
        | NodeData::EnumDeclaration(_)
        | NodeData::ModuleBlock(_)
        | NodeData::ImportDeclaration(_)
        | NodeData::NamedImports(_)
        | NodeData::ExportAssignment(_)
        | NodeData::NamedExports(_)
        | NodeData::ExportSpecifier(_)
        | NodeData::ConstructorDeclaration(_)
        | NodeData::MethodDeclaration(_)
        | NodeData::ClassStaticBlockDeclaration(_)
        | NodeData::BinaryExpression(_)
        | NodeData::ArrowFunction(_)
        | NodeData::FunctionExpression(_)
        | NodeData::ConditionalExpression(_)
        | NodeData::PropertyAccessExpression(_)
        | NodeData::ElementAccessExpression(_)
        | NodeData::CallExpression(_)
        | NodeData::NewExpression(_)
        | NodeData::MetaProperty(_)
        | NodeData::TemplateExpression(_)
        | NodeData::TaggedTemplateExpression(_)
        | NodeData::ArrayLiteralExpression(_)
        | NodeData::ObjectLiteralExpression(_)
        | NodeData::PropertyAssignment(_)
        | NodeData::ShorthandPropertyAssignment(_)
        | NodeData::ExpressionWithTypeArguments(_)
        | NodeData::ImportAttribute(_)
        | NodeData::ImportAttributes(_)
        | NodeData::ModuleDeclaration(_)
        | NodeData::ImportEqualsDeclaration(_)
        | NodeData::ExportDeclaration(_)
        | NodeData::ImportClause(_)
        | NodeData::ImportSpecifier(_)
        | NodeData::SourceFile(_) => true,
        _ => false,
    }
}

/// True for Go node types that embed `TypeSyntaxBase`, on the data `d` of
/// node `n`.
// PERF: emitast1 F2. The callers load the data once and pass it in; this
// was two data reads of its own for each node (`with_data!` twice).
#[inline]
fn is_type_syntax_data(ast: &Ast, n: Node, d: NodeData<'_>) -> bool {
    match d {
        // PORT: a PropertyDeclaration that Go parses as a PropertySignature.
        NodeData::PropertyDeclaration(_) => n.kind(ast) == SyntaxKind::PropertySignature,
        NodeData::InterfaceDeclaration(_)
        | NodeData::TypeAliasDeclaration(_)
        | NodeData::NamespaceExportDeclaration(_)
        | NodeData::CallSignatureDeclaration(_)
        | NodeData::ConstructSignatureDeclaration(_)
        | NodeData::IndexSignatureDeclaration(_)
        | NodeData::MethodSignatureDeclaration(_)
        | NodeData::PropertySignatureDeclaration(_)
        | NodeData::TypeParameterDeclaration(_)
        | NodeData::KeywordTypeNode(_)
        | NodeData::UnionTypeNode(_)
        | NodeData::IntersectionTypeNode(_)
        | NodeData::ConditionalTypeNode(_)
        | NodeData::TypeOperatorNode(_)
        | NodeData::InferTypeNode(_)
        | NodeData::ArrayTypeNode(_)
        | NodeData::IndexedAccessTypeNode(_)
        | NodeData::TypeReferenceNode(_)
        | NodeData::LiteralTypeNode(_)
        | NodeData::ThisTypeNode(_)
        | NodeData::TypePredicateNode(_)
        | NodeData::TypeQueryNode(_)
        | NodeData::MappedTypeNode(_)
        | NodeData::TypeLiteralNode(_)
        | NodeData::TupleTypeNode(_)
        | NodeData::NamedTupleMember(_)
        | NodeData::OptionalTypeNode(_)
        | NodeData::RestTypeNode(_)
        | NodeData::ParenthesizedTypeNode(_)
        | NodeData::FunctionTypeNode(_)
        | NodeData::ConstructorTypeNode(_)
        | NodeData::TemplateLiteralTypeNode(_)
        | NodeData::TemplateLiteralTypeSpan(_)
        | NodeData::ImportTypeNode(_)
        | NodeData::JsDocTypeExpression(_)
        | NodeData::JsDocNonNullableType(_)
        | NodeData::JsDocNullableType(_)
        | NodeData::JsDocAllType(_)
        | NodeData::JsDocVariadicType(_)
        | NodeData::JsDocOptionalType(_)
        | NodeData::JsDocSignature(_)
        | NodeData::JsDocNameReference(_)
        | NodeData::JsDocTypeLiteral(_) => true,
        _ => false,
    }
}

// Go: ast.go:1173 (*NodeDefault).propagateSubtreeFacts and the per-type
// propagateSubtreeFacts overrides in ast.go.
// PORT: the Go overrides are merged into one match on the node data.
// PERF: emitast1 F2. One data read per child: the type syntax test, the
// facts of a child that has none cached yet and the exclusion all use it.
fn propagate_node_facts(ast: &Ast, n: Node) -> SubtreeFacts {
    with_data!(ast, n, |d| propagate_node_facts_of_data(ast, n, d))
}

/// `propagate_node_facts` over the data `d` of `n`, read in place.
fn propagate_node_facts_of_data(ast: &Ast, n: Node, d: NodeData<'_>) -> SubtreeFacts {
    // Go: ast.go:1546 (*TypeSyntaxBase).propagateSubtreeFacts
    if is_type_syntax_data(ast, n, d) {
        return TS;
    }
    let facts = non_type_subtree_facts(ast, n, d);
    let f = n.file_index();
    match d {
        NodeData::CatchClause(_) => facts.without(EXCL_CATCH_CLAUSE),
        NodeData::VariableDeclarationList(_) => facts.without(EXCL_VARIABLE_DECLARATION_LIST),
        NodeData::BindingPattern(_) => facts.without(EXCL_BINDING_PATTERN),
        NodeData::FunctionDeclaration(_) | NodeData::FunctionExpression(_) => {
            facts.without(EXCL_FUNCTION)
        }
        NodeData::ModuleDeclaration(_) => facts.without(EXCL_MODULE),
        NodeData::ConstructorDeclaration(_) => facts.without(EXCL_CONSTRUCTOR),
        // `req(f, d.name)` is `n.name()` (the name column of a store node
        // holds the same child).
        NodeData::GetAccessorDeclaration(d) => {
            facts.without(EXCL_ACCESSOR) | propagate_subtree_facts(ast, req(ast, f, d.name))
        }
        NodeData::SetAccessorDeclaration(d) => {
            facts.without(EXCL_ACCESSOR) | propagate_subtree_facts(ast, req(ast, f, d.name))
        }
        NodeData::MethodDeclaration(d) => {
            facts.without(EXCL_METHOD) | propagate_subtree_facts(ast, req(ast, f, d.name))
        }
        NodeData::PropertyDeclaration(d) => {
            facts.without(EXCL_PROPERTY) | propagate_subtree_facts(ast, req(ast, f, d.name))
        }
        NodeData::ArrowFunction(_) => facts.without(EXCL_ARROW_FUNCTION),
        NodeData::ObjectLiteralExpression(_) => facts.without(EXCL_OBJECT_LITERAL),
        // Parameter, Class, OuterExpression, PropertyAccess, ElementAccess,
        // Call, New and ArrayLiteral exclusions all equal the Node exclusion.
        _ => facts.without(EXCL_NODE),
    }
}

// Go: ast.go:1527 (*CompositeBase).subtreeFactsWorker and ast.go:1234 (at fed0bf24149f; removed by ts#64773)
// (*NodeDefault).subtreeFactsWorker
/// Go `n.SubtreeFacts()` for node `n` whose data `d` the caller loaded. A
/// node of a `CompositeBase` kind gets the cached facts, or the facts
/// computed from `d` (and cached). Any other node (a token, an identifier,
/// a literal, type syntax) gets the facts computed from `d`, not cached.
fn subtree_facts_with_data(ast: &Ast, n: Node, d: NodeData<'_>) -> SubtreeFacts {
    if is_type_syntax_data(ast, n, d) {
        // Go: ast.go:1544 (*TypeSyntaxBase).computeSubtreeFacts
        return TS;
    }
    non_type_subtree_facts(ast, n, d)
}

/// `subtree_facts_with_data` for a node that is not type syntax
/// (`is_type_syntax_data`), which the caller checked.
// PERF: factscol1a. Caching every node cost 2 thread-local map accesses per
// node (4.9x Go's instructions in the facts walk of a 5 MB JS file).
// PERF: factscol1b. A published node reads and writes one word of the facts
// column of its file, as Go does. The type syntax test is made once per node,
// not once more here: in a deep chain of nodes that Go does not cache
// (`await await ... x`), each step was 2 tests.
#[inline]
fn non_type_subtree_facts(ast: &Ast, n: Node, d: NodeData<'_>) -> SubtreeFacts {
    ast.debug_ensure(
        || !is_type_syntax_data(ast, n, d),
        "a node read as an expression is type syntax",
    );
    if !is_composite_data(ast, n, d) {
        return subtree_facts_of_data(ast, n, d);
    }
    composite_subtree_facts(ast, n, d)
}

/// `non_type_subtree_facts` for a node of a `CompositeBase` kind: the
/// cached facts, or the facts computed from `d`, cached.
#[inline(never)]
fn composite_subtree_facts(ast: &Ast, n: Node, d: NodeData<'_>) -> SubtreeFacts {
    if let Some(word) = super::store::published_facts_word(ast, n) {
        if let Some(facts) = computed_facts(SubtreeFacts(word.get())) {
            return facts;
        }
        let facts = subtree_facts_of_data(ast, n, d).without(SubtreeFacts::COMPUTED);
        word.set((facts | SubtreeFacts::COMPUTED).0);
        return facts;
    }
    if let Some(facts) = cached_unpublished_subtree_facts(ast, n) {
        return facts;
    }
    let facts = subtree_facts_of_data(ast, n, d).without(SubtreeFacts::COMPUTED);
    cache_unpublished_subtree_facts(ast, n, facts);
    facts
}

// Go: ast.go computeSubtreeFacts overrides (ast.go:1544 to ast.go:2748) and
// ast_generated.go computeSubtreeFacts methods.
// PORT: the Go per-type methods are merged into one match. Types without an
// override use Go `(*NodeDefault).computeSubtreeFacts`, which is None.
// `(*TypeSyntaxBase).computeSubtreeFacts` is in `subtree_facts_with_data`.
/// Go `computeSubtreeFacts` over the data `d` of `n`, read in place, for a
/// node that is not type syntax (`non_type_subtree_facts`).
fn subtree_facts_of_data(ast: &Ast, n: Node, d: NodeData<'_>) -> SubtreeFacts {
    let f = n.file_index();
    macro_rules! p {
        ($x:expr) => {
            propagate_subtree_facts(ast, req(ast, f, $x))
        };
    }
    macro_rules! po {
        ($x:expr) => {
            propagate_subtree_facts(ast, opt(ast, f, $x))
        };
    }
    macro_rules! pl {
        ($x:expr) => {
            propagate_node_list(ast, DataList::req(ast, n, &$x), propagate_subtree_facts)
        };
    }
    macro_rules! pol {
        ($x:expr) => {
            propagate_node_list(ast, DataList::opt(ast, n, &$x), propagate_subtree_facts)
        };
    }
    macro_rules! pm {
        ($x:expr) => {
            propagate_node_list(ast, DataList::mods(ast, n, &$x), propagate_subtree_facts)
        };
    }
    macro_rules! el {
        ($x:expr) => {
            propagate_eraseable_list(DataList::opt(ast, n, &$x))
        };
    }
    macro_rules! e {
        ($x:expr) => {
            propagate_eraseable(opt(ast, f, $x))
        };
    }
    let ambient = |m: &Option<crate::astdata::ModifierList>| {
        in_place_modifier_flags(ast, n, m).intersects(ModifierFlags::AMBIENT)
    };
    match d {
        // Go: ast.go:1548 (*Token).computeSubtreeFacts
        NodeData::Token(_) => match n.kind(ast) {
            SyntaxKind::UsingKeyword => SubtreeFacts::SUBTREE_CONTAINS_USING,
            SyntaxKind::PublicKeyword
            | SyntaxKind::PrivateKeyword
            | SyntaxKind::ProtectedKeyword
            | SyntaxKind::ReadonlyKeyword
            | SyntaxKind::AbstractKeyword
            | SyntaxKind::DeclareKeyword
            | SyntaxKind::ConstKeyword
            | SyntaxKind::AnyKeyword
            | SyntaxKind::NumberKeyword
            | SyntaxKind::BigIntKeyword
            | SyntaxKind::NeverKeyword
            | SyntaxKind::ObjectKeyword
            | SyntaxKind::InKeyword
            | SyntaxKind::OutKeyword
            | SyntaxKind::OverrideKeyword
            | SyntaxKind::StringKeyword
            | SyntaxKind::BooleanKeyword
            | SyntaxKind::SymbolKeyword
            | SyntaxKind::VoidKeyword
            | SyntaxKind::UnknownKeyword
            | SyntaxKind::UndefinedKeyword
            | SyntaxKind::ExportKeyword => TS,
            SyntaxKind::AccessorKeyword => SubtreeFacts::SUBTREE_CONTAINS_CLASS_FIELDS,
            SyntaxKind::AsyncKeyword => SubtreeFacts::SUBTREE_CONTAINS_ANY_AWAIT,
            SyntaxKind::SuperKeyword => SubtreeFacts::SUBTREE_CONTAINS_LEXICAL_SUPER,
            SyntaxKind::ThisKeyword => SubtreeFacts::SUBTREE_CONTAINS_LEXICAL_THIS,
            SyntaxKind::AsteriskAsteriskToken | SyntaxKind::AsteriskAsteriskEqualsToken => {
                SubtreeFacts::SUBTREE_CONTAINS_EXPONENTIATION_OPERATOR
            }
            SyntaxKind::QuestionQuestionToken => SubtreeFacts::SUBTREE_CONTAINS_NULLISH_COALESCING,
            SyntaxKind::QuestionDotToken => SubtreeFacts::SUBTREE_CONTAINS_OPTIONAL_CHAINING,
            SyntaxKind::QuestionQuestionEqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken => {
                SubtreeFacts::SUBTREE_CONTAINS_LOGICAL_ASSIGNMENTS
            }
            _ => NONE_FACTS,
        },
        // Go: ast.go:1595 (*PrivateIdentifier).computeSubtreeFacts
        NodeData::PrivateIdentifier(_) => SubtreeFacts::SUBTREE_CONTAINS_CLASS_FIELDS,
        // Go: ast.go:1603 (*Decorator).computeSubtreeFacts
        NodeData::Decorator(d) => p!(d.expression) | TS,
        // Go: ast.go:1609 (*ForInOrOfStatement).computeSubtreeFacts
        NodeData::ForInOrOfStatement(d) => {
            p!(d.initializer)
                | p!(d.expression)
                | p!(d.statement)
                | facts_if(
                    d.await_modifier.is_some(),
                    SubtreeFacts::SUBTREE_CONTAINS_FOR_AWAIT_OR_ASYNC_GENERATOR,
                )
        }
        // Go: ast.go:1616 (*ReturnStatement).computeSubtreeFacts
        NodeData::ReturnStatement(d) => {
            po!(d.expression) | SubtreeFacts::SUBTREE_CONTAINS_FOR_AWAIT_OR_ASYNC_GENERATOR
        }
        // Go: ast.go:1621 (*CatchClause).computeSubtreeFacts
        NodeData::CatchClause(d) => {
            po!(d.variable_declaration)
                | p!(d.block)
                | facts_if(
                    d.variable_declaration.is_none(),
                    SubtreeFacts::SUBTREE_CONTAINS_MISSING_CATCH_CLAUSE_VARIABLE,
                )
        }
        // Go: ast.go:1634 (*VariableStatement).computeSubtreeFacts
        NodeData::VariableStatement(d) => {
            if ambient(&d.modifiers) {
                TS
            } else {
                pm!(d.modifiers) | p!(d.declaration_list)
            }
        }
        // Go: ast.go:1643 (*VariableDeclaration).computeSubtreeFacts
        NodeData::VariableDeclaration(d) => {
            p!(d.name) | e!(d.exclamation_token) | e!(d.type_) | po!(d.initializer)
        }
        // Go: ast.go:1650 (*VariableDeclarationList).computeSubtreeFacts
        NodeData::VariableDeclarationList(d) => {
            pl!(d.declarations)
                | facts_if(
                    n.flags(ast).intersects(NodeFlags::USING),
                    SubtreeFacts::SUBTREE_CONTAINS_USING,
                )
        }
        // Go: ast.go:1659 (*BindingPattern).computeSubtreeFacts
        NodeData::BindingPattern(d) => match n.kind(ast) {
            SyntaxKind::ObjectBindingPattern => propagate_node_list(
                ast,
                DataList::req(ast, n, &d.elements),
                propagate_object_binding_element,
            ),
            SyntaxKind::ArrayBindingPattern => propagate_node_list(
                ast,
                DataList::req(ast, n, &d.elements),
                propagate_binding_element,
            ),
            _ => NONE_FACTS,
        },
        // Go: ast.go:1674 (*ParameterDeclaration).computeSubtreeFacts
        NodeData::ParameterDeclaration(d) => {
            let name = req(ast, f, d.name);
            if name.is_some() && is_this_identifier(ast, name) {
                TS
            } else {
                pm!(d.modifiers)
                    | propagate_subtree_facts(ast, name)
                    | e!(d.question_token)
                    | e!(d.type_)
                    | po!(d.initializer)
            }
        }
        // Go: ast.go:1690 (*BindingElement).computeSubtreeFacts
        NodeData::BindingElement(d) => {
            po!(d.property_name)
                | po!(d.name)
                | po!(d.initializer)
                | facts_if(
                    d.dot_dot_dot_token.is_some(),
                    SubtreeFacts::SUBTREE_CONTAINS_REST_OR_SPREAD,
                )
        }
        // Go: ast.go:1697 (*FunctionDeclaration).computeSubtreeFacts
        NodeData::FunctionDeclaration(d) => {
            let flags = n.modifier_flags(ast);
            if d.body.is_none() || flags.intersects(ModifierFlags::AMBIENT) {
                TS
            } else {
                let is_async = flags.intersects(ModifierFlags::ASYNC);
                let is_generator = d.asterisk_token.is_some();
                pm!(d.modifiers)
                    | po!(d.asterisk_token)
                    | po!(d.name)
                    | el!(d.type_parameters)
                    | pl!(d.parameters)
                    | e!(d.type_)
                    | po!(d.body)
                    | facts_if(
                        is_async && is_generator,
                        SubtreeFacts::SUBTREE_CONTAINS_FOR_AWAIT_OR_ASYNC_GENERATOR,
                    )
                    | facts_if(
                        is_async && !is_generator,
                        SubtreeFacts::SUBTREE_CONTAINS_ANY_AWAIT,
                    )
            }
        }
        // Go: ast.go:1726 (*ClassLikeBase).computeSubtreeFacts
        NodeData::ClassDeclaration(d) => {
            if ambient(&d.modifiers) {
                TS
            } else {
                pm!(d.modifiers)
                    | po!(d.name)
                    | el!(d.type_parameters)
                    | pol!(d.heritage_clauses)
                    | pl!(d.members)
            }
        }
        NodeData::ClassExpression(d) => {
            if ambient(&d.modifiers) {
                TS
            } else {
                pm!(d.modifiers)
                    | po!(d.name)
                    | el!(d.type_parameters)
                    | pol!(d.heritage_clauses)
                    | pl!(d.members)
            }
        }
        // Go: ast.go:1746 (*HeritageClause).computeSubtreeFacts
        NodeData::HeritageClause(d) => match d.token {
            SyntaxKind::ExtendsKeyword => pl!(d.types),
            SyntaxKind::ImplementsKeyword => TS,
            _ => NONE_FACTS,
        },
        // Go: ast.go:1761 (*EnumMember).computeSubtreeFacts
        NodeData::EnumMember(d) => p!(d.name) | po!(d.initializer) | TS,
        // Go: ast.go:1767 (*EnumDeclaration).computeSubtreeFacts
        NodeData::EnumDeclaration(d) => {
            if ambient(&d.modifiers) {
                TS
            } else {
                pm!(d.modifiers) | p!(d.name) | pl!(d.members) | TS
            }
        }
        // Go: ast.go:1778 (*ModuleDeclaration).computeSubtreeFacts
        NodeData::ModuleDeclaration(d) => {
            if n.modifier_flags(ast).intersects(ModifierFlags::AMBIENT) {
                TS
            } else {
                pm!(d.modifiers) | p!(d.name) | po!(d.body) | TS
            }
        }
        // Go: ast.go:1793 (*ImportEqualsDeclaration).computeSubtreeFacts
        NodeData::ImportEqualsDeclaration(d) => {
            if d.is_type_only || !is_external_module_reference(ast, req(ast, f, d.module_reference))
            {
                TS
            } else {
                pm!(d.modifiers) | p!(d.name) | p!(d.module_reference)
            }
        }
        // Go: ast.go:1807 (*ImportSpecifier).computeSubtreeFacts
        NodeData::ImportSpecifier(d) => {
            if d.is_type_only {
                TS
            } else {
                po!(d.property_name) | p!(d.name)
            }
        }
        // Go: ast.go:1816 (*ImportClause).computeSubtreeFacts
        NodeData::ImportClause(d) => {
            if d.phase_modifier == Some(SyntaxKind::TypeKeyword) {
                TS
            } else {
                po!(d.name) | po!(d.named_bindings)
            }
        }
        // Go: ast.go:1825 (*ExportAssignment).computeSubtreeFacts
        NodeData::ExportAssignment(d) => {
            pm!(d.modifiers) | p!(d.expression) | facts_if(d.is_export_equals, TS)
        }
        // Go: ast.go:1833 (*ExportDeclaration).computeSubtreeFacts
        NodeData::ExportDeclaration(d) => {
            pm!(d.modifiers)
                | po!(d.export_clause)
                | po!(d.module_specifier)
                | po!(d.attributes)
                | facts_if(d.is_type_only, TS)
        }
        // Go: ast.go:1841 (*ExportSpecifier).computeSubtreeFacts
        NodeData::ExportSpecifier(d) => {
            if d.is_type_only {
                TS
            } else {
                po!(d.property_name) | p!(d.name)
            }
        }
        // Go: ast.go:1856 (*ConstructorDeclaration).computeSubtreeFacts
        NodeData::ConstructorDeclaration(d) => {
            if d.body.is_none() {
                TS
            } else {
                pm!(d.modifiers)
                    | el!(d.type_parameters)
                    | pl!(d.parameters)
                    | e!(d.type_)
                    | po!(d.body)
            }
        }
        // Go: ast.go:1875 (*AccessorDeclarationBase).computeSubtreeFacts
        NodeData::GetAccessorDeclaration(d) => {
            if d.body.is_none() {
                TS
            } else {
                pm!(d.modifiers)
                    | p!(d.name)
                    | el!(d.type_parameters)
                    | pl!(d.parameters)
                    | e!(d.type_)
                    | po!(d.body)
            }
        }
        NodeData::SetAccessorDeclaration(d) => {
            if d.body.is_none() {
                TS
            } else {
                pm!(d.modifiers)
                    | p!(d.name)
                    | el!(d.type_parameters)
                    | pl!(d.parameters)
                    | e!(d.type_)
                    | po!(d.body)
            }
        }
        // Go: ast.go:1894 (*MethodDeclaration).computeSubtreeFacts
        NodeData::MethodDeclaration(d) => {
            if d.body.is_none() {
                TS
            } else {
                let is_async = modifiers_have_async(ast, n, &d.modifiers);
                let is_generator = d.asterisk_token.is_some();
                pm!(d.modifiers)
                    | po!(d.asterisk_token)
                    | p!(d.name)
                    | e!(d.postfix_token)
                    | el!(d.type_parameters)
                    | pl!(d.parameters)
                    | po!(d.body)
                    | e!(d.type_)
                    | facts_if(
                        is_async && is_generator,
                        SubtreeFacts::SUBTREE_CONTAINS_FOR_AWAIT_OR_ASYNC_GENERATOR,
                    )
                    | facts_if(
                        is_async && !is_generator,
                        SubtreeFacts::SUBTREE_CONTAINS_ANY_AWAIT,
                    )
            }
        }
        // Go: ast.go:1919 (*PropertyDeclaration).computeSubtreeFacts
        NodeData::PropertyDeclaration(d) => {
            pm!(d.modifiers)
                | p!(d.name)
                | e!(d.postfix_token)
                | e!(d.type_)
                | po!(d.initializer)
                | SubtreeFacts::SUBTREE_CONTAINS_CLASS_FIELDS
        }
        // Go: ast.go:1933 (*ClassStaticBlockDeclaration).computeSubtreeFacts
        NodeData::ClassStaticBlockDeclaration(d) => {
            pm!(d.modifiers) | p!(d.body) | SubtreeFacts::SUBTREE_CONTAINS_CLASS_FIELDS
        }
        // Go: ast.go:1939 (*KeywordExpression).computeSubtreeFacts
        NodeData::KeywordExpression(_) => match n.kind(ast) {
            SyntaxKind::ThisKeyword => SubtreeFacts::SUBTREE_CONTAINS_LEXICAL_THIS,
            SyntaxKind::SuperKeyword => SubtreeFacts::SUBTREE_CONTAINS_LEXICAL_SUPER,
            _ => NONE_FACTS,
        },
        // Go: ast.go:1953 (*BigIntLiteral).computeSubtreeFacts
        NodeData::BigIntLiteral(_) => NONE_FACTS,
        // Go: ast.go:1957 (*Identifier).computeSubtreeFacts
        NodeData::Identifier(_) => SubtreeFacts::SUBTREE_CONTAINS_IDENTIFIER,
        // Go: ast.go:1961 (*NoSubstitutionTemplateLiteral).computeSubtreeFacts
        NodeData::NoSubstitutionTemplateLiteral(_) => facts_if(
            n.template_flags(ast)
                .intersects(TokenFlags::CONTAINS_INVALID_ESCAPE),
            SubtreeFacts::SUBTREE_CONTAINS_INVALID_TEMPLATE_ESCAPE,
        ),
        // Go: ast.go:1968 (*BinaryExpression).computeSubtreeFacts
        NodeData::BinaryExpression(d) => {
            let left = req(ast, f, d.left);
            let operator_kind = req(ast, f, d.operator_token).kind(ast);
            let mut facts = propagate_subtree_facts(ast, left)
                | p!(d.operator_token)
                | p!(d.right)
                | facts_if(
                    operator_kind == SyntaxKind::InKeyword && is_private_identifier(ast, left),
                    SubtreeFacts::SUBTREE_CONTAINS_CLASS_FIELDS
                        | SubtreeFacts::SUBTREE_CONTAINS_PRIVATE_IDENTIFIER_IN_EXPRESSION,
                );
            if operator_kind == SyntaxKind::EqualsToken
                && (is_object_literal_expression(ast, left)
                    || is_array_literal_expression(ast, left))
                && contains_object_rest_or_spread(ast, left)
            {
                facts |= SubtreeFacts::SUBTREE_CONTAINS_OBJECT_REST_OR_SPREAD;
            }
            facts
        }
        // Go: ast.go:1985 (*YieldExpression).computeSubtreeFacts
        NodeData::YieldExpression(d) => {
            po!(d.expression) | SubtreeFacts::SUBTREE_CONTAINS_FOR_AWAIT_OR_ASYNC_GENERATOR
        }
        // Go: ast.go:1989 (*ArrowFunction).computeSubtreeFacts
        NodeData::ArrowFunction(d) => {
            pm!(d.modifiers)
                | el!(d.type_parameters)
                | pl!(d.parameters)
                | e!(d.type_)
                | p!(d.body)
                | facts_if(
                    n.modifier_flags(ast).intersects(ModifierFlags::ASYNC),
                    SubtreeFacts::SUBTREE_CONTAINS_ANY_AWAIT,
                )
        }
        // Go: ast.go:2003 (*FunctionExpression).computeSubtreeFacts
        NodeData::FunctionExpression(d) => {
            let is_async = modifiers_have_async(ast, n, &d.modifiers);
            let is_generator = d.asterisk_token.is_some();
            pm!(d.modifiers)
                | po!(d.asterisk_token)
                | po!(d.name)
                | el!(d.type_parameters)
                | pl!(d.parameters)
                | e!(d.type_)
                | p!(d.body)
                | facts_if(
                    is_async && is_generator,
                    SubtreeFacts::SUBTREE_CONTAINS_FOR_AWAIT_OR_ASYNC_GENERATOR,
                )
                | facts_if(
                    is_async && !is_generator,
                    SubtreeFacts::SUBTREE_CONTAINS_ANY_AWAIT,
                )
        }
        // Go: ast.go:2022 (*AsExpression).computeSubtreeFacts
        NodeData::AsExpression(d) => p!(d.expression) | TS,
        // Go: ast.go:2030 (*SatisfiesExpression).computeSubtreeFacts
        NodeData::SatisfiesExpression(d) => p!(d.expression) | TS,
        // Go: ast.go:2038 (*PropertyAccessExpression).computeSubtreeFacts
        NodeData::PropertyAccessExpression(d) => {
            let name = req(ast, f, d.name);
            p!(d.expression)
                | po!(d.question_dot_token)
                | propagate_subtree_facts(ast, name)
                | facts_if(
                    !is_identifier(ast, name),
                    SubtreeFacts::SUBTREE_CONTAINS_PRIVATE_IDENTIFIER_IN_EXPRESSION,
                )
        }
        // Go: ast.go:2056 (*CallExpression).computeSubtreeFacts
        NodeData::CallExpression(d) => {
            p!(d.expression)
                | po!(d.question_dot_token)
                | el!(d.type_arguments)
                | pl!(d.arguments)
                | facts_if(
                    is_import_call(ast, n),
                    SubtreeFacts::SUBTREE_CONTAINS_DYNAMIC_IMPORT,
                )
        }
        // Go: ast.go:2068 (*NewExpression).computeSubtreeFacts
        NodeData::NewExpression(d) => p!(d.expression) | el!(d.type_arguments) | pol!(d.arguments),
        // Go: ast.go:2078 (*MetaProperty).computeSubtreeFacts
        NodeData::MetaProperty(d) => p!(d.name).without(SubtreeFacts::SUBTREE_CONTAINS_IDENTIFIER),
        // Go: ast.go:2082 (*NonNullExpression).computeSubtreeFacts
        NodeData::NonNullExpression(d) => p!(d.expression) | TS,
        // Go: ast.go:2086 (*SpreadElement).computeSubtreeFacts
        NodeData::SpreadElement(d) => {
            p!(d.expression) | SubtreeFacts::SUBTREE_CONTAINS_REST_OR_SPREAD
        }
        // Go: ast.go:2090 (*TaggedTemplateExpression).computeSubtreeFacts
        NodeData::TaggedTemplateExpression(d) => {
            p!(d.tag) | po!(d.question_dot_token) | el!(d.type_arguments) | p!(d.template)
        }
        // Go: ast.go:2107 (*SpreadAssignment).computeSubtreeFacts
        NodeData::SpreadAssignment(d) => {
            p!(d.expression)
                | SubtreeFacts::SUBTREE_CONTAINS_ES_OBJECT_REST_OR_SPREAD
                | SubtreeFacts::SUBTREE_CONTAINS_OBJECT_REST_OR_SPREAD
        }
        // Go: ast.go:2111 (*PropertyAssignment).computeSubtreeFacts
        NodeData::PropertyAssignment(d) => p!(d.name) | p!(d.initializer),
        // Go: ast.go:2117 (*ShorthandPropertyAssignment).computeSubtreeFacts
        NodeData::ShorthandPropertyAssignment(d) => {
            p!(d.name) | po!(d.object_assignment_initializer) | TS
        }
        // Go: ast.go:2124 (*AwaitExpression).computeSubtreeFacts
        NodeData::AwaitExpression(d) => {
            p!(d.expression)
                | SubtreeFacts::SUBTREE_CONTAINS_AWAIT
                | SubtreeFacts::SUBTREE_CONTAINS_ANY_AWAIT
                | SubtreeFacts::SUBTREE_CONTAINS_FOR_AWAIT_OR_ASYNC_GENERATOR
        }
        // Go: ast.go:2129 (*TypeAssertion).computeSubtreeFacts
        NodeData::TypeAssertion(d) => p!(d.expression) | TS,
        // Go: ast.go:2137 (*ExpressionWithTypeArguments).computeSubtreeFacts
        NodeData::ExpressionWithTypeArguments(d) => p!(d.expression) | el!(d.type_arguments),
        // Go: ast.go:2183 (*TemplateHead).computeSubtreeFacts
        NodeData::TemplateHead(_) => facts_if(
            n.template_flags(ast)
                .intersects(TokenFlags::CONTAINS_INVALID_ESCAPE),
            SubtreeFacts::SUBTREE_CONTAINS_INVALID_TEMPLATE_ESCAPE,
        ),
        // Go: ast.go:2190 (*TemplateMiddle).computeSubtreeFacts
        NodeData::TemplateMiddle(_) => facts_if(
            n.template_flags(ast)
                .intersects(TokenFlags::CONTAINS_INVALID_ESCAPE),
            SubtreeFacts::SUBTREE_CONTAINS_INVALID_TEMPLATE_ESCAPE,
        ),
        // Go: ast.go:2197 (*TemplateTail).computeSubtreeFacts
        NodeData::TemplateTail(_) => facts_if(
            n.template_flags(ast)
                .intersects(TokenFlags::CONTAINS_INVALID_ESCAPE),
            SubtreeFacts::SUBTREE_CONTAINS_INVALID_TEMPLATE_ESCAPE,
        ),
        // Go: ast.go:2748 (*SourceFile).computeSubtreeFacts
        NodeData::SourceFile(d) => pl!(d.statements),
        // Go: ast_generated.go computeSubtreeFacts methods
        NodeData::QualifiedName(d) => p!(d.left) | p!(d.right),
        NodeData::ComputedPropertyName(d) => p!(d.expression),
        NodeData::IfStatement(d) => p!(d.expression) | p!(d.then_statement) | po!(d.else_statement),
        NodeData::DoStatement(d) => p!(d.statement) | p!(d.expression),
        NodeData::WhileStatement(d) => p!(d.expression) | p!(d.statement),
        NodeData::ForStatement(d) => {
            po!(d.initializer) | po!(d.condition) | po!(d.incrementor) | p!(d.statement)
        }
        NodeData::WithStatement(d) => p!(d.expression) | p!(d.statement),
        NodeData::SwitchStatement(d) => p!(d.expression) | p!(d.case_block),
        NodeData::CaseBlock(d) => pl!(d.clauses),
        NodeData::CaseOrDefaultClause(d) => {
            propagate_subtree_facts(ast, case_expression(ast, n, f, d.expression))
                | pl!(d.statements)
        }
        NodeData::ThrowStatement(d) => p!(d.expression),
        // SUBMILLI INTERVENTION (O-96): the later catch clauses' facts too
        // (none in `pin` mode); Go: ast/ast_generated.go:
        // (*TryStatement).computeSubtreeFacts
        NodeData::TryStatement(d) => {
            p!(d.try_block)
                | po!(d.catch_clause)
                | pol!(d.later_catch_clauses)
                | po!(d.finally_block)
        }
        NodeData::LabeledStatement(d) => p!(d.label) | p!(d.statement),
        NodeData::ExpressionStatement(d) => p!(d.expression),
        NodeData::Block(d) => pl!(d.statements),
        NodeData::ModuleBlock(d) => pl!(d.statements),
        NodeData::ImportDeclaration(d) => {
            pm!(d.modifiers) | po!(d.import_clause) | p!(d.module_specifier) | po!(d.attributes)
        }
        NodeData::ExternalModuleReference(d) => p!(d.expression),
        NodeData::NamespaceImport(d) => p!(d.name),
        NodeData::NamedImports(d) => pl!(d.elements),
        NodeData::NamespaceExport(d) => p!(d.name),
        NodeData::NamedExports(d) => pl!(d.elements),
        NodeData::PrefixUnaryExpression(d) => p!(d.operand),
        NodeData::PostfixUnaryExpression(d) => p!(d.operand),
        NodeData::ConditionalExpression(d) => {
            p!(d.condition)
                | p!(d.question_token)
                | p!(d.when_true)
                | p!(d.colon_token)
                | p!(d.when_false)
        }
        NodeData::ElementAccessExpression(d) => {
            p!(d.expression) | po!(d.question_dot_token) | p!(d.argument_expression)
        }
        NodeData::TemplateExpression(d) => p!(d.head) | pl!(d.template_spans),
        NodeData::TemplateSpan(d) => p!(d.expression) | p!(d.literal),
        NodeData::ParenthesizedExpression(d) => p!(d.expression),
        NodeData::ArrayLiteralExpression(d) => pl!(d.elements),
        NodeData::ObjectLiteralExpression(d) => pl!(d.properties),
        NodeData::DeleteExpression(d) => p!(d.expression),
        NodeData::TypeOfExpression(d) => p!(d.expression),
        NodeData::VoidExpression(d) => p!(d.expression),
        NodeData::ImportAttribute(d) => p!(d.name) | p!(d.value),
        NodeData::ImportAttributes(d) => pl!(d.attributes),
        NodeData::PartiallyEmittedExpression(d) => p!(d.expression),
        NodeData::SyntheticReferenceExpression(d) => p!(d.expression) | p!(d.this_arg),
        // Go: ast.go:1169 (*NodeDefault).computeSubtreeFacts
        _ => NONE_FACTS,
    }
}

/// Go `node.modifiers != nil && node.modifiers.ModifierFlags&ModifierFlagsAsync != 0`
/// for the modifier list field `m` of the data of node `n`.
fn modifiers_have_async(ast: &Ast, n: Node, m: &Option<crate::astdata::ModifierList>) -> bool {
    in_place_modifier_flags(ast, n, m).intersects(ModifierFlags::ASYNC)
}

// ──────────────────────────────────────────────────────────────────────
// Access kinds
// ──────────────────────────────────────────────────────────────────────

// Go: ast.go:1193 IsWriteOnlyAccess
#[must_use]
pub fn is_write_only_access(ast: &Ast, node: Node) -> bool {
    access_kind(ast, node) == AccessKind::WRITE
}

// Go: ast.go:1197 IsWriteAccess
#[must_use]
pub fn is_write_access(ast: &Ast, node: Node) -> bool {
    access_kind(ast, node) != AccessKind::READ
}

// Go: ast.go:1201 IsWriteAccessForReference
#[must_use]
pub fn is_write_access_for_reference(ast: &Ast, node: Node) -> bool {
    let decl = get_declaration_from_name(ast, node);
    (decl.is_some() && declaration_is_write_access(ast, decl))
        || node.kind(ast) == SyntaxKind::DefaultKeyword
        || is_write_access(ast, node)
}

// Go: ast.go:1206 GetDeclarationFromName
/// The declaration that `name` names, or nil.
#[must_use]
pub fn get_declaration_from_name(ast: &Ast, name: Node) -> Node {
    if name.is_nil() || name.parent(ast).is_nil() {
        return Node::NIL;
    }
    let parent = name.parent(ast);
    match name.kind(ast) {
        SyntaxKind::StringLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral
        | SyntaxKind::NumericLiteral
        | SyntaxKind::Identifier => {
            // Go: the literal kinds check for a computed property name, then
            // fall through to the Identifier case.
            if name.kind(ast) != SyntaxKind::Identifier && is_computed_property_name(ast, parent) {
                return parent.parent(ast);
            }
            if is_declaration(ast, parent) {
                if parent.name(ast) == name {
                    return parent;
                }
                return Node::NIL;
            }
            if is_qualified_name(ast, parent) {
                let tag = parent.parent(ast);
                if is_js_doc_parameter_tag(ast, tag) && tag.name(ast) == parent {
                    return tag;
                }
                return Node::NIL;
            }
            let bin_exp = parent.parent(ast);
            if is_binary_expression(ast, bin_exp)
                && get_assignment_declaration_kind(ast, bin_exp) != JSDeclarationKind::NONE
            {
                // (binExp.left as BindableStaticNameExpression).symbol || binExp.symbol
                let left = bin_exp.left(ast);
                let left_has_symbol = left.is_some() && left.symbol(ast).is_some();
                if (left_has_symbol || bin_exp.symbol(ast).is_some())
                    && get_name_of_declaration(ast, bin_exp) == name
                {
                    return bin_exp;
                }
            }
        }
        SyntaxKind::PrivateIdentifier => {
            if is_declaration(ast, parent) && parent.name(ast) == name {
                return parent;
            }
        }
        _ => {}
    }
    Node::NIL
}

// Go: ast.go:1252 declarationIsWriteAccess
fn declaration_is_write_access(ast: &Ast, decl: Node) -> bool {
    if decl.is_nil() {
        return false;
    }
    // Consider anything in an ambient declaration to be a write access since it may be coming from JS.
    if !decl.parser_flags(ast, NodeFlags::AMBIENT).is_empty() {
        return true;
    }
    match decl.kind(ast) {
        SyntaxKind::BinaryExpression
        | SyntaxKind::BindingElement
        | SyntaxKind::ClassDeclaration
        | SyntaxKind::ClassExpression
        | SyntaxKind::DefaultKeyword
        | SyntaxKind::EnumDeclaration
        | SyntaxKind::EnumMember
        | SyntaxKind::ExportSpecifier
        | SyntaxKind::ImportClause
        | SyntaxKind::ImportEqualsDeclaration
        | SyntaxKind::ImportSpecifier
        | SyntaxKind::InterfaceDeclaration
        | SyntaxKind::JsDocCallbackTag
        | SyntaxKind::JsDocTypedefTag
        | SyntaxKind::ModuleDeclaration
        | SyntaxKind::NamespaceExportDeclaration
        | SyntaxKind::NamespaceImport
        | SyntaxKind::NamespaceExport
        | SyntaxKind::Parameter
        | SyntaxKind::ShorthandPropertyAssignment
        | SyntaxKind::TypeAliasDeclaration
        | SyntaxKind::TypeParameter => true,
        // In `({ x: y } = 0);`, `x` is not a write access.
        SyntaxKind::PropertyAssignment => {
            !is_array_literal_or_object_literal_destructuring_pattern(ast, decl.parent(ast))
        }
        // Functions are writes if they provide a value (have a body).
        SyntaxKind::FunctionDeclaration
        | SyntaxKind::FunctionExpression
        | SyntaxKind::Constructor
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor => decl.body(ast).is_some(),
        // Variables and properties are writes if they have an initializer or are in a catch clause.
        SyntaxKind::VariableDeclaration | SyntaxKind::PropertyDeclaration => {
            decl.initializer(ast).is_some() || is_catch_clause(ast, decl.parent(ast))
        }
        SyntaxKind::MethodSignature
        | SyntaxKind::PropertySignature
        | SyntaxKind::JsDocPropertyTag
        | SyntaxKind::JsDocParameterTag => false,
        // TS crashes on unexpected kinds: here that is an internal error.
        _ => {
            ast.fail("Unhandled case in declarationIsWriteAccess");
            false
        }
    }
}

// Go: ast.go:1331 IsArrayLiteralOrObjectLiteralDestructuringPattern
#[must_use]
pub fn is_array_literal_or_object_literal_destructuring_pattern(ast: &Ast, node: Node) -> bool {
    if !(is_array_literal_expression(ast, node) || is_object_literal_expression(ast, node)) {
        return false;
    }
    let parent = node.parent(ast);
    // [a, b, c] = someExpression;
    if is_binary_expression(ast, parent)
        && parent.left(ast) == node
        && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
    {
        return true;
    }
    // for ([a, b, c] of expression)
    if is_for_of_statement(ast, parent) && parent.initializer(ast) == node {
        return true;
    }
    // {x, a: {a, b, c} } = someExpression
    if is_property_assignment(ast, parent) {
        return is_array_literal_or_object_literal_destructuring_pattern(ast, parent.parent(ast));
    }
    // [x, [a, b, c] ] = someExpression
    is_array_literal_or_object_literal_destructuring_pattern(ast, parent)
}

// Go: ast.go:1355 accessKind
fn access_kind(ast: &Ast, node: Node) -> AccessKind {
    access_kind_ref(ast, NodeRef::new(ast, node))
}

/// `access_kind` of the view of a node.
// PERF: checkid1. The parent, its kind and the parents of the recursive
// steps are read through views (`NodeRef`): a parent in the same store
// costs no block lookup. Go reads struct fields. Same tests, same order.
fn access_kind_ref(ast: &Ast, node: NodeRef) -> AccessKind {
    let parent = node.parent(ast);
    if parent.is_nil() {
        return AccessKind::READ;
    }
    match parent.kind(ast) {
        SyntaxKind::ParenthesizedExpression | SyntaxKind::ArrayLiteralExpression => {
            access_kind_ref(ast, parent)
        }
        // PERF: noderead2. The operator and the left operand come from one
        // node data read of the parent (`NodeRef::data`, `frozen_data_ids`),
        // and the operator token kind is read once. Go reads the fields.
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
            let operator = match parent.data() {
                Some(NodeData::PrefixUnaryExpression(d)) => d.operator,
                Some(NodeData::PostfixUnaryExpression(d)) => d.operator,
                _ => parent.node().operator(ast),
            };
            ast.debug_ensure(
                || operator == parent.node().operator(ast),
                "NodeRef operator of a parent",
            );
            if operator == SyntaxKind::PlusPlusToken || operator == SyntaxKind::MinusMinusToken {
                AccessKind::READ_WRITE
            } else {
                AccessKind::READ
            }
        }
        SyntaxKind::BinaryExpression => {
            let (left, operator_token) = match frozen_data_ids(ast, parent.node()) {
                Some((NodeData::BinaryExpression(d), ids)) => {
                    (ids.node(d.left), ids.node(d.operator_token))
                }
                _ => (parent.node().left(ast), parent.node().operator_token(ast)),
            };
            if left == node.node() {
                let operator = operator_token.kind(ast);
                if is_assignment_operator(operator) {
                    if operator == SyntaxKind::EqualsToken {
                        return AccessKind::WRITE;
                    }
                    return AccessKind::READ_WRITE;
                }
            }
            AccessKind::READ
        }
        SyntaxKind::PropertyAccessExpression => {
            if parent.name(ast) != node.node() {
                return AccessKind::READ;
            }
            access_kind_ref(ast, parent)
        }
        SyntaxKind::PropertyAssignment => {
            let parent_access = access_kind_ref(ast, parent.parent(ast));
            // In `({ x: varname }) = { x: 1 }`, the left `x` is a read, the right `x` is a write.
            if node.node() == parent.name(ast) {
                return reverse_access_kind(parent_access);
            }
            parent_access
        }
        SyntaxKind::ShorthandPropertyAssignment => {
            // Assume it's the local variable being accessed, since we don't check public properties for --noUnusedLocals.
            if node.node() == parent.node().object_assignment_initializer(ast) {
                return AccessKind::READ;
            }
            access_kind_ref(ast, parent.parent(ast))
        }
        SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement => {
            if node.node() == parent.initializer(ast) {
                AccessKind::WRITE
            } else {
                AccessKind::READ
            }
        }
        _ => AccessKind::READ,
    }
}

// Go: ast.go:1416 reverseAccessKind
// PORT: Go panics on a value that is none of the three; every `AccessKind`
// is one of its constants, so any other value keeps itself here.
fn reverse_access_kind(a: AccessKind) -> AccessKind {
    if a == AccessKind::READ {
        AccessKind::WRITE
    } else if a == AccessKind::WRITE {
        AccessKind::READ
    } else {
        a
    }
}

// Go: ast.go:1440 IsDeclarationNode
/// Go `node.DeclarationData() != nil`: the node types that embed
/// `DeclarationBase`.
#[must_use]
pub fn is_declaration_node(ast: &Ast, node: Node) -> bool {
    with_data!(ast, node, |d| is_declaration_data(d))
}

/// `is_declaration_node` on the view of a node (`NodeRef`): a published
/// store node reads its data with no second block lookup.
#[inline]
#[must_use]
pub fn is_declaration_node_ref(ast: &Ast, node: NodeRef) -> bool {
    match node.data() {
        Some(d) => is_declaration_data(d),
        None => is_declaration_node(ast, node.node()),
    }
}

/// `is_declaration_node` on the data of the node.
fn is_declaration_data(d: NodeData<'_>) -> bool {
    matches!(
        d,
        NodeData::ArrowFunction(_)
            | NodeData::BinaryExpression(_)
            | NodeData::BindingElement(_)
            | NodeData::CallExpression(_)
            | NodeData::CallSignatureDeclaration(_)
            | NodeData::ClassDeclaration(_)
            | NodeData::ClassExpression(_)
            | NodeData::ClassStaticBlockDeclaration(_)
            | NodeData::ConstructSignatureDeclaration(_)
            | NodeData::ConstructorDeclaration(_)
            | NodeData::ConstructorTypeNode(_)
            | NodeData::EnumDeclaration(_)
            | NodeData::EnumMember(_)
            | NodeData::ExportAssignment(_)
            | NodeData::ExportDeclaration(_)
            | NodeData::ExportSpecifier(_)
            | NodeData::FunctionDeclaration(_)
            | NodeData::FunctionExpression(_)
            | NodeData::FunctionTypeNode(_)
            | NodeData::GetAccessorDeclaration(_)
            | NodeData::ImportClause(_)
            | NodeData::ImportDeclaration(_)
            | NodeData::ImportEqualsDeclaration(_)
            | NodeData::ImportSpecifier(_)
            | NodeData::IndexSignatureDeclaration(_)
            | NodeData::InterfaceDeclaration(_)
            | NodeData::JsDocSignature(_)
            | NodeData::JsDocTypeLiteral(_)
            | NodeData::MappedTypeNode(_)
            | NodeData::MethodDeclaration(_)
            | NodeData::MethodSignatureDeclaration(_)
            | NodeData::MissingDeclaration(_)
            | NodeData::ModuleDeclaration(_)
            | NodeData::NamedTupleMember(_)
            | NodeData::NamespaceExport(_)
            | NodeData::NamespaceExportDeclaration(_)
            | NodeData::NamespaceImport(_)
            | NodeData::NoSubstitutionTemplateLiteral(_)
            | NodeData::NotEmittedTypeElement(_)
            | NodeData::ObjectLiteralExpression(_)
            | NodeData::ParameterDeclaration(_)
            | NodeData::PropertyAssignment(_)
            | NodeData::PropertyDeclaration(_)
            | NodeData::PropertySignatureDeclaration(_)
            | NodeData::SemicolonClassElement(_)
            | NodeData::SetAccessorDeclaration(_)
            | NodeData::ShorthandPropertyAssignment(_)
            | NodeData::SourceFile(_)
            | NodeData::SpreadAssignment(_)
            | NodeData::TypeAliasDeclaration(_)
            | NodeData::TypeLiteralNode(_)
            | NodeData::TypeParameterDeclaration(_)
            | NodeData::VariableDeclaration(_)
    )
}

// Go: ast.go:1457 IsLocalsContainer
/// Go `node.LocalsContainerData() != nil`: the node types that embed
/// `LocalsContainerBase`.
// PORT: the variant list is `locals_container_variants!`, shared with the
// kind test of `Node::locals`.
#[must_use]
pub fn is_locals_container(ast: &Ast, node: Node) -> bool {
    with_data!(ast, node, |d| locals_container_variants!(
        data_is_variant! { d, }
    ))
}

impl Node {
    // Go: ast.go:1488 JSDoc
    /// The JSDoc nodes of this node. Pass `Node::NIL` for `file` to walk up
    /// to the source file.
    // PORT: Go resolves a lazy cache miss with the parser hook
    // `parseJSDocForNode`. A file that is not published yet runs it through
    // `resolve_file_store_js_doc`; a published file runs it through
    // `program::resolve_lazy_js_doc`, with the inputs of the file itself.
    // PERF: U4 (CH7). `HAS_JS_DOC` is a parser bit (`Node::parser_flags`).
    #[must_use]
    pub fn js_doc(self, ast: &Ast, file: Node) -> NodeSlice<'_> {
        if self.parser_flags(ast, NodeFlags::HAS_JS_DOC).is_empty() {
            return NodeSlice::nil_in(ast);
        }
        let file = if file.is_nil() {
            get_source_file_of_node(ast, self)
        } else {
            file
        };
        if file.is_nil() {
            return NodeSlice::nil_in(ast);
        }
        // Go: a factory SourceFile (`NewSourceFile`, also after `copyFrom`)
        // has `hasLazyJSDoc` false and a nil `jsdocCache`, so the result is
        // nil. `source_file_info` would read the parsed file with the same
        // path, whose cache and lazy flag Go does not copy.
        if is_synthetic_node(file) {
            return NodeSlice::nil_in(ast);
        }
        // PORT: during the parse (Go `collectExternalModuleReferences`) or
        // after a parse outside a program (Go `parser.ParseSourceFile`, as
        // the astnav tests do) the store file is not in a program; its cache
        // and lazy JSDoc inputs are in the store.
        if is_file_store_before_program(ast, file.file_index()) {
            return resolve_file_store_js_doc(ast, file.file_index(), self)
                .unwrap_or_else(|| NodeSlice::nil_in(ast));
        }
        let info = source_file_info(ast, file);
        match cached_js_doc(ast, info, self) {
            Some(jsdocs) => jsdocs,
            None if info.has_lazy_js_doc => crate::ast::resolve_lazy_js_doc(ast, file, info, self),
            None => NodeSlice::nil_in(ast),
        }
    }

    // Go: ast.go:1506 EagerJSDoc
    /// JSDoc nodes that are already parsed and cached. It never parses.
    // PORT: Go reads `jsdocCache`, which also holds the entries that a lazy
    // parse (`resolveJSDoc`) added. The port keeps those in the caches of the
    // `Ast` (`program::cached_lazy_js_doc`), so a miss in the parse cache of a
    // lazy file reads them. Without that read, `checkSourceElement` missed
    // a `{@link}` that the comment prefilter does not see (a form feed
    // after `@link`) when an earlier `@deprecated` lookup parsed the
    // comment, and the import that the link names was reported unused.
    #[must_use]
    pub fn eager_js_doc(self, ast: &Ast, file: Node) -> NodeSlice<'_> {
        if self.parser_flags(ast, NodeFlags::HAS_JS_DOC).is_empty() {
            return NodeSlice::nil_in(ast);
        }
        let file = if file.is_nil() {
            get_source_file_of_node(ast, self)
        } else {
            file
        };
        if file.is_nil() {
            return NodeSlice::nil_in(ast);
        }
        // Go: a factory SourceFile has a nil `jsdocCache` (see `js_doc`).
        if is_synthetic_node(file) {
            return NodeSlice::nil_in(ast);
        }
        if is_file_store_before_program(ast, file.file_index()) {
            return file_store_js_doc(ast, file.file_index(), self)
                .unwrap_or_else(|| NodeSlice::nil_in(ast));
        }
        let info = source_file_info(ast, file);
        match cached_js_doc(ast, info, self) {
            Some(jsdocs) => jsdocs,
            None if info.has_lazy_js_doc => {
                crate::ast::cached_lazy_js_doc(ast, self).unwrap_or_else(|| NodeSlice::nil_in(ast))
            }
            None => NodeSlice::nil_in(ast),
        }
    }
}

/// The JSDoc cache entry of `host` in the info `info` of a published file, or
/// `None` on a miss.
fn cached_js_doc<'a>(
    ast: &'a Ast,
    info: &'a crate::ast::SourceFileInfo,
    host: Node,
) -> Option<NodeSlice<'a>> {
    info.jsdoc_cache
        .get(&host)
        .map(|jsdocs| NodeSlice::from_nodes(ast, jsdocs))
}

// Go: ast.go:1829 IsAnyExportAssignment
#[must_use]
pub fn is_any_export_assignment(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::ExportAssignment
}

impl Node {
    // Go: ast.go:2142 (*ImportAttributesNode).GetResolutionModeOverride
    /// The `resolution-mode` from an import attributes node, and whether
    /// one was given. The node can be nil.
    // PORT: Go `grammarErrorOnNode` is a nil-able func; `None` is Go nil.
    #[must_use]
    pub fn get_resolution_mode_override(
        self,
        ast: &Ast,
        grammar_error_on_node: Option<
            &mut dyn FnMut(Node, &'static crate::diagnostics::Message, Vec<String>) -> bool,
        >,
    ) -> (ResolutionMode, bool) {
        if self.is_nil() {
            return (RESOLUTION_MODE_NONE, false);
        }
        let Some(attributes) = list_of!(ast, self, |d| match d {
            NodeData::ImportAttributes(d) => Some(sel_field!(req, d.attributes)),
            _ => None,
        }) else {
            // Go's `AsImportAttributes` type assertion fails.
            ast.fail("AsImportAttributes called on another kind");
            return (RESOLUTION_MODE_NONE, false);
        };
        let attributes = attributes.nodes(ast);
        let attribute = attributes
            .iter()
            .find(|attribute| attribute.name(ast).text(ast) == "resolution-mode");
        let Some(elem) = attribute else {
            return (RESOLUTION_MODE_NONE, false);
        };
        let value = elem.value(ast);
        if !is_string_literal_like(ast, value) {
            return (RESOLUTION_MODE_NONE, false);
        }
        if value.text(ast) != "import" && value.text(ast) != "require" {
            if let Some(grammar_error_on_node) = grammar_error_on_node {
                grammar_error_on_node(
                    value,
                    diag::X_resolution_mode_should_be_either_require_or_import,
                    Vec::new(),
                );
            }
            return (RESOLUTION_MODE_NONE, false);
        }
        if value.text(ast) == "import" {
            (RESOLUTION_MODE_ESM, true)
        } else {
            (RESOLUTION_MODE_COMMON_JS, true)
        }
    }
}

// ──────────────────────────────────────────────────────────────────────
// SourceFile methods. `file` is a SourceFile node.
// ──────────────────────────────────────────────────────────────────────

// PORT: Go keeps the lazily computed fields on the `SourceFile`; `FileCaches`
// holds them here, by the SourceFile node.

// Go: ast.go:2465 (*SourceFile).Text
/// The text of a SourceFile node.
#[must_use]
pub fn source_file_text(ast: &Ast, file: Node) -> FileText {
    if is_synthetic_node(file) {
        return synthetic_source_file_text(ast, file);
    }
    file_store_text(ast, file.file_index())
}

// Go: ast.go:2601 (*SourceFile).HasIdentifier
// PORT: Go `identifiersOnce` is a cache of the `Ast` for a parsed file. A
// factory SourceFile collects its set on each call: a freed synthetic node can
// leave its handle to a later node.
#[must_use]
pub fn source_file_has_identifier(ast: &Ast, file: Node, name: &str) -> bool {
    if is_synthetic_node(file) {
        return collect_identifiers_for_source_file(ast, file).contains(name);
    }
    cached_of_file(&ast.caches.identifier_sets, file, || {
        collect_identifiers_for_source_file(ast, file)
    })
    .contains(name)
}

// Go: ast.go:2608 collectIdentifiersForSourceFile
// PORT: Go's walk recurses into each child; here a work stack (a set does
// not depend on the order). The set hashes its source-text keys with the
// program's keys (I-016).
fn collect_identifiers_for_source_file(
    ast: &Ast,
    source_file: Node,
) -> submilli_tsc_core::hashing::KeyedHashSet<String> {
    let mut identifiers =
        submilli_tsc_core::hashing::KeyedHashSet::with_hasher(ast.names.keys().clone());
    let mut pending = vec![source_file];
    while let Some(node) = pending.pop() {
        match node.kind(ast) {
            SyntaxKind::Identifier
            | SyntaxKind::PrivateIdentifier
            | SyntaxKind::StringLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral => {
                identifiers.insert(node.text(ast).to_string());
            }
            _ => {}
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    identifiers
}

// Go: ast.go:2628 (*SourceFile).FileName
#[must_use]
pub fn source_file_file_name(ast: &Ast, file: Node) -> &str {
    ast.names.text(&source_file_name(ast, file))
}

/// `source_file_file_name` as the `Name`.
#[must_use]
pub fn source_file_name(ast: &Ast, file: Node) -> Name {
    if is_synthetic_node(file) {
        return synthetic_source_file_file_name(ast, file);
    }
    file_store_name(ast, file.file_index())
}

// Go: ast.go:2636 (*SourceFile).Imports
#[must_use]
pub fn source_file_imports(ast: &Ast, file: Node) -> NodeSlice<'_> {
    NodeSlice::from_nodes(ast, &source_file_info(ast, file).imports)
}

// Go: ast.go:2640 (*SourceFile).Diagnostics
// PORT: a file that is not published yet (a parse outside a program, as the
// format tests make) has no `LoadedFile`; it reads its store.
#[must_use]
pub fn source_file_diagnostics(ast: &Ast, file: Node) -> Rc<[Diagnostic]> {
    if !is_synthetic_node(file) && is_file_store_before_program(ast, file.file_index()) {
        return file_store_diagnostics(ast, file.file_index());
    }
    Rc::clone(&published_loaded_file(ast, file).info.diagnostics)
}

// Go: ast.go:2699 (*SourceFile).BindDiagnostics
// PORT: panics before the file is bound. Go returns nil there.
#[must_use]
pub fn source_file_bind_diagnostics(ast: &Ast, file: Node) -> &[Diagnostic] {
    &file_bind_data(ast, file).bind_diagnostics
}

// Go: ast.go:2761 (*SourceFile).ECMALineMap
#[must_use]
pub fn source_file_ecma_line_map(ast: &Ast, file: Node) -> Rc<[i32]> {
    crate::scanner_util::get_ecma_line_starts(ast, file)
}

/// `source_file_get_name_table`, and the like: the entry of `file` in `cache`,
/// which `compute` makes at the first read.
fn cached_of_file<T>(cache: &NodeCache<Rc<T>>, file: Node, compute: impl FnOnce() -> T) -> Rc<T> {
    if let Some(value) = cache.get(file) {
        return value;
    }
    let value = Rc::new(compute());
    cache.insert(file, Rc::clone(&value));
    value
}

// Go: ast.go:2779 (*SourceFile).GetNameTable
/// All names in the file mapped to their position. A name that appears
/// more than once maps to -1.
#[must_use]
pub fn source_file_get_name_table(ast: &Ast, file: Node) -> Rc<FxHashMap<String, i32>> {
    cached_of_file(&ast.caches.name_tables, file, || {
        compute_name_table(ast, file)
    })
}

/// Go `(*SourceFile).GetNameTable` without the cache.
// PORT: Go's walk recurses into each child; the depth of a tree follows its
// text (`a.b.c...` chains), so here a work stack keeps Go's preorder.
fn compute_name_table(ast: &Ast, file: Node) -> FxHashMap<String, i32> {
    let mut name_table = FxHashMap::default();
    let mut pending: Vec<Node> = Vec::new();
    file.for_each_child(ast, |child| {
        pending.push(child);
        false
    });
    reverse_tail(&mut pending, 0);
    while let Some(node) = pending.pop() {
        if is_identifier(ast, node) && !is_tag_name(ast, node) && !node.text(ast).is_empty()
            || is_string_or_numeric_literal_like(ast, node) && literal_is_name(ast, node)
            || is_private_identifier(ast, node)
        {
            let text = node.text(ast);
            if let Some(pos) = name_table.get_mut(text) {
                *pos = -1;
            } else {
                name_table.insert(text.to_string(), node.pos(ast));
            }
        }
        // The children of `node`, then those of its JSDoc, in Go's order.
        let start = pending.len();
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
        for jsdoc in node.js_doc(ast, file) {
            jsdoc.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        reverse_tail(&mut pending, start);
    }
    name_table
}

/// Reverses the entries of `nodes` from `start` on: a work stack that pops
/// them in the order they were pushed in.
fn reverse_tail(nodes: &mut [Node], start: usize) {
    if let Some(tail) = nodes.get_mut(start..) {
        tail.reverse();
    }
}

// Go: ast.go:2810 (*SourceFile).IsBound
#[must_use]
pub fn source_file_is_bound(ast: &Ast, file: Node) -> bool {
    crate::ast::loaded_file(ast, file.file_index())
        .file_bind
        .get()
        .is_some()
}

// Go: ast.go:2815 (*SourceFile).GetPositionMap
#[must_use]
pub fn source_file_get_position_map(ast: &Ast, file: Node) -> Rc<PositionMap> {
    cached_of_file(&ast.caches.position_maps, file, || {
        compute_source_file_position_map(ast, file)
    })
}

/// Go `(*SourceFile).GetPositionMap` without the cache.
fn compute_source_file_position_map(ast: &Ast, file: Node) -> PositionMap {
    compute_position_map(&source_file_text(ast, file))
}

// Go: ast.go:2895 (*SourceFile).GetDeclarationMap
#[must_use]
pub fn source_file_get_declaration_map(ast: &Ast, file: Node) -> Rc<FxHashMap<String, Vec<Node>>> {
    cached_of_file(&ast.caches.declaration_maps, file, || {
        compute_declaration_map(ast, file)
    })
}

// Go: ast.go:2904 (*SourceFile).computeDeclarationMap
// PORT: Go's `visit` recurses into the children of most nodes, so its depth
// follows the text (`a.b.c...` chains). Here a work stack keeps Go's order:
// `Visit` does what Go does on entering a node and pushes the rest of its
// work, `Add` is Go's `addDeclaration` after the visits before it.
fn compute_declaration_map(ast: &Ast, file: Node) -> FxHashMap<String, Vec<Node>> {
    /// One step of the walk.
    enum Step {
        Visit(Node),
        Add(Node),
    }
    fn add_declaration(ast: &Ast, result: &mut FxHashMap<String, Vec<Node>>, declaration: Node) {
        let name = get_declaration_name(ast, declaration);
        if !name.is_empty() {
            result.entry(name).or_default().push(declaration);
        }
    }
    /// Pushes `steps` so that they pop in their order.
    fn push_in_order(pending: &mut Vec<Step>, steps: impl IntoIterator<Item = Step>) {
        let start = pending.len();
        pending.extend(steps);
        if let Some(tail) = pending.get_mut(start..) {
            tail.reverse();
        }
    }
    /// The children of `node`, as visits in Go `ForEachChild` order.
    fn visit_children(ast: &Ast, pending: &mut Vec<Step>, node: Node) {
        let mut children = Vec::new();
        node.for_each_child(ast, |child| {
            children.push(Step::Visit(child));
            false
        });
        push_in_order(pending, children);
    }
    /// Go `visit` on entering `node`.
    fn visit(
        ast: &Ast,
        result: &mut FxHashMap<String, Vec<Node>>,
        pending: &mut Vec<Step>,
        node: Node,
    ) {
        match node.kind(ast) {
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature => {
                let declaration_name = get_declaration_name(ast, node);
                if !declaration_name.is_empty() {
                    let declarations = result.entry(declaration_name).or_default();
                    let last_declaration = declarations.last().copied().unwrap_or(Node::NIL);
                    // Check whether this declaration belongs to an "overload group".
                    if last_declaration.is_some()
                        && node.parent(ast) == last_declaration.parent(ast)
                        && node.symbol(ast) == last_declaration.symbol(ast)
                    {
                        // Overwrite the last declaration if it was an overload and this one is an implementation.
                        if node.body(ast).is_some()
                            && last_declaration.body(ast).is_nil()
                            && let Some(last) = declarations.last_mut()
                        {
                            *last = node;
                        }
                    } else {
                        declarations.push(node);
                    }
                }
                visit_children(ast, pending, node);
            }
            SyntaxKind::ClassDeclaration
            | SyntaxKind::ClassExpression
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::ImportEqualsDeclaration
            | SyntaxKind::ImportClause
            | SyntaxKind::NamespaceImport
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::TypeLiteral => {
                add_declaration(ast, result, node);
                visit_children(ast, pending, node);
            }
            SyntaxKind::ImportSpecifier | SyntaxKind::ExportSpecifier => {
                if node.property_name(ast).is_some() {
                    add_declaration(ast, result, node);
                }
            }
            SyntaxKind::Parameter
            | SyntaxKind::VariableDeclaration
            | SyntaxKind::BindingElement => {
                // Only consider parameter properties.
                if node.kind(ast) == SyntaxKind::Parameter
                    && !has_syntactic_modifier(
                        ast,
                        node,
                        ModifierFlags::PARAMETER_PROPERTY_MODIFIER,
                    )
                {
                    return;
                }
                let name = node.name(ast);
                if name.is_some() {
                    if is_binding_pattern(ast, name) {
                        visit_children(ast, pending, name);
                    } else {
                        let initializer = node.initializer(ast);
                        let visit_initializer =
                            initializer.is_some().then_some(Step::Visit(initializer));
                        push_in_order(
                            pending,
                            visit_initializer.into_iter().chain([Step::Add(node)]),
                        );
                    }
                }
            }
            SyntaxKind::EnumMember
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature => {
                add_declaration(ast, result, node);
            }
            SyntaxKind::ExportDeclaration => {
                // Handle named exports case e.g.:
                //    export {a, b as B} from "mod";
                let export_clause = node.export_clause(ast);
                if export_clause.is_some() {
                    if is_named_exports(ast, export_clause) {
                        let elements = export_clause.elements(ast).iter().map(Step::Visit);
                        push_in_order(pending, elements.collect::<Vec<_>>());
                    } else {
                        pending.push(Step::Visit(export_clause.name(ast)));
                    }
                }
            }
            SyntaxKind::ImportDeclaration => {
                let import_clause = node.import_clause(ast);
                if import_clause.is_some() {
                    // Handle default import case e.g.:
                    //    import d from "mod";
                    if import_clause.name(ast).is_some() {
                        add_declaration(ast, result, import_clause.name(ast));
                    }
                    // Handle named bindings in imports e.g.:
                    //    import * as NS from "mod";
                    //    import {a, b as B} from "mod";
                    let named_bindings = import_clause.named_bindings(ast);
                    if named_bindings.is_some() {
                        if named_bindings.kind(ast) == SyntaxKind::NamespaceImport {
                            add_declaration(ast, result, named_bindings);
                        } else {
                            let elements = named_bindings.elements(ast).iter().map(Step::Visit);
                            push_in_order(pending, elements.collect::<Vec<_>>());
                        }
                    }
                }
            }
            SyntaxKind::BinaryExpression => {
                let kind = get_assignment_declaration_kind(ast, node);
                if kind == JSDeclarationKind::PROPERTY {
                    add_declaration(ast, result, node);
                }
                visit_children(ast, pending, node);
            }
            _ => visit_children(ast, pending, node),
        }
    }
    let mut result = FxHashMap::default();
    let mut pending = Vec::new();
    visit_children(ast, &mut pending, file);
    while let Some(step) = pending.pop() {
        match step {
            Step::Visit(node) => visit(ast, &mut result, &mut pending, node),
            Step::Add(node) => add_declaration(ast, &mut result, node),
        }
    }
    result
}

// Go: ast.go:3014 GetDeclarationName
/// The plain text name of a declaration, or "" when it has none.
#[must_use]
pub fn get_declaration_name(ast: &Ast, declaration: Node) -> String {
    let name = get_non_assigned_name_of_declaration(ast, declaration);
    if name.is_some() {
        if is_computed_property_name(ast, name) {
            if is_string_or_numeric_literal_like(ast, name.expression(ast)) {
                return name.expression(ast).text(ast).to_string();
            }
            if is_property_access_expression(ast, name.expression(ast)) {
                return name.expression(ast).name(ast).text(ast).to_string();
            }
        } else if is_property_name(ast, name) {
            return name.text(ast).to_string();
        }
    }
    String::new()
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
    // A factory SourceFile reads the parsed file at its path; with no such
    // file the lookup gives none, and its info is the empty info of no file
    // with an internal error latched, not the info of file 0 (I-011).
    #[test]
    fn a_factory_source_file_with_no_file_reads_no_file() {
        let ast = &Ast::for_tests();
        crate::ast::file_info::publish_parse(ast, "/other.ts", "let other;");
        let f = NodeFactory::new(ast);
        let statements = f.new_node_list(&[]);
        let end = f.new_token(SyntaxKind::EndOfFile);
        let file = f.new_source_file("/file.ts", "/file.ts", "", statements, end);
        assert_eq!(published_source_file(ast, file), None);
        assert!(ast.budget().failure().is_none());
        assert_eq!(source_file_info(ast, file).file_name, "");
        assert_eq!(
            crate::ast::store::take_failures(ast)
                .first()
                .map(String::as_str),
            Some("a factory SourceFile whose path names no file")
        );
    }

    use super::*;
    use crate::astdata::BoxedData;

    // A slice over nodes that the `Ast` keeps (`NodeSlice::from_nodes`), and
    // the empty JSDoc of a node without one, latch a read past their end, as
    // Go's index panics.
    #[test]
    fn a_read_past_a_node_slice_latches() {
        let ast = &Ast::for_tests();
        let file = crate::ast::file_info::publish_parse(ast, "/imports.ts", "import 'a';");
        let imports = source_file_imports(ast, file);
        assert_eq!(imports.len(), 1);
        assert!(take_failures(ast).is_empty());
        assert!(imports.get(1).is_nil());
        assert_eq!(
            take_failures(ast),
            ["index 1 out of range for a slice of 1"]
        );
        let statement = file.statements(ast).get(0);
        assert!(statement.js_doc(ast, file).get(0).is_nil());
        assert_eq!(
            take_failures(ast),
            ["index 0 out of range for a slice of 0"]
        );
    }

    // `store_node_children` skips the data matches for an identifier: its
    // shortcut is what the data gives (the base's `debug_assert_eq!` there).
    #[test]
    fn identifier_children_need_no_data() {
        use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
        let ast = &Ast::for_tests();
        let opts = SourceFileParseOptions {
            file_name: "/ids.ts".to_string(),
            ..Default::default()
        };
        let text = "let a = b.c; function f<T>(x: T) { return x; } class C { m() {} }";
        let root = parse_source_file(ast, &opts, text, ScriptKind::TS).root;
        let mut stack = vec![root];
        let mut identifiers = 0;
        while let Some(n) = stack.pop() {
            if n.kind(ast) == SyntaxKind::Identifier {
                identifiers += 1;
                let from_data = with_ast_data(ast, n, store_node_children_from_data);
                assert!(from_data == SlotChildren::NO_FIELDS, "{}", n.text(ast));
                assert!(
                    with_ast_data(ast, n, |d| store_node_children(SyntaxKind::Identifier, d))
                        == from_data
                );
            }
            n.for_each_child(ast, |c| {
                stack.push(c);
                false
            });
        }
        assert!(identifiers >= 8, "{identifiers}");
        assert!(take_failures(ast).is_empty());
    }

    // `Node::text` builds the text of a JSDoc text node once per `Ast`: a handle
    // of another program is another key.
    #[test]
    fn joined_text_is_kept_per_ast() {
        let (first, second) = (Ast::for_tests(), Ast::for_tests());
        let n = Node(1);
        assert_eq!(joined_text(&first, n, || "one".to_string()), "one");
        assert_eq!(joined_text(&second, n, || "two".to_string()), "two");
        assert_eq!(joined_text(&first, n, || panic!("kept")), "one");
    }

    /// Go `(*Node)(nil).SubtreeFacts()` dereferences nil. The data read of
    /// nil latches that internal error (`read_data_miss`) before any facts
    /// cache read, in a debug build as in a release build, and the facts are
    /// none.
    #[test]
    fn subtree_facts_of_nil_is_a_nil_dereference() {
        let ast = &Ast::for_tests();
        assert_eq!(Node::NIL.subtree_facts(ast), SubtreeFacts::NONE);
        assert_eq!(
            crate::ast::store::take_failures(ast)
                .first()
                .map(String::as_str),
            Some("nil node dereference")
        );
    }

    /// Go caches `SubtreeFacts()` only in nodes of a `CompositeBase` type
    /// (`ast.go:1602`). Tokens, identifiers, literals and type syntax compute
    /// their facts on each call (`ast.go:1234`), with the same values.
    #[test]
    fn subtree_facts_are_cached_only_for_composite_kinds() {
        let ast = &Ast::for_tests();
        use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
        fn collect(ast: &Ast, n: Node, out: &mut Vec<Node>) {
            out.push(n);
            n.for_each_child(ast, |c| {
                collect(ast, c, out);
                false
            });
        }
        let text = "@dec class C { m(@p a: number = 1) { return a ?? this.b?.c; } }\n\
            let x: string[] = [1, 2].map(y => `${y}`), z = !(-x.length);\n";
        let opts = SourceFileParseOptions {
            file_name: "/facts.ts".to_string(),
            ..Default::default()
        };
        let root = parse_source_file(ast, &opts, text, ScriptKind::TS).root;
        let mut nodes = Vec::new();
        collect(ast, root, &mut nodes);
        let (mut cached, mut computed) = (0, 0);
        for &n in &nodes {
            let facts = n.subtree_facts(ast);
            assert_eq!(n.subtree_facts(ast), facts, "{:?}", n.kind(ast));
            if with_data!(ast, n, |d| is_composite_data(ast, n, d)) {
                assert_eq!(
                    cached_subtree_facts(ast, n),
                    Some(facts),
                    "{:?}",
                    n.kind(ast)
                );
                cached += 1;
            } else {
                assert_eq!(cached_subtree_facts(ast, n), None, "{:?}", n.kind(ast));
                computed += 1;
            }
        }
        assert!(cached > 10 && computed > 10, "{cached} {computed}");
    }

    /// perfP1 item 1 (perfscan2), in a release build: the child chain of
    /// each published node that has one (R2-5 links, which
    /// `for_each_child_dyn` walks) is the walk of its node data, in Go
    /// `ForEachChild` order. A debug build checks this at each walk; the
    /// protected tests run release builds, so this test checks a sample.
    #[test]
    fn child_chains_are_the_data_walk() {
        const SOURCE: &str = "@dec export abstract class C<T extends object = {}> extends B implements I {\n\
            ;  #p?: T; static { debugger; } constructor(private a: number) { super(); }\n\
            get g(): this { return this; } set g(v) {} [k: string]: any; m?<U>(...r: U[]): void;\n\
            }\n\
            interface I { (x: number): string; new (): I; readonly [P in keyof T]-?: T[P] }\n\
            type M<T> = { [P in keyof T as `k${string & P}`]+?: T[P] extends infer U ? U : never };\n\
            enum E { A = 1 << 2, B }\n\
            namespace N.M { export import Q = N.Q; }\n\
            import d, { a as b, type c } from 'm';\n\
            label: for (const [a, , ...b] of x) { if (a) continue label; else break; }\n\
            switch (x) { case 1: throw new Error(); default: }\n\
            try { using r = f(); } catch ({ e = 1 }) { } finally { }\n\
            async function* g() { yield* await x!; return void delete o[1]?.[2]; }\n\
            const o = { a, b: 1, ...c, ['d']: 2, m() {}, get x() { return 1; } } satisfies O as const;\n\
            let t = tag<string>`a${1}b${2}c` + /re/g.source + 1n + (x, y++) - ~!x + (-x) ** 2;\n\
            /** @param a text */ function h(this: Window, a: unknown): asserts a is string {}\n";
        let ast = &Ast::for_tests();
        let root = crate::ast::publish_parse(ast, "/a.ts", SOURCE);
        // (nodes, nodes with a known chain, those with children).
        let mut counts = (0, 0, 0);
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            counts.0 += 1;
            let by_data: Vec<Node> = children_by_data(ast, n).collect();
            if let Some(chain) = frozen_store_node(ast, n).and_then(|f| f.children()) {
                assert_eq!(chain.collect::<Vec<_>>(), by_data, "{:?}", n.kind(ast));
                counts.1 += 1;
                counts.2 += usize::from(!by_data.is_empty());
            }
            stack.extend(by_data);
        }
        assert!(counts.1 > 250 && counts.2 > 100, "{counts:?}");
    }

    /// noderef1 W1: `has_no_child_fields` holds for exactly the kinds of the
    /// variants of the last arm of `walk_children`, and that arm visits no
    /// field. In parsed code, a node has a child field exactly when its kind
    /// is not one of them.
    #[test]
    fn no_child_kinds_are_the_kinds_of_the_leaf_arm() {
        let ast = &Ast::for_tests();
        use crate::astdata as a;
        use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
        let (s, f) = (String::new, a::TokenFlags(0));
        let leaves = [
            BoxedData::Token(Box::new(a::TokenData)),
            BoxedData::Identifier(Box::new(a::IdentifierData { text: s() })),
            BoxedData::PrivateIdentifier(Box::new(a::PrivateIdentifierData { text: s() })),
            BoxedData::KeywordExpression(Box::new(a::KeywordExpressionData)),
            BoxedData::KeywordTypeNode(Box::new(a::KeywordTypeNodeData)),
            BoxedData::NumericLiteral(Box::new(a::NumericLiteralData {
                text: s(),
                token_flags: f,
            })),
            BoxedData::BigIntLiteral(Box::new(a::BigIntLiteralData {
                text: s(),
                token_flags: f,
            })),
            BoxedData::StringLiteral(Box::new(a::StringLiteralData {
                text: s(),
                token_flags: f,
            })),
            BoxedData::RegularExpressionLiteral(Box::new(a::RegularExpressionLiteralData {
                text: s(),
                token_flags: f,
            })),
            BoxedData::NoSubstitutionTemplateLiteral(Box::new(
                a::NoSubstitutionTemplateLiteralData {
                    raw_text: s(),
                    template_flags: f,
                    text: s(),
                    token_flags: f,
                },
            )),
            BoxedData::TemplateHead(Box::new(a::TemplateHeadData {
                raw_text: s(),
                template_flags: f,
                text: s(),
                token_flags: f,
            })),
            BoxedData::TemplateMiddle(Box::new(a::TemplateMiddleData {
                raw_text: s(),
                template_flags: f,
                text: s(),
                token_flags: f,
            })),
            BoxedData::TemplateTail(Box::new(a::TemplateTailData {
                raw_text: s(),
                template_flags: f,
                text: s(),
                token_flags: f,
            })),
            BoxedData::ThisTypeNode(Box::new(a::ThisTypeNodeData)),
            BoxedData::OmittedExpression(Box::new(a::OmittedExpressionData)),
            BoxedData::SemicolonClassElement(Box::new(a::SemicolonClassElementData)),
            BoxedData::EmptyStatement(Box::new(a::EmptyStatementData)),
            BoxedData::DebuggerStatement(Box::new(a::DebuggerStatementData)),
            BoxedData::JsDocAllType(Box::new(a::JsDocAllTypeData)),
            BoxedData::JsDocText(Box::new(a::JsDocTextData { text: Vec::new() })),
            BoxedData::NotEmittedStatement(Box::new(a::NotEmittedStatementData)),
            BoxedData::NotEmittedTypeElement(Box::new(a::NotEmittedTypeElementData)),
        ];
        // `n` is the node of `d`: a list field reads the lists of its file.
        let fields = |kind: SyntaxKind, n: Node, d: NodeData<'_>| {
            let mut fields = 0;
            for_each_child_field(ast, kind, n, d, |_| fields += 1);
            fields
        };
        // The leaves are in no file, so a child that a wrong arm visits
        // reads no store: a parallel test may free file 0 or file 1, and a
        // debug build checks that the file of a node is not freed
        // (`file_block`).
        let no_file = Node(((crate::ast::store::FILE_ID_LIMIT as u64) << 32) | 1);
        for d in &leaves {
            assert_eq!(
                fields(SyntaxKind::Unknown, no_file, d.view()),
                0,
                "{}",
                d.view().schema_name()
            );
        }
        for k in 0..u16::try_from(SyntaxKind::COUNT).unwrap() {
            let kind = SyntaxKind::try_from(k).unwrap();
            let leaf = leaves.iter().any(|d| d.view().matches_syntax_kind(kind));
            assert_eq!(has_no_child_fields(kind), leaf, "{kind:?}");
        }

        fn collect(ast: &Ast, n: Node, out: &mut Vec<Node>) {
            out.push(n);
            n.for_each_child(ast, |c| {
                collect(ast, c, out);
                false
            });
        }
        let text = "@dec export abstract class C<T extends object = {}> extends B implements I {\n\
            ;  #p?: T; static { debugger; } constructor(private a: number) { super(); }\n\
            get g(): this { return this; } set g(v) {} [k: string]: any; m?<U>(...r: U[]): void;\n\
            }\n\
            interface I { (x: number): string; new (): I; readonly [P in keyof T]-?: T[P] }\n\
            type M<T> = { [P in keyof T as `k${string & P}`]+?: T[P] extends infer U ? U : never };\n\
            type F = typeof import('m', { with: { a: 'b' } }).x | (new () => unknown) & [a: 1, b?: 2, ...c: 3[]];\n\
            enum E { A = 1 << 2, B }\n\
            declare module 'm' { export = x; }\n\
            namespace N.M { export import Q = N.Q; }\n\
            import d, { a as b, type c } from 'm' with { type: 'json' };\n\
            import * as ns from 'm';\n\
            export { a as default } from 'm';\n\
            export * as e from 'm';\n\
            label: for (const [a, , ...b] of x) { if (a) continue label; else break; }\n\
            for (let i = 0; i < 1; i++) for (const k in o) while (k) do { ; } while (0);\n\
            switch (x) { case 1: throw new Error(); default: }\n\
            try { using r = f(); } catch ({ e = 1 }) { } finally { }\n\
            async function* g() { yield* await x!; return void delete o[1]?.[2]; }\n\
            const o = { a, b: 1, ...c, ['d']: 2, m() {}, get x() { return 1; } } satisfies O as const;\n\
            let t = tag<string>`a${1}b${2}c` + /re/g.source + 1n + (x, y++) - ~!x + (-x) ** 2;\n\
            let f2 = function () { return <T,>(a: T): a is T => true; };\n\
            x ??= y ||= z &&= import.meta.url ? new.target : null;\n\
            declare function h(this: Window, x: unknown): asserts x is string;\n\
            declare const u: unique symbol;\n";
        let opts = SourceFileParseOptions {
            file_name: "/leaves.ts".to_string(),
            ..Default::default()
        };
        let root = parse_source_file(ast, &opts, text, ScriptKind::TS).root;
        let mut nodes = Vec::new();
        collect(ast, root, &mut nodes);
        let (mut leaves_seen, mut inner_seen) = (0, 0);
        for &n in &nodes {
            let kind = n.kind(ast);
            let leaf = with_ast_data(ast, n, |d| fields(kind, n, d)) == 0;
            assert_eq!(has_no_child_fields(kind), leaf, "{kind:?}");
            if leaf {
                leaves_seen += 1;
            } else {
                inner_seen += 1;
            }
        }
        assert!(
            leaves_seen > 50 && inner_seen > 100,
            "{leaves_seen} {inner_seen}"
        );
    }
}
