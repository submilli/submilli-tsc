//! `Parser`, its state, `parse_source_file`, mark and rewind, context flags,
//! and errors. Parser methods read and write the `Parser` fields directly.

use crate::frontend::prelude::*;
// PORT: explicit imports. `scanner_util` (in the prelude) still has the old
// `Scanner` and `new_scanner`. An explicit import wins over the glob.
use crate::frontend::scanner::{
    ErrorCallback, Scanner, ScannerState, TEXT_TO_KEYWORD, new_scanner,
};
use std::cell::{Cell, OnceCell};
use submilli_tsc_core::budget::{Bound, Counter};
use submilli_tsc_core::failure::{FileId, InternalError, Span};

// Go: parser.go:19 ParsingContext
/// Go `ParsingContext`. The value is the bit index in `ParsingContexts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ParsingContext {
    SourceElements,           // Elements in source file
    BlockStatements,          // Statements in block
    SwitchClauses,            // Clauses in switch statement
    SwitchClauseStatements,   // Statements in switch clause
    TypeMembers,              // Members in interface or type literal
    ClassMembers,             // Members in class declaration
    EnumMembers,              // Members in enum declaration
    HeritageClauseElement,    // Elements in a heritage clause
    VariableDeclarations,     // Variable declarations in variable statement
    ObjectBindingElements,    // Binding elements in object binding list
    ArrayBindingElements,     // Binding elements in array binding list
    ArgumentExpressions,      // Expressions in argument list
    ObjectLiteralMembers,     // Members in object literal
    ArrayLiteralMembers,      // Members in array literal
    Parameters,               // Parameters in parameter list
    JsDocParameters,          // JSDoc parameters in parameter list of JSDoc function type
    RestProperties,           // Property names in a rest type list
    TypeParameters,           // Type parameters in type parameter list
    TypeArguments,            // Type arguments in type argument list
    TupleElementTypes,        // Element types in tuple element type list
    HeritageClauses,          // Heritage clauses for a class or interface declaration.
    ImportOrExportSpecifiers, // Named import clause's import specifier list
    ImportAttributes,         // Import attributes
    JsDocComment,             // Parsing via JSDocParser
}
// PORT: Go's `PCCount` is `ParsingContext::ALL.len()`, so no match needs a
// case for it.

impl ParsingContext {
    /// Go `range PCCount`: every context before `Count`, in order.
    // PORT: a Rust enum cannot be iterated as a Go int range.
    pub const ALL: [ParsingContext; 24] = [
        ParsingContext::SourceElements,
        ParsingContext::BlockStatements,
        ParsingContext::SwitchClauses,
        ParsingContext::SwitchClauseStatements,
        ParsingContext::TypeMembers,
        ParsingContext::ClassMembers,
        ParsingContext::EnumMembers,
        ParsingContext::HeritageClauseElement,
        ParsingContext::VariableDeclarations,
        ParsingContext::ObjectBindingElements,
        ParsingContext::ArrayBindingElements,
        ParsingContext::ArgumentExpressions,
        ParsingContext::ObjectLiteralMembers,
        ParsingContext::ArrayLiteralMembers,
        ParsingContext::Parameters,
        ParsingContext::JsDocParameters,
        ParsingContext::RestProperties,
        ParsingContext::TypeParameters,
        ParsingContext::TypeArguments,
        ParsingContext::TupleElementTypes,
        ParsingContext::HeritageClauses,
        ParsingContext::ImportOrExportSpecifiers,
        ParsingContext::ImportAttributes,
        ParsingContext::JsDocComment,
    ];
}

/// Whether `context` is the last one. The match is exhaustive, so a new
/// context does not compile until it is placed here, and then in
/// `ParsingContext::ALL`, which `parsing_contexts_are_in_order` checks.
const fn is_last_parsing_context(context: ParsingContext) -> bool {
    match context {
        ParsingContext::JsDocComment => true,
        ParsingContext::SourceElements
        | ParsingContext::BlockStatements
        | ParsingContext::SwitchClauses
        | ParsingContext::SwitchClauseStatements
        | ParsingContext::TypeMembers
        | ParsingContext::ClassMembers
        | ParsingContext::EnumMembers
        | ParsingContext::HeritageClauseElement
        | ParsingContext::VariableDeclarations
        | ParsingContext::ObjectBindingElements
        | ParsingContext::ArrayBindingElements
        | ParsingContext::ArgumentExpressions
        | ParsingContext::ObjectLiteralMembers
        | ParsingContext::ArrayLiteralMembers
        | ParsingContext::Parameters
        | ParsingContext::JsDocParameters
        | ParsingContext::RestProperties
        | ParsingContext::TypeParameters
        | ParsingContext::TypeArguments
        | ParsingContext::TupleElementTypes
        | ParsingContext::HeritageClauses
        | ParsingContext::ImportOrExportSpecifiers
        | ParsingContext::ImportAttributes => false,
    }
}

/// Whether `ParsingContext::ALL` lists the contexts by value from 0, the
/// last one last: no context is missing before the last or listed twice.
const fn parsing_contexts_are_in_order() -> bool {
    let mut contexts = ParsingContext::ALL.as_slice();
    let mut index: usize = 0;
    while let [context, rest @ ..] = contexts {
        if *context as usize != index || is_last_parsing_context(*context) != rest.is_empty() {
            return false;
        }
        index = index.wrapping_add(1);
        contexts = rest;
    }
    true
}

#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(parsing_contexts_are_in_order());

// Go: parser.go:51 ParsingContexts
pub type ParsingContexts = i32;

// Go: parser.go:53 JSDocInfo
#[derive(Clone, Debug)]
pub struct JsDocInfo {
    pub parent: Node,
    pub js_docs: Vec<Node>,
}

// Go: parser.go:58 jsdocScannerInfo
pub type JsdocScannerInfo = u8;

pub const JSDOC_SCANNER_INFO_HAS_JS_DOC: JsdocScannerInfo = 1 << 0;
pub const JSDOC_SCANNER_INFO_HAS_DEPRECATED: JsdocScannerInfo = 1 << 1;
pub const JSDOC_SCANNER_INFO_HAS_SEE_OR_LINK: JsdocScannerInfo = 1 << 2;

/// Go `p.diagnostics` and `p.hasParseError`.
// PORT: Go `p.scanError` is a method value that writes the parser fields.
// Here the scanner error callback and the parser share these two fields
// through an `Rc` (plan contract 5), so the diagnostics keep the Go order
// and the "same position" check. The vector is in a `Cell`: each method
// takes it out, changes it and puts it back, and calls nothing in between,
// so no use can meet another (the `RefCell` this replaces could panic on a
// borrow).
#[derive(Default)]
pub struct ParseDiagnostics {
    diagnostics: Cell<Vec<Diagnostic>>,
    has_parse_error: Cell<bool>,
}

impl ParseDiagnostics {
    /// `change` applied to the diagnostics. `change` is one of this
    /// type's own operations, none of which reaches this value again.
    fn with<R>(&self, change: impl FnOnce(&mut Vec<Diagnostic>) -> R) -> R {
        let mut diagnostics = self.diagnostics.take();
        let result = change(&mut diagnostics);
        self.diagnostics.set(diagnostics);
        result
    }

    // Go: parser.go:330 parseErrorAtRange
    /// Returns the index of the new diagnostic, or `None` when Go returns nil.
    // PORT: Go returns the `*ast.Diagnostic`. Rust diagnostics are owned
    // values, so the index in `diagnostics` is returned.
    pub fn parse_error_at_range(
        &self,
        loc: TextRange,
        message: &'static crate::diagnostics::Message,
        args: Vec<String>,
    ) -> Option<usize> {
        // Don't report another error if it would just be at the same location as the last error
        let result = self.with(|diagnostics| {
            if diagnostics.last().is_none_or(|last| last.pos != loc.pos()) {
                let index = diagnostics.len();
                diagnostics.push(new_diagnostic(Node::NIL, loc, message, args));
                Some(index)
            } else {
                None
            }
        });
        self.has_parse_error.set(true);
        result
    }

    /// Go `len(p.diagnostics)`.
    #[must_use]
    pub fn len(&self) -> usize {
        self.with(|diagnostics| diagnostics.len())
    }

    /// Go `append(p.diagnostics, diagnostic)`.
    pub fn push(&self, diagnostic: Diagnostic) {
        self.with(|diagnostics| diagnostics.push(diagnostic));
    }

    /// Go `append(p.diagnostics, slice...)`.
    pub fn extend_from_slice(&self, slice: &[Diagnostic]) {
        self.with(|diagnostics| diagnostics.extend_from_slice(slice));
    }

    /// Go `p.diagnostics = p.diagnostics[:len]`.
    pub fn truncate(&self, len: usize) {
        self.with(|diagnostics| diagnostics.truncate(len));
    }

    /// The diagnostics, leaving none.
    #[must_use]
    pub fn take(&self) -> Vec<Diagnostic> {
        self.diagnostics.take()
    }

    /// A copy of the diagnostics.
    #[must_use]
    pub fn to_vec(&self) -> Vec<Diagnostic> {
        self.with(|diagnostics| diagnostics.clone())
    }

    /// The code of the last diagnostic, if there is one.
    #[must_use]
    pub fn last_code(&self) -> Option<i32> {
        self.with(|diagnostics| diagnostics.last().map(|last| last.code))
    }

    /// Go `diagnostic.AddRelatedInfo(related)` on the diagnostic at
    /// `index`. Go holds a pointer to the diagnostic: when a rewind has
    /// dropped it since, the info goes to a diagnostic that is no longer
    /// reported, so a missing index changes nothing here either.
    pub fn add_related_info(&self, index: usize, related: Diagnostic) {
        self.with(|diagnostics| {
            if let Some(diagnostic) = diagnostics.get_mut(index) {
                diagnostic.add_related_info(Some(related));
            }
        });
    }

    /// `add_related_info` on the last diagnostic, if there is one.
    pub fn add_related_info_to_last(&self, related: Diagnostic) {
        self.with(|diagnostics| {
            if let Some(diagnostic) = diagnostics.last_mut() {
                diagnostic.add_related_info(Some(related));
            }
        });
    }

    /// Go `p.hasParseError`.
    #[must_use]
    pub fn has_parse_error(&self) -> bool {
        self.has_parse_error.get()
    }

    /// Go `p.hasParseError = value`.
    pub fn set_has_parse_error(&self, value: bool) {
        self.has_parse_error.set(value);
    }
}

// Go: parser.go:66 Parser
// PORT: Go `nodeSliceArena` and `stringSliceArena` are allocation arenas.
// Rust vectors own their data, so they are not ported. `hasParseError` is in
// `ParseDiagnostics` (see there). Go `setParentFromContext` is a closure
// field; `override_parent_in_immediate_children` uses `current_parent`
// directly. `store` is the node store of the file (Go has no store).
pub struct Parser<'a> {
    pub(crate) ast: &'a Ast,
    pub scanner: Scanner<'a>,
    pub factory: NodeFactory<'a>,

    pub opts: SourceFileParseOptions,
    /// The text of the parsed file. The parse borrows it (textleak1).
    pub source_text: &'a str,

    pub script_kind: ScriptKind,
    pub diagnostics: Rc<ParseDiagnostics>,

    pub token: SyntaxKind,
    pub source_flags: NodeFlags,
    pub context_flags: NodeFlags,
    pub parsing_contexts: ParsingContexts,
    pub statement_has_await_identifier: bool,
    pub has_deprecated_tag: bool,

    // PORT: Go `int` is 64 bits. The JSDoc reparse of one file can make more
    // than 2^31 identifiers, so this is `i64`, not the usual `i32`.
    pub identifier_count: i64,
    pub not_parenthesized_arrow: FxHashSet<i32>,
    pub jsdoc_infos: Vec<JsDocInfo>,
    pub possible_await_spans: Vec<i32>,
    pub jsdoc_comments_space: Vec<std::borrow::Cow<'a, str>>,
    pub jsdoc_comment_ranges_space: Vec<CommentRange>,
    pub jsdoc_tag_comments_space: Vec<std::borrow::Cow<'a, str>>,
    pub jsdoc_tag_comments_parts_space: Vec<Node>,

    pub current_parent: Node,

    pub store: usize,

    /// The owner of a JSDoc text whose cut splits a char, given by the
    /// caller of the parse (see `parse_js_doc_comment`).
    pub jsdoc_cut_text: &'a OnceCell<String>,
    /// When the cut of the JSDoc text in parse splits a char: the position
    /// after the first kept byte in the cut text, else `i32::MAX`. A node,
    /// list or diagnostic that ends there or later may need a map to the
    /// file (`jsdoc_tail_pos`).
    pub jsdoc_tail_first: i32,
    /// Not in Go (jsdocmem1): the speculative JSDoc tag parses of this
    /// parse whose result was discarded (`speculate_js_doc_tag`), by the
    /// parser state where each one started.
    pub jsdoc_discards: FxHashMap<super::jsdoc::JsDocDiscardKey, super::jsdoc::JsDocDiscard>,
    /// Not in Go: the guarded recursion levels the parse is in
    /// (`Parser::nested`, `Bound::ParserNesting`, D-070).
    pub(crate) nesting: u32,
    /// Not in Go: the file whose text this parse reads, where a limit is
    /// located (`current_token_span`): the new store of a whole parse, the
    /// node's file of a lazy JSDoc parse.
    pub(crate) file: Option<usize>,
}

// Go: parser.go:104 newParser
// PORT: Go keeps parsers in a `sync.Pool` (`getParser`/`putParser`). A new
// parser is made for each parse here.
#[must_use]
pub fn new_parser<'a>(ast: &'a Ast, jsdoc_cut_text: &'a OnceCell<String>) -> Parser<'a> {
    let mut res = Parser {
        ast,
        scanner: new_scanner(&ast.names),
        factory: NodeFactory::new(ast),
        opts: SourceFileParseOptions::default(),
        source_text: "",
        script_kind: ScriptKind::default(),
        diagnostics: Rc::new(ParseDiagnostics::default()),
        token: SyntaxKind::Unknown,
        source_flags: NodeFlags::NONE,
        context_flags: NodeFlags::NONE,
        parsing_contexts: 0,
        statement_has_await_identifier: false,
        has_deprecated_tag: false,
        identifier_count: 0,
        not_parenthesized_arrow: FxHashSet::default(),
        jsdoc_infos: Vec::new(),
        possible_await_spans: Vec::new(),
        jsdoc_comments_space: Vec::new(),
        jsdoc_comment_ranges_space: Vec::new(),
        jsdoc_tag_comments_space: Vec::new(),
        jsdoc_tag_comments_parts_space: Vec::new(),
        current_parent: Node::NIL,
        store: 0,
        jsdoc_cut_text,
        jsdoc_tail_first: i32::MAX,
        jsdoc_discards: FxHashMap::default(),
        nesting: 0,
        file: None,
    };
    res.initialize_closures();
    res
}

// Go: parser.go:110 viableKeywordSuggestions
/// Go `viableKeywordSuggestions`: the keywords longer than two bytes.
// PORT: Go calls `scanner.GetViableKeywordSuggestions()` (scanner.go:2288),
// which ranges over the `textToKeyword` map. Go map order is random. Here the
// order is the keyword table order.
pub fn viable_keyword_suggestions() -> impl Iterator<Item = &'static str> {
    TEXT_TO_KEYWORD
        .iter()
        .map(|&(text, _)| text)
        .filter(|text| text.len() > 2)
}

// Go: parser.go:116 isMissingNodeList
// PORT: Go marks a missing list by its shared `missingListNodes` backing
// array. Rust lists do not share backing arrays, so `create_missing_list`
// marks the list with the astdata `has_trailing_comma` bit on an empty list.
// The store never sets that bit (Go computes the trailing comma from the
// list ends) and an empty list cannot have a trailing comma.
#[must_use]
pub fn is_missing_node_list(ast: &Ast, list: NodeList) -> bool {
    !list.is_nil() && list.nodes(ast).is_empty() && list.stored_trailing_comma(ast)
}

// Go: parser.go:135 ParseSourceFile
// PORT: Go `NewSourceFile` makes a heap node. Here the parse makes a node
// store for the file first and freezes it at the end. The store keeps the
// file name interned. The store and the result keep the text (`FileText`),
// and the parser borrows it while it runs.
#[must_use]
pub fn parse_source_file(
    ast: &Ast,
    opts: &SourceFileParseOptions,
    source_text: impl Into<FileText>,
    script_kind: ScriptKind,
) -> ParsedSourceFile {
    let source_text: FileText = source_text.into();
    // (A library's declarations are not the program's text.)
    if !crate::frontend::tspath::is_declaration_file_name(opts.file_name.as_str()) {
        ast.budget().grow_by(source_text.len());
    }
    let jsdoc_cut_text = OnceCell::new();
    let mut p = new_parser(ast, &jsdoc_cut_text);
    p.initialize_state(opts, &source_text, script_kind);
    // Past the last file id the store is not made and an internal error is
    // latched: the parse writes into no store, and each write latches too.
    p.store = new_file_store(ast, opts.file_name.as_str(), source_text.clone())
        .unwrap_or(crate::ast::NO_STORE_FILE);
    p.file = Some(p.store);
    p.skip_unit_marker_scans();
    let mut result = p.parse_into_store();
    result.set_parse_of(ast);
    result
}

/// The steps of work that the scan of a token costs (`checker::work`'s are the
/// reads of a node).
const STEPS_PER_TOKEN: u64 = 32;
/// Those of a node that is made and linked to its children.
const STEPS_PER_NODE: u64 = 64;
/// The bytes that a parsed node takes in its store, with its lists and its
/// share of the tables.
const BYTES_PER_NODE: u64 = 192;

impl<'a> Parser<'a> {
    /// The part of Go `ParseSourceFile` after `initializeState`, for the
    /// store in `self.store`. Freezes the store at the end.
    fn parse_into_store(&mut self) -> ParsedSourceFile {
        self.factory = NodeFactory::for_file(self.ast, self.store);
        self.next_token();
        let result = if self.script_kind == ScriptKind::JSON {
            self.parse_json_text()
        } else {
            self.parse_source_file_worker()
        };
        freeze_file_store(self.ast, self.store);
        result
    }

    // Go: parser.go:146 initializeClosures
    // PORT: Go sets the `setParentFromContext` closure field. Rust closures
    // cannot borrow the parser that owns them, so
    // `override_parent_in_immediate_children` reads `current_parent` directly.
    pub fn initialize_closures(&mut self) {}

    // Go: parser.go:157 parseJSONText
    pub fn parse_json_text(&mut self) -> ParsedSourceFile {
        let pos = self.node_pos();
        let statements;
        let eof;

        if self.token == SyntaxKind::EndOfFile {
            let end = self.node_pos();
            statements = self.new_node_list(TextRange::new(pos, end), &[]);
            eof = self.parse_token_node();
        } else {
            // PORT: Go keeps `any` (one expression or a slice). A vector holds
            // both cases here; one element is the Go single expression.
            let mut expressions: Vec<Node> = Vec::new();

            while self.token != SyntaxKind::EndOfFile {
                let expression = match { self.token } {
                    SyntaxKind::OpenBracketToken => self.parse_array_literal_expression(),
                    SyntaxKind::TrueKeyword
                    | SyntaxKind::FalseKeyword
                    | SyntaxKind::NullKeyword => self.parse_token_node(),
                    SyntaxKind::MinusToken => {
                        if self.look_ahead(|p: &mut Parser<'a>| {
                            p.next_token() == SyntaxKind::NumericLiteral
                                && p.next_token() != SyntaxKind::ColonToken
                        }) {
                            self.parse_prefix_unary_expression()
                        } else {
                            self.parse_object_literal_expression()
                        }
                    }
                    SyntaxKind::NumericLiteral | SyntaxKind::StringLiteral
                        if self.look_ahead(|p: &mut Parser<'a>| {
                            p.next_token() != SyntaxKind::ColonToken
                        }) =>
                    {
                        self.parse_literal_expression()
                    }
                    _ => self.parse_object_literal_expression(),
                };

                // Error recovery: collect multiple top-level expressions
                let first = expressions.is_empty();
                expressions.push(expression);
                if first && self.token != SyntaxKind::EndOfFile {
                    self.parse_error_at_current_token(diag::Unexpected_token, args![]);
                }
            }

            // The loop ran at least once: the token was not the end.
            let expression = if let [single] = expressions[..] {
                single
            } else {
                let end = self.node_pos();
                let elements = self.new_node_list(TextRange::new(pos, end), &expressions);
                let array = self.factory.new_array_literal_expression(elements, false);
                self.finish_node(array, pos)
            };
            let statement = self.factory.new_expression_statement(expression);
            let statement = self.finish_node(statement, pos);
            let end = self.node_pos();
            statements = self.new_node_list(TextRange::new(pos, end), &[statement]);
            eof = self.parse_expected_token(SyntaxKind::EndOfFile);
        }
        let node =
            self.factory
                .new_parsed_source_file(&self.opts, self.source_text, statements, eof);
        let node = self.finish_node(node, pos);
        let mut result = ParsedSourceFile::new(
            self.store,
            node,
            self.opts.clone(),
            file_store_text(self.ast, self.store),
            eof,
        );
        let first = result.statements(self.ast).nodes(self.ast);
        if !first.is_empty() {
            self.validate_json_value(&result, first.get(0).expression(self.ast));
        }
        self.finish_source_file(&mut result, false);
        result
    }

    // Go: parser.go:235 validateJsonValue
    pub fn validate_json_value(&mut self, source_file: &ParsedSourceFile, value_expression: Node) {
        if value_expression.is_nil() {
            return;
        }
        match value_expression.kind(self.ast) {
            SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::NumericLiteral => {
                return;
            }
            SyntaxKind::StringLiteral => {
                if !is_double_quoted_string(self.ast, value_expression) {
                    let d = new_diagnostic(
                        source_file.root,
                        get_error_span_for_node(self.ast, self.source_text, value_expression),
                        diag::String_literal_with_double_quotes_expected,
                        args![],
                    );
                    self.diagnostics.push(d);
                }
                return;
            }
            SyntaxKind::PrefixUnaryExpression => {
                if value_expression.operator(self.ast) == SyntaxKind::MinusToken
                    && value_expression.operand(self.ast).kind(self.ast)
                        == SyntaxKind::NumericLiteral
                {
                    return;
                }
                // not valid JSON syntax
            }
            SyntaxKind::ObjectLiteralExpression => {
                self.validate_json_object_literal(source_file, value_expression);
                return;
            }
            SyntaxKind::ArrayLiteralExpression => {
                for element in value_expression.elements(self.ast).iter() {
                    self.validate_json_value(source_file, element);
                }
                return;
            }
            _ => {}
        }
        let d = new_diagnostic(
            source_file.root,
            get_error_span_for_node(self.ast, self.source_text, value_expression),
            diag::Property_value_can_only_be_string_literal_numeric_literal_true_false_null_object_literal_or_array_literal,
            args![],
        );
        self.diagnostics.push(d);
    }

    // Go: parser.go:269 validateJsonObjectLiteral
    /// validateJsonObjectLiteral validates properties of a JSON object literal.
    pub fn validate_json_object_literal(&mut self, source_file: &ParsedSourceFile, node: Node) {
        for element in node.properties(self.ast).iter() {
            if element.kind(self.ast) != SyntaxKind::PropertyAssignment {
                let d = new_diagnostic(
                    source_file.root,
                    get_error_span_for_node(self.ast, self.source_text, element),
                    diag::Property_assignment_expected,
                    args![],
                );
                self.diagnostics.push(d);
                continue;
            }
            let name = element.name(self.ast);
            if !name.is_nil() && !is_double_quoted_string(self.ast, name) {
                let d = new_diagnostic(
                    source_file.root,
                    get_error_span_for_node(self.ast, self.source_text, name),
                    diag::String_literal_with_double_quotes_expected,
                    args![],
                );
                self.diagnostics.push(d);
            }
            self.validate_json_value(source_file, element.initializer(self.ast));
        }
    }

    // Go: parser.go:291 initializeState
    pub fn initialize_state(
        &mut self,
        opts: &SourceFileParseOptions,
        source_text: &'a str,
        script_kind: ScriptKind,
    ) {
        if script_kind == ScriptKind::UNKNOWN {
            // Go panics: the loader gives every file its kind.
            self.fail(format!(
                "ScriptKind must be specified when parsing source file: {}",
                opts.file_name
            ));
        }

        // PORT: `new_parser` always makes the scanner, so Go `NewScanner`
        // is not needed here.
        self.scanner.reset();
        self.opts = opts.clone();
        self.source_text = source_text;
        self.script_kind = script_kind;
        self.context_flags = match self.script_kind {
            ScriptKind::JSON => NodeFlags::JSON_FILE,
            _ => NodeFlags::NONE,
        };
        self.scanner.set_text(self.source_text);
        // Go: p.scanner.SetOnError(p.scanError)
        let diagnostics = Rc::clone(&self.diagnostics);
        let on_error: ErrorCallback = Box::new(move |message, pos, length, args| {
            scan_error(&diagnostics, message, pos, length, args);
        });
        self.scanner.set_on_error(Some(on_error));
    }

    /// Scans the whole text once for `UNIT_MARKER` and tells the
    /// scanner, so string token values skip the scan of each value
    /// (`Scanner::scan_text_for_unit_markers`). A whole-file parse
    /// calls it right before `parse_into_store`, not for a lib that loads
    /// from the snapshot: the scan would read the whole lib text, which
    /// the snapshot load does not (2.3 MiB more RSS on query-core, mostly
    /// lib.dom.d.ts). A lazy JSDoc parse (`parse_js_doc_for_node`) does not
    /// call it either: it reads a few values of a file that it would scan
    /// whole on each call.
    // PERF: parsefast2. Go uses the slice as is.
    fn skip_unit_marker_scans(&mut self) {
        self.scanner.scan_text_for_unit_markers();
    }

    // Go: parser.go:322 parseErrorAt
    pub fn parse_error_at(
        &mut self,
        pos: i32,
        end: i32,
        message: &'static crate::diagnostics::Message,
        args: Vec<String>,
    ) -> Option<usize> {
        self.parse_error_at_range(TextRange::new(pos, end), message, args)
    }

    // Go: parser.go:326 parseErrorAtCurrentToken
    pub fn parse_error_at_current_token(
        &mut self,
        message: &'static crate::diagnostics::Message,
        args: Vec<String>,
    ) -> Option<usize> {
        let range = self.scanner.token_range();
        self.parse_error_at_range(range, message, args)
    }

    // Go: parser.go:330 parseErrorAtRange
    // PORT: see `ParseDiagnostics::parse_error_at_range`.
    pub fn parse_error_at_range(
        &mut self,
        loc: TextRange,
        message: &'static crate::diagnostics::Message,
        args: Vec<String>,
    ) -> Option<usize> {
        self.diagnostics.parse_error_at_range(loc, message, args)
    }

    /// Go `p.hasParseError`.
    // PORT: the field is in `ParseDiagnostics`, because the scanner error
    // callback sets it.
    #[must_use]
    pub fn has_parse_error(&self) -> bool {
        self.diagnostics.has_parse_error()
    }

    /// Go `p.hasParseError = value`.
    pub fn set_has_parse_error(&mut self, value: bool) {
        self.diagnostics.set_has_parse_error(value);
    }

    // Go: parser.go:352 mark
    #[must_use]
    pub fn mark(&self) -> ParserState<'a> {
        ParserState {
            scanner_state: self.scanner.mark(),
            context_flags: self.context_flags,
            diagnostics_len: self.diagnostics.len(),
            jsdoc_infos_len: self.jsdoc_infos.len(),
            statement_has_await_identifier: self.statement_has_await_identifier,
            has_parse_error: self.diagnostics.has_parse_error(),
        }
    }

    // Go: parser.go:365 rewind
    pub fn rewind(&mut self, state: ParserState<'a>) {
        self.scanner.rewind(state.scanner_state);
        self.token = self.scanner.token();
        self.context_flags = state.context_flags;
        self.diagnostics.truncate(state.diagnostics_len);
        self.diagnostics.set_has_parse_error(state.has_parse_error);
        self.jsdoc_infos.truncate(state.jsdoc_infos_len);
        self.statement_has_await_identifier = state.statement_has_await_identifier;
    }

    /// Parses one guarded level of the grammar's recursion with `parse`
    /// (D-070). Not in Go, whose goroutine stack grows to 1 GB: every cycle
    /// of the parser's recursion passes through one of these levels, so
    /// `Bound::ParserNesting` caps the depth of the parser's stack. A level
    /// past the bound latches the limit in the program's budget, located at
    /// the current token, in a speculation too (abandoning only the
    /// speculation could give a deep valid program another meaning). From
    /// then on the scanner reads only the end of the text
    /// (`Scanner::scan`), so `parse` and every level still open finish at
    /// once at the end of the file, and the program boundary reports the
    /// limit and publishes nothing of the parse.
    #[inline]
    pub(crate) fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.nesting;
        let level = outer.saturating_add(1);
        // The error is latched in the budget, where the scanner and the
        // boundary read it.
        let _ = self
            .ast
            .budget()
            .check_at(Bound::ParserNesting, u64::from(level), || {
                self.current_token_span()
            });
        self.nesting = level;
        let result = parse(self);
        self.nesting = outer;
        result
    }

    /// A broken invariant of the parse (Go panics, or a port check fails):
    /// latches `message` as an internal error of the program, so the program
    /// boundary reports it and publishes nothing of the parse; the caller
    /// goes on with a neutral value.
    #[cold]
    #[inline(never)]
    pub(crate) fn fail(&self, message: impl Into<std::borrow::Cow<'static, str>>) {
        let _ = self.ast.budget().fail(InternalError::new(message));
    }

    /// Go `debug.Assert(holds, message)`: `fail` when `holds` is false.
    #[inline]
    pub(crate) fn ensure(&self, holds: bool, message: &'static str) {
        if !holds {
            self.fail(message);
        }
    }

    /// The current token as a `Span` of this parse's file.
    fn current_token_span(&self) -> Span {
        let file = self
            .file
            .and_then(|file| u32::try_from(file).ok())
            .map_or(FileId::COMPILER, FileId);
        let start = u32::try_from(self.scanner.token_start()).unwrap_or(0);
        let end = u32::try_from(self.scanner.token_end()).unwrap_or(start);
        Span { file, start, end }
    }

    // Go: parser.go:377 lookAhead
    pub fn look_ahead(&mut self, callback: impl FnOnce(&mut Parser<'a>) -> bool) -> bool {
        let state = self.mark();
        let result = callback(self);
        self.rewind(state);
        result
    }

    // Go: parser.go:384 nextToken
    pub fn next_token(&mut self) -> SyntaxKind {
        // if the keyword had an escape
        // PERF: U1 (c). The escape flags are tested first. Both tests are
        // pure, so the result is the same, and most tokens skip the load of
        // `self.token` that was just stored.
        if (self.scanner.has_unicode_escape() || self.scanner.has_extended_unicode_escape())
            && is_keyword(self.token)
        {
            // issue a parse error for the escape
            self.parse_error_at_current_token(
                diag::Keywords_cannot_contain_escape_characters,
                args![],
            );
        }
        self.token = self.scanner.scan();
        self.charge_token();
        self.token
    }

    /// Charges the scan of the current token, with what stands before it, to the
    /// program's work (HRD-002, D-2112): a speculation, a lookahead and an
    /// error's recovery scan their tokens again. Past the limit the scanner
    /// reads only the end of the text, as past the parser's nesting
    /// ([`Self::nested`]).
    #[inline]
    fn charge_token(&self) {
        let read = self
            .scanner
            .token_end()
            .saturating_sub(self.scanner.token_full_start());
        let steps = u64::try_from(read).unwrap_or(0);
        let _ = self.ast.budget().charge_at(
            Counter::ProgramWork,
            STEPS_PER_TOKEN.saturating_add(steps),
            || self.current_token_span(),
        );
    }

    /// Charges the memory of `text`, which a literal's node keeps a copy of.
    #[inline]
    pub(super) fn charge_text(&self, text: &str) {
        let bytes = u64::try_from(text.len()).unwrap_or(u64::MAX);
        let _ = self
            .ast
            .budget()
            .charge_at(Counter::ProgramMemory, bytes, || self.current_token_span());
    }

    /// Charges a node that the parse makes, and its memory: one that a
    /// speculation made stays in the store (HRD-002, D-2112).
    #[inline]
    pub(super) fn charge_node(&self) {
        let _ = self
            .ast
            .budget()
            .charge_at(Counter::ProgramWork, STEPS_PER_NODE, || {
                self.current_token_span()
            });
        let _ = self
            .ast
            .budget()
            .charge_at(Counter::ProgramMemory, BYTES_PER_NODE, || {
                self.current_token_span()
            });
    }

    // Go: parser.go:394 nextTokenWithoutCheck
    pub fn next_token_without_check(&mut self) -> SyntaxKind {
        self.token = self.scanner.scan();
        self.charge_token();
        self.token
    }

    // Go: parser.go:399 nextTokenJSDoc
    pub fn next_token_js_doc(&mut self) -> SyntaxKind {
        self.token = self.scanner.scan_js_doc_token();
        self.charge_token();
        self.token
    }

    // Go: parser.go:404 nextJSDocCommentTextToken
    pub fn next_js_doc_comment_text_token(&mut self, in_backticks: bool) -> SyntaxKind {
        self.token = self.scanner.scan_js_doc_comment_text_token(in_backticks);
        self.charge_token();
        self.token
    }

    // Go: parser.go:409 nodePos
    #[must_use]
    pub fn node_pos(&self) -> i32 {
        self.scanner.token_full_start()
    }

    // Go: parser.go:413 hasPrecedingLineBreak
    #[must_use]
    pub fn has_preceding_line_break(&self) -> bool {
        self.scanner.has_preceding_line_break()
    }

    // Go: parser.go:417 jsdocScannerInfo
    #[must_use]
    pub fn jsdoc_scanner_info(&self) -> JsdocScannerInfo {
        if !self.scanner.has_preceding_js_doc_comment() {
            return 0;
        }
        let mut info = JSDOC_SCANNER_INFO_HAS_JS_DOC;
        if self.scanner.has_preceding_js_doc_with_deprecated_tag() {
            info |= JSDOC_SCANNER_INFO_HAS_DEPRECATED;
        }
        if self.scanner.has_preceding_js_doc_with_see_or_link() {
            info |= JSDOC_SCANNER_INFO_HAS_SEE_OR_LINK;
        }
        info
    }

    // Go: parser.go:431 parseSourceFileWorker
    pub fn parse_source_file_worker(&mut self) -> ParsedSourceFile {
        let is_declaration_file = is_declaration_file_name(&self.opts.file_name);
        if is_declaration_file {
            self.context_flags |= NodeFlags::AMBIENT;
        }
        let pos = self.node_pos();
        let statements = self.parse_list_index(
            ParsingContext::SourceElements,
            Parser::parse_toplevel_statement,
        );
        let end = self.node_pos();
        let end_js_doc = self.jsdoc_scanner_info();
        let eof = self.parse_token_node();
        self.with_js_doc(eof, end_js_doc);
        self.ensure(
            eof.kind(self.ast) == SyntaxKind::EndOfFile,
            "Expected end of file token from scanner.",
        );
        let list = self.new_node_list(TextRange::new(pos, end), &statements);
        let node = self
            .factory
            .new_parsed_source_file(&self.opts, self.source_text, list, eof);
        let node = self.finish_node(node, pos);
        let mut result = ParsedSourceFile::new(
            self.store,
            node,
            self.opts.clone(),
            file_store_text(self.ast, self.store),
            eof,
        );
        self.finish_source_file(&mut result, is_declaration_file);
        // Not in Go: once the program holds a failure (a nesting limit, say)
        // the parse is not published, so the reparse and the module
        // references, whose walks can cost the open levels once per word of
        // the text, are not run (D-070).
        if self.scanner.stopped() {
            return result;
        }
        if !result.is_declaration_file
            && !result.external_module_indicator.is_nil()
            && !self.possible_await_spans.is_empty()
        {
            let reparse = self.reparse_top_level_await(&result);
            let reparse = self.finish_node(reparse, pos);
            if node != reparse {
                result = ParsedSourceFile::new(
                    self.store,
                    reparse,
                    self.opts.clone(),
                    result.text.clone(),
                    result.end_of_file_token,
                );
                self.finish_source_file(&mut result, is_declaration_file);
            }
        }
        collect_external_module_references(self.ast, &mut result);
        result
    }

    // Go: parser.go:466 finishSourceFile
    pub fn finish_source_file(&mut self, result: &mut ParsedSourceFile, is_declaration_file: bool) {
        result.comment_directives = self.scanner.comment_directives().to_vec();
        result.pragmas = get_comment_pragmas(&self.factory, self.source_text);
        self.process_pragmas_into_fields(result);
        let diagnostics = self.diagnostics.to_vec();
        result.diagnostics = attach_file_to_diagnostics(diagnostics, result.root).into();
        result.is_declaration_file = is_declaration_file;
        result.script_kind = self.script_kind;
        set_node_flags(
            self.ast,
            result.root,
            result.root.flags(self.ast) | self.source_flags,
        );
        result.node_count = self.factory.node_count();
        result.text_count = self.factory.text_count();
        result.identifier_count = self.identifier_count;
        result.jsdoc_cache = Rc::new(self.create_js_doc_cache());
        set_file_store_js_doc_cache(self.ast, result.store, &result.jsdoc_cache);
        set_file_store_parse_fields(self.ast, result.store, Rc::clone(&result.diagnostics));
        // Enable lazy JSDoc parsing on demand
        result.has_lazy_js_doc = true;
        // PORT: node reads before a program use the store (see
        // `resolve_file_store_js_doc`).
        set_file_store_lazy_js_doc(
            self.ast,
            result.store,
            &result.parse_options,
            result.script_kind,
        );
        set_external_module_indicator(
            self.ast,
            result,
            self.opts.external_module_indicator_options,
        );
    }

    // Go: parser.go:489 createJSDocCache
    // PORT: Go returns a nil map when there is no JSDoc. An empty map here.
    #[must_use]
    pub fn create_js_doc_cache(&self) -> FxHashMap<Node, Vec<Node>> {
        let mut result = FxHashMap::default();
        if self.jsdoc_infos.is_empty() {
            return result;
        }
        result.reserve(self.jsdoc_infos.len());
        for info in &self.jsdoc_infos {
            result.insert(info.parent, info.js_docs.clone());
        }
        result
    }

    // Go: parser.go:500 parseToplevelStatement
    pub fn parse_toplevel_statement(&mut self, i: i32) -> Node {
        self.statement_has_await_identifier = false;
        let statement = self.parse_statement();
        if self.statement_has_await_identifier
            && !statement
                .flags(self.ast)
                .intersects(NodeFlags::AWAIT_CONTEXT)
        {
            // `i` is a statement index, far below `i32::MAX`.
            if self.possible_await_spans.last() != Some(&i) {
                self.possible_await_spans.push(i);
                self.possible_await_spans.push(i.saturating_add(1));
            } else if let Some(last) = self.possible_await_spans.last_mut() {
                *last = i.saturating_add(1);
            }
        }
        statement
    }

    // Go: parser.go:517 reparseTopLevelAwait
    // PORT: the spans are statement indices that `parse_toplevel_statement`
    // pushes in pairs. A read past them or past the statements, where Go
    // would panic, latches an internal error and keeps the parse as it is.
    pub fn reparse_top_level_await(&mut self, source_file: &ParsedSourceFile) -> Node {
        if !self.possible_await_spans.len().is_multiple_of(2) {
            self.fail(
                "possibleAwaitSpans malformed: odd number of indices, not paired into spans.",
            );
            return source_file.root;
        }
        let source_statements = source_file.statements(self.ast).nodes(self.ast).to_vec();
        let mut statements: Vec<Node> = Vec::new();
        let saved_parse_diagnostics = self.diagnostics.take();
        let malformed = |p: &Self| {
            p.fail("reparseTopLevelAwait: a span past the statements");
            source_file.root
        };
        let span = |p: &Self, k: usize| {
            p.possible_await_spans
                .get(k)
                .and_then(|&index| usize::try_from(index).ok())
        };

        let mut after_await_statement: usize = 0;
        let mut i: usize = 0;
        while i < self.possible_await_spans.len() {
            let Some(next_await_statement) = span(self, i) else {
                return malformed(self);
            };
            // append all non-await statements between afterAwaitStatement and nextAwaitStatement
            let (Some(&prev_statement), Some(&next_statement), Some(copied)) = (
                source_statements.get(after_await_statement),
                source_statements.get(next_await_statement),
                source_statements.get(after_await_statement..next_await_statement),
            ) else {
                return malformed(self);
            };
            statements.extend_from_slice(copied);

            // append all diagnostics associated with the copied range
            let diagnostic_start = saved_parse_diagnostics
                .iter()
                .position(|d| d.pos >= prev_statement.pos(self.ast));
            if let Some(diagnostic_start) = diagnostic_start {
                let rest = saved_parse_diagnostics
                    .get(diagnostic_start..)
                    .unwrap_or_default();
                let diagnostic_end = rest
                    .iter()
                    .position(|d| d.pos >= next_statement.pos(self.ast));
                let slice = match diagnostic_end {
                    Some(diagnostic_end) => rest.get(..diagnostic_end).unwrap_or(rest),
                    None => rest,
                };
                self.diagnostics.extend_from_slice(slice);
            }

            let mut state = self.mark();
            // reparse all statements between start and pos. We skip existing diagnostics for the same range and allow the parser to generate new ones.
            self.context_flags |= NodeFlags::AWAIT_CONTEXT;
            self.scanner.reset_pos(next_statement.pos(self.ast));
            self.next_token();

            let Some(after) = span(self, i.saturating_add(1)) else {
                return malformed(self);
            };
            after_await_statement = after;
            while self.token != SyntaxKind::EndOfFile {
                let start_pos = self.scanner.token_full_start();
                let statement = self.parse_statement();
                statements.push(statement);
                if start_pos == self.scanner.token_full_start() {
                    self.next_token();
                }
                if after_await_statement < source_statements.len() {
                    let Some(&last_await_statement) = after_await_statement
                        .checked_sub(1)
                        .and_then(|last| source_statements.get(last))
                    else {
                        return malformed(self);
                    };
                    if statement.end(self.ast) == last_await_statement.end(self.ast) {
                        // done reparsing this section
                        break;
                    }
                    if statement.end(self.ast) > last_await_statement.end(self.ast) {
                        // we ate into the next statement, so we must continue reparsing the next span
                        i = i.saturating_add(2);
                        if i < self.possible_await_spans.len() {
                            let Some(after) = span(self, i.saturating_add(1)) else {
                                return malformed(self);
                            };
                            after_await_statement = after;
                        } else {
                            after_await_statement = source_statements.len();
                        }
                    }
                }
            }

            // Keep diagnostics from the reparse
            state.diagnostics_len = self.diagnostics.len();
            self.rewind(state);
            i = i.saturating_add(2);
        }

        // append all statements between pos and the end of the list
        if after_await_statement < source_statements.len() {
            let (Some(&prev_statement), Some(copied)) = (
                source_statements.get(after_await_statement),
                source_statements.get(after_await_statement..),
            ) else {
                return malformed(self);
            };
            statements.extend_from_slice(copied);

            // append all diagnostics associated with the copied range
            let diagnostic_start = saved_parse_diagnostics
                .iter()
                .position(|d| d.pos >= prev_statement.pos(self.ast));
            if let Some(diagnostic_start) = diagnostic_start {
                self.diagnostics.extend_from_slice(
                    saved_parse_diagnostics
                        .get(diagnostic_start..)
                        .unwrap_or_default(),
                );
            }
        }

        let loc = source_file.statements(self.ast).loc(self.ast);
        let list = self.new_node_list(loc, &statements);
        let result = self.factory.new_parsed_source_file(
            source_file.parse_options(),
            self.source_text,
            list,
            source_file.end_of_file_token,
        );
        for s in statements {
            set_node_parent(self.ast, s, result); // force (re)set parent to reparsed source file
        }
        result
    }
}

// Go: parser.go:318 scanError
// PORT: Go `p.scanError` is a method. The scanner callback cannot borrow the
// parser, so it writes the shared `ParseDiagnostics` (see there).
fn scan_error(
    diagnostics: &ParseDiagnostics,
    message: &'static crate::diagnostics::Message,
    pos: i32,
    length: i32,
    args: Vec<String>,
) {
    diagnostics.parse_error_at_range(
        TextRange::new(pos, pos.saturating_add(length)),
        message,
        args,
    );
}

// Go: parser.go:227 getErrorSpanForNode
#[must_use]
pub fn get_error_span_for_node(ast: &Ast, source_text: &str, node: Node) -> TextRange {
    let mut pos = node.pos(ast);
    if !node_is_missing(ast, node) {
        pos = skip_trivia(source_text, pos);
    }
    TextRange::new(pos, node.end(ast))
}

// Go: parser.go:264 isDoubleQuotedString
#[must_use]
pub fn is_double_quoted_string(ast: &Ast, node: Node) -> bool {
    is_string_literal(ast, node) && !node.token_flags(ast).intersects(TokenFlags::SINGLE_QUOTE)
}

// Go: parser.go:341 ParserState
#[derive(Clone, Copy, Debug)]
pub struct ParserState<'a> {
    pub scanner_state: ScannerState<'a>,
    pub context_flags: NodeFlags,
    pub diagnostics_len: usize,
    pub jsdoc_infos_len: usize,
    pub statement_has_await_identifier: bool,
    pub has_parse_error: bool,
}

// Go: parser.go:1193 isDeclareModifier
#[must_use]
pub fn is_declare_modifier(ast: &Ast, modifier: Node) -> bool {
    modifier.kind(ast) == SyntaxKind::DeclareKeyword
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
mod debug_site_tests {
    use super::new_parser;
    use crate::ast::Ast;
    use submilli_tsc_core::failure::Fatal;

    // Go `isInSomeParsingContext` (parser.go:744) runs
    // `debug.Assert(p.parsingContexts != 0, "Missing parsing context")`,
    // which panics; here it latches an internal error (D-070).
    #[test]
    fn missing_parsing_context_latches_an_internal_error() {
        let ast = &Ast::for_tests();
        new_parser(ast, &std::cell::OnceCell::new()).is_in_some_parsing_context();
        let Some(Fatal::Internal(error)) = ast.budget().failure() else {
            panic!("no internal error: {:?}", ast.budget().failure());
        };
        assert_eq!(error.message(), "Missing parsing context");
    }
}

impl<'a> Parser<'a> {
    // Go: parser/parser.go:6407 setContextFlags
    pub fn set_context_flags(&mut self, flags: NodeFlags, value: bool) {
        if value {
            self.context_flags = self.context_flags | flags;
        } else {
            self.context_flags = self.context_flags.without(flags);
        }
    }

    // Go: parser/parser.go:6413 (p *Parser) doInContext (ts#63902: was a free generic function)
    pub fn do_in_context<T>(
        &mut self,
        flags: NodeFlags,
        value: bool,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let save_context_flags = self.context_flags;
        self.set_context_flags(flags, value);
        let result = f(self);
        self.context_flags = save_context_flags;
        result
    }

    // Go: parser/parser.go:6423 inYieldContext
    pub fn in_yield_context(&self) -> bool {
        self.context_flags.intersects(NodeFlags::YIELD_CONTEXT)
    }

    // Go: parser/parser.go:6427 inDisallowInContext
    pub fn in_disallow_in_context(&self) -> bool {
        self.context_flags
            .intersects(NodeFlags::DISALLOW_IN_CONTEXT)
    }

    // Go: parser/parser.go:6431 inDisallowConditionalTypesContext
    pub fn in_disallow_conditional_types_context(&self) -> bool {
        self.context_flags
            .intersects(NodeFlags::DISALLOW_CONDITIONAL_TYPES_CONTEXT)
    }

    // Go: parser/parser.go:6435 inDecoratorContext
    pub fn in_decorator_context(&self) -> bool {
        self.context_flags.intersects(NodeFlags::DECORATOR_CONTEXT)
    }

    // Go: parser/parser.go:6439 inAwaitContext
    pub fn in_await_context(&self) -> bool {
        self.context_flags.intersects(NodeFlags::AWAIT_CONTEXT)
    }

    // Go: parser/parser.go:6443 skipRangeTrivia
    pub fn skip_range_trivia(&self, text_range: TextRange) -> TextRange {
        TextRange::new(
            skip_trivia(self.source_text, text_range.pos()),
            text_range.end(),
        )
    }
}

/// R3-2, debug builds: runs the generic walk after the store walk set the
/// parents of the children of `parent`, and checks that it writes the same
/// parents and links.
#[cfg(debug_assertions)]
pub(in crate::frontend) fn debug_check_store_parents(ast: &Ast, parent: Node) {
    let fast = debug_store_child_link_state(ast, parent);
    set_parent_in_children_generic(ast, parent, parent);
    let generic = debug_store_child_link_state(ast, parent);
    let problem = match (fast, generic) {
        (Err(problem), _) | (_, Err(problem)) => Some(problem),
        (Ok(fast), Ok(generic)) => (fast != generic)
            .then(|| InternalError::new("R3-2: the store walk differs from the generic walk")),
    };
    if let Some(problem) = problem {
        let _ = ast.budget().fail(problem);
    }
}

/// The body of `override_parent_in_immediate_children` through the node
/// reads (`StoreChildLinks`): the path for a node that
/// `set_parent_in_store_children` does not take.
// PORT: Go calls the `p.setParentFromContext` closure field (set in
// initializeClosures: `n.Parent = p.currentParent; return false`).
pub(in crate::frontend) fn set_parent_in_children_generic(ast: &Ast, node: Node, parent: Node) {
    let mut links = StoreChildLinks::new(ast, parent);
    node.for_each_child(ast, |n| {
        if !links.set_parent(ast, n) {
            set_node_parent(ast, n, parent);
        }
        false
    });
}

// Go: parser/parser.go:6447 isReservedWord
pub fn is_reserved_word(token: SyntaxKind) -> bool {
    (SyntaxKind::FIRST_RESERVED_WORD as u16) <= (token as u16)
        && (token as u16) <= (SyntaxKind::LAST_RESERVED_WORD as u16)
}

// Go: parser/parser.go:6451 attachFileToDiagnostics
// PORT: Go sets the file on shared diagnostic pointers and returns the same
// slice. Rust diagnostics are owned, so the vector is taken and returned.
pub fn attach_file_to_diagnostics(mut diagnostics: Vec<Diagnostic>, file: Node) -> Vec<Diagnostic> {
    for d in &mut diagnostics {
        d.set_file(file);
        for r in &mut d.related_information {
            r.set_file(file);
        }
    }
    diagnostics
}
