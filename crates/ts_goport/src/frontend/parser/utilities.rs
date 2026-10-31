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

// ── parser/utilities.go ────────────────────────────────────────────────

/// Go `node.Kind` and `node.Flags` of a node of this parse, with one store
/// read. The parser's own nodes are in the active store of this thread
/// (`active_store_header`), where `Node::kind` and `Node::flags` read the
/// same header twice. Any other node takes those two reads.
// PERF: parsefast2. Go reads two fields; each read is a store access here.
#[inline]
pub(crate) fn parsed_kind_and_flags(ast: &Ast, node: Node) -> (SyntaxKind, NodeFlags) {
    match crate::ast::active_store_header(ast, node) {
        Some(header) => {
            debug_assert_eq!(
                (header.kind, header.flags),
                (node.kind(ast), node.flags(ast))
            );
            (header.kind, header.flags)
        }
        None => (node.kind(ast), node.flags(ast)),
    }
}

// Go: parser/utilities.go:20 tokenIsIdentifierOrKeyword
// PORT: the same function from Go checker/utilities.go is already public in
// `checker/utilities_p1.rs` (`token_is_identifier_or_keyword`) with the same
// body. A second public copy would make the prelude glob ambiguous, so the
// parser uses that. Go `tokenIsIdentifierOrKeywordOrGreaterThan`
// (parser/utilities.go:24) only served JSX parsing (deleted, R-11).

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
        let comment_len = comment.end() - comment_start;
        !(comment.end() > node.end(ast)
            || comment_len < 4
            || bytes[(comment_start + 1) as usize] != b'*'
            || bytes[(comment_start + 2) as usize] != b'*'
            || bytes[(comment_start + 3) as usize] == b'/')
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
    let bytes = text.as_bytes();
    bytes.len() >= 4 && bytes[1] == b'*' && bytes[2] == b'*' && bytes[3] != b'/'
}

// ── ast/parseoptions.go ────────────────────────────────────────────────

/// Go `ast.SourceFileParseOptions`.
// Go: ast/parseoptions.go:8 SourceFileParseOptions
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceFileParseOptions {
    pub file_name: String,
    pub path: Path,
    pub external_module_indicator_options: ExternalModuleIndicatorOptions,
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

thread_local! {
    /// Set when `get_external_module_indicator` reads its options. A
    /// detached parse reports it (`parse_source_file_detached`).
    static MODULE_INDICATOR_OPTIONS_READ: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn reset_module_indicator_options_read() {
    MODULE_INDICATOR_OPTIONS_READ.with(|read| read.set(false));
}

pub(crate) fn module_indicator_options_read() -> bool {
    MODULE_INDICATOR_OPTIONS_READ.with(std::cell::Cell::get)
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

    MODULE_INDICATOR_OPTIONS_READ.with(|read| read.set(true));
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
fn find_child_node(ast: &Ast, root: Node, check: fn(&Ast, Node) -> bool) -> Node {
    fn visit(ast: &Ast, node: Node, check: fn(&Ast, Node) -> bool, result: &mut Node) -> bool {
        if check(ast, node) {
            *result = node;
            return true;
        }
        node.for_each_child(ast, |child| visit(ast, child, check, result))
    }
    let mut result = Node::NIL;
    visit(ast, root, check, &mut result);
    result
}
