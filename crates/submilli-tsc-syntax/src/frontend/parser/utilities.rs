//! Port of typescript-go `internal/parser/utilities.go`,
//! `internal/parser/types.go` and `internal/ast/parseoptions.go`.
//!
//! PORT: Go `parser.ParseFlags` (types.go) is already ported as
//! `crate::flags::ParseFlags` with the Go values, so types.go adds nothing
//! here.
//!
//! PORT: parseoptions.go is in package `ast`. The plan gives it to this unit
//! without a file, so it is here, next to the parser code that uses it.

use crate::frontend::prelude::*;
use crate::frontend::scanner::state::text_index;

// ── parser/utilities.go ────────────────────────────────────────────────

/// Go `node.Kind` and `node.Flags` of a node of this parse, with one store
/// read. The parser's own nodes are in an unpublished store
/// (`unpublished_store_header`), where `Node::kind` and `Node::flags` read the
/// same header twice. Any other node takes those two reads.
// PERF: parsefast2. Go reads two fields; each read is a store access here.
#[inline]
pub(crate) fn parsed_kind_and_flags(ast: &Ast, node: Node) -> (SyntaxKind, NodeFlags) {
    match crate::ast::unpublished_store_header(ast, node) {
        // The header of the node's own slot: the test
        // `parsed_kind_and_flags_reads_the_node` checks it on every node of
        // a parse.
        Some(header) => (header.kind, header.flags),
        None => (node.kind(ast), node.flags(ast)),
    }
}

// Go: parser/utilities.go:20 tokenIsIdentifierOrKeyword
// PORT: the checker has its own copy (Go checker/utilities.go:48,
// `checker/utilities/syntax.rs`), which the parser used while both were one
// crate. This one is `pub(crate)`, so the preludes above see only the
// checker's. Go `tokenIsIdentifierOrKeywordOrGreaterThan`
// (parser/utilities.go:24) only served JSX parsing (deleted, R-11).
pub(crate) fn token_is_identifier_or_keyword(token: SyntaxKind) -> bool {
    (token as u16) >= (SyntaxKind::Identifier as u16)
}

// Go: parser/utilities.go:28 GetJSDocCommentRanges
// PORT: Go appends to the `commentRanges` slice and filters it in place
// (`slices.DeleteFunc`). Here the vector is taken by value and returned.
pub fn get_js_doc_comment_ranges(
    ast: &Ast,
    f: &NodeFactory,
    mut comment_ranges: Vec<CommentRange>,
    node: Node,
    text: &str,
) -> Vec<CommentRange> {
    match node.kind(ast) {
        SyntaxKind::Parameter
        | SyntaxKind::TypeParameter
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::ParenthesizedExpression
        | SyntaxKind::VariableDeclaration
        | SyntaxKind::ExportSpecifier => {
            comment_ranges.extend(get_trailing_comment_ranges(f, text, node.pos(ast)));
            comment_ranges.extend(get_leading_comment_ranges(f, text, node.pos(ast)));
        }
        _ => {
            comment_ranges.extend(get_leading_comment_ranges(f, text, node.pos(ast)));
        }
    }
    // Keep if the comment starts with '/**' but not if it is '/**/'
    let bytes = text.as_bytes();
    comment_ranges.retain(|comment| {
        let comment_start = comment.pos();
        let comment_len = comment.end().saturating_sub(comment_start);
        // A comment of at least 4 bytes in the text.
        let byte = |offset: i32| {
            bytes
                .get(text_index(comment_start.saturating_add(offset)))
                .copied()
        };
        !(comment.end() > node.end(ast)
            || comment_len < 4
            || byte(1) != Some(b'*')
            || byte(2) != Some(b'*')
            || byte(3) == Some(b'/'))
    });
    comment_ranges
}

// Go: parser/utilities.go:50 isKeywordOrPunctuation
pub fn is_keyword_or_punctuation(token: SyntaxKind) -> bool {
    is_keyword_kind(token) || is_punctuation_kind(token)
}

// Go: parser/utilities.go:54 isJSDocLikeText
// PORT: `pub(super)`, because `printer/utilities.rs` has a crate-visible
// `is_js_doc_like_text` (the Go printer function of the same name, with other
// parameters). Parser files call this one as `super::utilities::is_js_doc_like_text`.
pub(super) fn is_js_doc_like_text(text: &str) -> bool {
    matches!(text.as_bytes(), [_, b'*', b'*', fourth, ..] if *fourth != b'/')
}

// ── ast/parseoptions.go ────────────────────────────────────────────────

/// Go `ast.SourceFileParseOptions`.
// Go: ast/parseoptions.go:8 SourceFileParseOptions
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceFileParseOptions {
    pub file_name: String,
    pub path: Path,
    pub external_module_indicator_options: ExternalModuleIndicatorOptions,
    /// SUBMILLI INTERVENTION (O-96): new, the grammar the file is parsed
    /// in, the pin's unless the program is checked in `submilli` mode;
    /// Go: ast/parseoptions.go:SourceFileParseOptions
    pub grammar: Grammar,
}

/// The grammar a file is parsed in (`AGENTS.md`, "Two modes"): the pin's
/// TypeScript, or Submilli's, which differs from it by the syntax rows of
/// `docs/divergences.md` alone: a `try` takes several catch clauses (row
/// `typed-multi-catch`, the operator's O-96). Submilli's extension of the
/// syntax; the pin has no such option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Grammar {
    /// The pin's TypeScript.
    #[default]
    Pin,
    /// `submilli` mode's.
    Submilli,
}

/// Go `ast.ExternalModuleIndicatorOptions`.
// Go: ast/parseoptions.go:14 ExternalModuleIndicatorOptions
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExternalModuleIndicatorOptions {
    pub force: bool,
}

// Go: ast/parseoptions.go:19 GetExternalModuleIndicatorOptions
pub fn get_external_module_indicator_options(
    file_name: &str,
    options: &CompilerOptions,
    metadata: &SourceFileMetaData,
) -> ExternalModuleIndicatorOptions {
    if is_declaration_file_name(file_name) {
        return ExternalModuleIndicatorOptions::default();
    }

    match options.get_emit_module_detection_kind() {
        // All non-declaration files are modules, declaration files still do the usual isFileProbablyExternalModule
        ModuleDetectionKind::FORCE => ExternalModuleIndicatorOptions { force: true },
        // Files are modules if they have imports, exports, or import.meta
        ModuleDetectionKind::LEGACY => ExternalModuleIndicatorOptions::default(),
        // The presence of import or export statments (or import.meta) implies module-ness
        ModuleDetectionKind::AUTO => ExternalModuleIndicatorOptions {
            force: is_file_forced_to_be_module_by_format(file_name, metadata),
        },
        _ => ExternalModuleIndicatorOptions::default(),
    }
}

// Go: ast/parseoptions.go:44 isFileForcedToBeModuleByFormatExtensions
const IS_FILE_FORCED_TO_BE_MODULE_BY_FORMAT_EXTENSIONS: [&str; 4] =
    [EXTENSION_CJS, EXTENSION_CTS, EXTENSION_MJS, EXTENSION_MTS];

// Go: ast/parseoptions.go:46 isFileForcedToBeModuleByFormat
fn is_file_forced_to_be_module_by_format(file_name: &str, metadata: &SourceFileMetaData) -> bool {
    // Excludes declaration files - they still require an explicit `export {}` or the like
    // for back compat purposes. The only non-declaration files _not_ forced to be a module are `.js` files
    // that aren't esm-mode (meaning not in a `type: module` scope).
    get_implied_node_format_for_emit_worker(file_name, metadata) == ModuleKind::ES_NEXT
        || file_extension_is_one_of(file_name, &IS_FILE_FORCED_TO_BE_MODULE_BY_FORMAT_EXTENSIONS)
}

// Go: ast/parseoptions.go:56 SetExternalModuleIndicator
// PORT: Go takes `*ast.SourceFile`. The SourceFile fields live in
// `ParsedSourceFile` (plan contract 6).
pub fn set_external_module_indicator(
    ast: &Ast,
    file: &mut ParsedSourceFile,
    opts: ExternalModuleIndicatorOptions,
) {
    file.external_module_indicator = get_external_module_indicator(ast, file, opts);
}

// Go: ast/parseoptions.go:60 getExternalModuleIndicator
fn get_external_module_indicator(
    ast: &Ast,
    file: &ParsedSourceFile,
    opts: ExternalModuleIndicatorOptions,
) -> Node {
    if file.script_kind == ScriptKind::JSON {
        return Node::NIL;
    }

    let node = is_file_probably_external_module(ast, file.root);
    if node.is_some() {
        return node;
    }

    if file.is_declaration_file {
        return Node::NIL;
    }

    if opts.force {
        return file.root;
    }

    Node::NIL
}

// Go: ast/parseoptions.go:86 isFileProbablyExternalModule
// PORT: takes the SourceFile node.
fn is_file_probably_external_module(ast: &Ast, source_file: Node) -> Node {
    for statement in source_file.statements(ast).iter() {
        if is_an_external_module_indicator_node(ast, statement) {
            return statement;
        }
    }
    get_import_meta_if_necessary(ast, source_file)
}

// Go: ast/parseoptions.go:95 isAnExternalModuleIndicatorNode
fn is_an_external_module_indicator_node(ast: &Ast, node: Node) -> bool {
    has_syntactic_modifier(ast, node, ModifierFlags::EXPORT)
        || is_import_equals_declaration(ast, node)
            && is_external_module_reference(ast, node.module_reference(ast))
        || is_import_declaration(ast, node)
        || is_export_assignment(ast, node)
        || is_export_declaration(ast, node)
}

// Go: ast/parseoptions.go:101 getImportMetaIfNecessary
fn get_import_meta_if_necessary(ast: &Ast, source_file: Node) -> Node {
    if source_file
        .flags(ast)
        .intersects(NodeFlags::POSSIBLY_CONTAINS_IMPORT_META)
    {
        return find_child_node(ast, source_file, is_import_meta);
    }
    Node::NIL
}

// Go: ast/parseoptions.go:108 findChildNode
// PORT: Go visits the tree recursively with `ForEachChild`. A tree is as
// deep as the longest chain of the source (`a + a + ...`, `a.b.c...`), which
// the parser builds in loops, so its depth is not bounded by the parser's
// nesting (D-070). This visits the same nodes in the same preorder with a
// stack of pending nodes, the first match ending the walk.
fn find_child_node(ast: &Ast, root: Node, check: fn(&Ast, Node) -> bool) -> Node {
    let mut pending = vec![root];
    let mut children = Vec::new();
    while let Some(node) = pending.pop() {
        if check(ast, node) {
            return node;
        }
        children.clear();
        node.for_each_child(ast, |child| {
            children.push(child);
            false
        });
        pending.extend(children.iter().rev());
    }
    Node::NIL
}
