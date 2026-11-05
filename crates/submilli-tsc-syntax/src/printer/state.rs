//! `Printer`, its options and handlers, and node text reads. `Printer` holds what
//! display needs: there is no JavaScript emit (R-06).
//!
//! PORT: `Printer` field types:
//! - `writer` and `own_writer`: `Option<Rc<RefCell<dyn EmitTextWriter>>>`
//!   (Go interface values are shared; the caller of `Write` keeps its writer).
//! - `print_handlers: PrintHandlers` (Go embedding), with handler fields
//!   `Option<Rc<dyn Fn(..)>>`.
//! - `current_source_file`, `external_helpers_module_name`: `Node`.
//! - `unique_helper_names`: `Option<FxHashMap<String, Node>>` (Go nil map).
//! - `detached_comments_info`: `Vec<DetachedCommentsInfo>` (Go core.Stack).
//! - Go `*commentState` from the arena is an `Option<CommentState>` value.
//!   The arena only avoids Go heap allocation, so it is not used here.
//!
//! PORT: Go methods take typed node pointers (`*ast.TypeParameterDeclaration`,
//! ...). Here every method takes a `Node` handle. Go `node.AsX().Field` becomes
//! the matching `Node` accessor. Go `ListFormat`, `WriteKind`,
//! `tokenEmitFlags` and `EmitFlags` constants use the crate `int_enum!` and
//! `flag_set!` style (`LFModifiers` -> `ListFormat::MODIFIERS`,
//! `WriteKindKeyword` -> `WriteKind::KEYWORD`, `tefNoComments` ->
//! `TokenEmitFlags::NO_COMMENTS`).

use crate::debug::kind_string;
use crate::prelude::*;
use std::borrow::Cow;
use std::cell::Cell;
use std::cell::RefMut;
use submilli_tsc_core::int_enum;

// Go: printer/printer.go:35 PrinterOptions
#[derive(Clone, Debug, Default)]
pub struct PrinterOptions {
    pub remove_comments: bool,
    pub new_line: NewLineKind,
    pub omit_trailing_semicolon: bool,
    // PORT: Go's source map options (`SourceMap`, `InlineSourceMap`,
    // `InlineSources`, `OmitBraceSourceMapPositions`) went with the source
    // map writer (DEL-003).
    // ExtendedDiagnostics           bool
    pub only_print_js_doc_style: bool,
    pub never_ascii_escape: bool,
    // StripInternal                 bool
    pub preserve_source_newlines: bool,
    pub terminate_unterminated_literals: bool, // !!!
}

// Go: printer/printer.go:55 PrintHandlers
// PORT: Go func fields become `Option<Rc<dyn Fn>>`. The commented-out `!!!`
// hooks in Go are not ported.
#[derive(Clone, Default)]
pub struct PrintHandlers<'a> {
    /// A hook used by the Printer when generating unique names to avoid collisions with
    /// globally defined names that exist outside of the current source file.
    pub has_global_name: Option<Rc<dyn Fn(&str) -> bool + 'a>>,
    // PORT: Go `MapSourcePosition` (source maps) went with the source map
    // writer (DEL-003).
    pub on_before_emit_node: Option<Rc<dyn Fn(Node) + 'a>>,
    pub on_after_emit_node: Option<Rc<dyn Fn(Node) + 'a>>,
    pub on_before_emit_node_list: Option<Rc<dyn Fn(NodeList) + 'a>>,
    pub on_after_emit_node_list: Option<Rc<dyn Fn(NodeList) + 'a>>,
    pub on_before_emit_token: Option<Rc<dyn Fn(Node) + 'a>>,
    pub on_after_emit_token: Option<Rc<dyn Fn(Node) + 'a>>,
}

/// Go `file.ScriptKind` of a parsed or factory SourceFile.
// PORT: the printer prints transformed SourceFiles. Those are factory
// (synthetic) nodes, and `source_file_info` only reads parsed files.
pub(crate) fn source_file_script_kind(ast: &Ast, file: Node) -> ScriptKind {
    if is_synthetic_node(file) {
        return with_synthetic_source_file(ast, file, |d| d.script_kind).unwrap_or_default();
    }
    source_file_info(ast, file).script_kind
}

/// Go `file.IsDeclarationFile` of a parsed or factory SourceFile.
// PORT: see `source_file_script_kind`.
pub(crate) fn source_file_is_declaration_file(ast: &Ast, file: Node) -> bool {
    if is_synthetic_node(file) {
        return with_synthetic_source_file(ast, file, |d| d.is_declaration_file).unwrap_or(false);
    }
    source_file_info(ast, file).is_declaration_file
}

// Go: printer/printer.go:117 Printer
pub struct Printer<'a> {
    pub(crate) ast: &'a Ast,
    // PORT: Go embeds `PrintHandlers`. Embedding becomes nesting.
    pub print_handlers: PrintHandlers<'a>,
    pub options: PrinterOptions,
    pub(crate) emit_context: Rc<EmitContext<'a>>,
    pub(crate) current_source_file: Node,
    // PORT: a nil Go map is `None`. Go checks `uniqueHelperNames != nil`.
    pub(crate) unique_helper_names: Option<FxHashMap<String, Node>>,
    pub(crate) external_helpers_module_name: Node,
    pub(crate) next_list_element_pos: i32,
    // PORT: Go `EmitTextWriter` is an interface value shared with the caller.
    // It becomes a shared `Rc<RefCell<dyn EmitTextWriter>>`; nil is `None`.
    // Use `self.writer()` to borrow it for one call.
    pub(crate) writer: Option<Rc<RefCell<dyn EmitTextWriter>>>,
    pub(crate) own_writer: Option<Rc<RefCell<dyn EmitTextWriter>>>,
    pub(crate) write_kind: WriteKind,
    // PORT: Go's source map writer state (`sourceMapsDisabled`,
    // `sourceMapGenerator`, `sourceMapSource` and the rest) went with the
    // source map writer (DEL-003): the printer only prints without one.
    pub(crate) container_pos: i32,
    pub(crate) container_end: i32,
    pub(crate) declaration_list_container_end: i32,
    // PORT: Go `core.Stack[detachedCommentsInfo]` is a `Vec` used as a stack.
    pub(crate) detached_comments_info: Vec<DetachedCommentsInfo>,
    pub(crate) comments_disabled: bool,
    pub(crate) in_extends: bool, // whether we are emitting the `extends` clause of a ConditionalTypeNode or InferTypeNode
    pub(crate) name_generator: NameGenerator<'a>,
    // PORT: the name generator callbacks in Go read `p.currentSourceFile`
    // through the captured Printer. The Rust callbacks capture this cell
    // instead. `sync_name_generator` copies `current_source_file` into it
    // before each call into the name generator.
    pub(crate) name_generator_source_file: Rc<Cell<Node>>,
    // PORT: Go `makeFileLevelOptimisticUniqueName func(string) string` is a
    // closure over the Printer. Rust cannot store a closure that borrows its
    // owner, so it is the method `make_file_level_optimistic_unique_name`.
    // PORT: Go `commentStateArena` and `sourceMapStateArena` only allocate
    // states. `PrinterState` holds the states by value, so no arena is kept.
    // PORT: a nil Go map is `None`.
    pub id_to_symbol: Option<FxHashMap<Node, SymbolId>>,
    // PERF: one-entry caches keyed by `current_source_file`. See
    // `current_source_file_original` and `current_line_map`.
    // `set_source_file` clears them.
    pub(crate) current_original_cache: Cell<(Node, Node)>,
    pub(crate) current_line_map_cache: RefCell<Option<(Node, Rc<[i32]>)>>,
    pub(crate) current_text_cache: Cell<(Node, &'static str)>,
    pub(crate) skip_trivia_memo: SkipTriviaMemo,
}

/// One-entry memo of `skip_trivia(source_file_text(file), pos)`.
// PERF: nested nodes often start at the same pos. The source map pos of each
// node and the text of a leaf identifier skip the same trivia.
#[derive(Default)]
pub(crate) struct SkipTriviaMemo(Cell<(Node, i32, i32)>);

impl SkipTriviaMemo {
    pub(crate) fn skip_trivia(&self, ast: &Ast, file: Node, pos: i32) -> i32 {
        let (memo_file, memo_pos, memo_result) = self.0.get();
        if memo_file == file && memo_pos == pos && file.is_some() {
            return memo_result;
        }
        let result = skip_trivia(&source_file_text(ast, file), pos);
        self.0.set((file, pos, result));
        result
    }
}

// Go: printer/printer.go:149 detachedCommentsInfo
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DetachedCommentsInfo {
    pub(crate) node_pos: i32,
    pub(crate) detached_comment_end_pos: i32,
}

// Go: printer/printer.go:154 commentState
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CommentState {
    pub(crate) emit_flags: EmitFlags, // holds the emit flags for the current node
    pub(crate) comment_range: TextRange, // holds the comment range calculated for the current node
    pub(crate) container_pos: i32, // captures the value of containerPos prior to entering an node
    pub(crate) container_end: i32, // captures the value of containerEnd prior to entering an node
    pub(crate) declaration_list_container_end: i32, // captures the value of declarationListContainerEnd prior to entering an node
}

// Go: printer/printer.go:168 printerState
// PORT: Go holds arena pointers that may be nil. Rust holds the states by
// value; a nil pointer is `None`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PrinterState {
    pub(crate) comment_state: Option<CommentState>,
    // PORT: Go `sourceMapState` went with the source map writer (DEL-003).
}

// PORT: Go `ast.CommentRange` (ast/ast.go). No port of it exists yet, so it
// is defined here. Move it to the ast module when one lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommentRange {
    pub text_range: TextRange,
    pub kind: SyntaxKind,
    pub has_trailing_new_line: bool,
}

impl CommentRange {
    pub fn pos(&self) -> i32 {
        self.text_range.pos()
    }

    pub fn end(&self) -> i32 {
        self.text_range.end()
    }

    pub fn len(&self) -> i32 {
        self.text_range.len()
    }
}

// Go: printer/printer.go:173 NewPrinter
pub fn new_printer<'a>(
    ast: &'a Ast,
    options: PrinterOptions,
    handlers: PrintHandlers<'a>,
    emit_context: Option<Rc<EmitContext<'a>>>,
) -> Printer<'a> {
    // PORT: Go assigns the fields, then fills a nil emitContext. The Rust
    // struct needs the context at construction, so the nil check runs first.
    // wire up name generator
    let emit_context = match emit_context {
        Some(emit_context) => emit_context,
        None => new_emit_context(ast),
    };
    let comments_disabled = options.remove_comments;
    let mut printer = Printer {
        ast,
        print_handlers: handlers,
        options,
        emit_context: Rc::clone(&emit_context),
        current_source_file: Node::NIL,
        unique_helper_names: None,
        external_helpers_module_name: Node::NIL,
        next_list_element_pos: 0,
        writer: None,
        own_writer: None,
        write_kind: WriteKind::NONE,
        container_pos: 0,
        container_end: 0,
        declaration_list_container_end: 0,
        detached_comments_info: Vec::new(),
        comments_disabled: false,
        in_extends: false,
        name_generator: NameGenerator::new(ast),
        name_generator_source_file: Rc::new(Cell::new(Node::NIL)),
        id_to_symbol: None,
        current_original_cache: Cell::default(),
        current_line_map_cache: RefCell::default(),
        current_text_cache: Cell::default(),
        skip_trivia_memo: SkipTriviaMemo::default(),
    };
    printer.name_generator.context = Some(Rc::clone(&emit_context));
    // PORT: the Go closures capture the Printer. The Rust closures capture the
    // Printer state that the Go methods read: the emit context,
    // `HasGlobalName` and the current source file (through a shared cell).
    // `emitContext`, `Options` and `PrintHandlers` are not reassigned after
    // construction.
    {
        let source_file = Rc::clone(&printer.name_generator_source_file);
        let emit_context = Rc::clone(&emit_context);
        printer.name_generator.get_text_of_node = Some(Rc::new(
            move |generator: &mut NameGenerator<'a>, node: Node| {
                let current_source_file = source_file.get();
                let skip_trivia_memo = SkipTriviaMemo::default();
                let state = NodeTextState {
                    emit_context: &emit_context,
                    current_source_file,
                    current_original: emit_context.most_original(current_source_file),
                    skip_trivia_memo: &skip_trivia_memo,
                };
                get_text_of_node_worker(ast, generator, state, node, false).into_owned()
            },
        ));
    }
    {
        let source_file = Rc::clone(&printer.name_generator_source_file);
        let has_global_name = printer.print_handlers.has_global_name.clone();
        let emit_context = Rc::clone(&emit_context);
        // Go: printer/printer.go:6143 isFileLevelUniqueNameInCurrentFile
        printer
            .name_generator
            .is_file_level_unique_name_in_current_file =
            Some(Rc::new(move |name: &str, _private_name: bool| {
                let current_source_file = source_file.get();
                if current_source_file.is_some() {
                    emit_context.is_file_level_unique_name(
                        current_source_file,
                        name,
                        has_global_name.as_deref(),
                    )
                } else {
                    true
                }
            }));
    }
    printer.container_pos = -1;
    printer.container_end = -1;
    printer.declaration_list_container_end = -1;
    printer.comments_disabled = comments_disabled;
    printer
}

impl<'a> Printer<'a> {
    /// Borrows the current writer for one call. Go reads `p.writer` directly.
    /// Panics when no writer is set, as a Go nil interface call would.
    pub(crate) fn writer(&self) -> RefMut<'_, dyn EmitTextWriter> {
        self.writer
            .as_ref()
            .expect("printer writer is nil")
            .borrow_mut()
    }

    // Go: printer/printer.go:183 (closure) makeFileLevelOptimisticUniqueName
    // PORT: the Go closure field becomes a method.
    pub(crate) fn make_file_level_optimistic_unique_name(&mut self, name: &str) -> String {
        self.sync_name_generator()
            .make_file_level_optimistic_unique_name(name)
    }

    /// Returns the name generator after its callbacks see the current
    /// source file. Use it for every call into the name generator.
    // PORT: no Go counterpart. See `name_generator_source_file`.
    pub(crate) fn sync_name_generator(&mut self) -> &mut NameGenerator<'a> {
        self.name_generator_source_file
            .set(self.current_source_file);
        &mut self.name_generator
    }

    // Go: printer/printer.go:196 getLiteralTextOfNode
    pub(crate) fn get_literal_text_of_node(
        &mut self,
        node: Node,
        source_file: Node,
        flags: GetLiteralTextFlags,
    ) -> String {
        self.get_literal_text_of_node_cow(node, source_file, flags)
            .into_owned()
    }

    /// `get_literal_text_of_node` that borrows a source text slice or
    /// `node.text()` in place of a new String.
    // PERF: for the hot callers in this file.
    pub(crate) fn get_literal_text_of_node_cow(
        &mut self,
        node: Node,
        source_file: Node,
        flags: GetLiteralTextFlags,
    ) -> Cow<'a, str> {
        let ast = self.ast;
        let (state, generator) = self.node_text_parts();
        get_literal_text_of_node_worker(ast, generator, state, node, source_file, flags)
    }

    // Go: printer/printer.go:230 getTextOfNode
    // `node` must be one of Identifier | PrivateIdentifier | LiteralExpression
    pub(crate) fn get_text_of_node(&mut self, node: Node, include_trivia: bool) -> String {
        self.get_text_of_node_cow(node, include_trivia).into_owned()
    }

    /// `get_text_of_node` that borrows a source text slice or `node.text()`
    /// in place of a new String.
    // PERF: for the hot callers in this file.
    pub(crate) fn get_text_of_node_cow(
        &mut self,
        node: Node,
        include_trivia: bool,
    ) -> Cow<'a, str> {
        let ast = self.ast;
        let (state, generator) = self.node_text_parts();
        get_text_of_node_worker(ast, generator, state, node, include_trivia)
    }

    /// The state the text workers read, and the name generator synced to
    /// the current source file (see `sync_name_generator`).
    // PORT: split field borrows, so the emit context `Rc` is not cloned.
    fn node_text_parts(&mut self) -> (NodeTextState<'_>, &mut NameGenerator<'a>) {
        let current_original = self.current_source_file_original();
        self.name_generator_source_file
            .set(self.current_source_file);
        let state = NodeTextState {
            emit_context: &self.emit_context,
            current_source_file: self.current_source_file,
            current_original,
            skip_trivia_memo: &self.skip_trivia_memo,
        };
        (state, &mut self.name_generator)
    }

    /// `emit_context.most_original(current_source_file)`.
    // PERF: cached for one file in `current_original_cache`.
    pub(crate) fn current_source_file_original(&self) -> Node {
        let file = self.current_source_file;
        let (cached_file, cached_original) = self.current_original_cache.get();
        if cached_file == file && file.is_some() {
            return cached_original;
        }
        let original = self.emit_context.most_original(file);
        self.current_original_cache.set((file, original));
        original
    }

    /// Go `p.currentSourceFile.Text()`.
    // PERF: a static text is cached for one file in `current_text_cache`,
    // so the comment reads of each node do no store lookup. A shared text is
    // read each time: the cache keeps no `FileText`.
    pub(crate) fn current_source_file_text(&self) -> FileText {
        let file = self.current_source_file;
        let (cached_file, cached_text) = self.current_text_cache.get();
        if cached_file == file && file.is_some() {
            return FileText::Static(cached_text);
        }
        let text = source_file_text(self.ast, file);
        if let Some(static_text) = text.as_static() {
            self.current_text_cache.set((file, static_text));
        }
        text
    }

    /// Go `p.currentSourceFile.ECMALineMap()`.
    // PERF: a transformed SourceFile is a synthetic node with the text of its
    // most original parsed file. It reads the frozen line map of that file,
    // as `set_source_map_source` does. `source_file_ecma_line_map` of the
    // synthetic node would compute a new map for each file. The result is
    // cached for one file in `current_line_map_cache`.
    pub(crate) fn current_line_map(&self) -> Rc<[i32]> {
        let file = self.current_source_file;
        if let Some((cached_file, cached_line_map)) = &*self.current_line_map_cache.borrow()
            && *cached_file == file
            && file.is_some()
        {
            return Rc::clone(cached_line_map);
        }
        let mut line_source = file;
        if is_synthetic_node(file) {
            let original = self.current_source_file_original();
            if original.is_some()
                && !is_synthetic_node(original)
                && is_source_file(self.ast, original)
            {
                let text = source_file_text(self.ast, file);
                let original_text = source_file_text(self.ast, original);
                let same_text =
                    std::ptr::eq::<str>(&*text, &*original_text) || text == original_text;
                debug_assert!(
                    same_text,
                    "transformed SourceFile text differs from its original"
                );
                // Same line map only for the same text.
                if same_text {
                    line_source = original;
                }
            }
        }
        let line_map = source_file_ecma_line_map(self.ast, line_source);
        *self.current_line_map_cache.borrow_mut() = Some((file, Rc::clone(&line_map)));
        line_map
    }
}

/// The Printer state that the text-of-node workers read.
// PORT: Go reads `p.emitContext`, `p.currentSourceFile` and
// `p.Options.Target`. The name generator callback has no Printer (see
// `new_printer`), so the workers take this view.
#[derive(Clone, Copy)]
struct NodeTextState<'a> {
    emit_context: &'a EmitContext<'a>,
    current_source_file: Node,
    /// `emit_context.most_original(current_source_file)`.
    current_original: Node,
    skip_trivia_memo: &'a SkipTriviaMemo,
}

/// Go `emitContext.textSource[node]`, or nil.
// PERF: no hash lookup while the map is empty.
fn text_source_of(emit_context: &EmitContext, node: Node) -> Node {
    let text_source = emit_context.text_source.borrow();
    if text_source.is_empty() {
        return Node::NIL;
    }
    text_source.get(&node).copied().unwrap_or(Node::NIL)
}

// Go: printer/printer.go:196 getLiteralTextOfNode
// PORT: body of the Printer method as a free function over the Printer state
// it reads (`NodeTextState` and `p.nameGenerator`). The name generator
// callback runs it without the Printer. See `new_printer`.
// PERF: returns a Cow, borrowed where the text is a source slice or
// `node.text()`.
fn get_literal_text_of_node_worker<'a>(
    ast: &'a Ast,
    generator: &mut NameGenerator,
    state: NodeTextState<'_>,
    node: Node,
    source_file: Node,
    flags: GetLiteralTextFlags,
) -> Cow<'a, str> {
    let emit_context = state.emit_context;
    let mut flags = flags;
    if is_string_literal(ast, node) {
        let text_source_node = text_source_of(emit_context, node);
        if text_source_node.is_some() {
            let text: Cow<'a, str>;
            match text_source_node.kind(ast) {
                SyntaxKind::NumericLiteral => {
                    text = Cow::Borrowed(text_source_node.text(ast));
                }
                SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier => {
                    text = get_text_of_node_worker(ast, generator, state, text_source_node, false);
                }
                _ => {
                    return get_literal_text_of_node_worker(
                        ast,
                        generator,
                        state,
                        text_source_node,
                        get_source_file_of_node(ast, text_source_node),
                        flags,
                    );
                }
            }

            if flags.intersects(GetLiteralTextFlags::NEVER_ASCII_ESCAPE)
                || emit_context
                    .emit_flags(node)
                    .intersects(EmitFlags::NO_ASCII_ESCAPING)
            {
                return Cow::Owned(format!(
                    "\"{}\"",
                    escape_string(&text, QuoteChar::DOUBLE_QUOTE)
                ));
            } else {
                return Cow::Owned(format!(
                    "\"{}\"",
                    escape_non_ascii_string(&text, QuoteChar::DOUBLE_QUOTE)
                ));
            }
        }
    }
    // !!! Printer option to control whether to terminate unterminated literals
    if emit_context
        .emit_flags(node)
        .intersects(EmitFlags::NO_ASCII_ESCAPING)
    {
        flags |= GetLiteralTextFlags::NEVER_ASCII_ESCAPE;
    }
    // Go: core.Coalesce(sourceFile, p.currentSourceFile)
    let source_file = if source_file.is_some() {
        source_file
    } else {
        state.current_source_file
    };
    get_literal_text_cow(ast, node, source_file, flags, state.skip_trivia_memo)
}

// Go: printer/printer.go:230 getTextOfNode
// PORT: free function form of the Printer method. See
// `get_literal_text_of_node_worker`.
// `Printer::write_factory_name_text` takes the `node.Text()` return of the
// Identifier arm for a factory name. It uses the same two tests
// (`has_auto_generate_info` and `can_use_source_file`). A change to this
// function must change it too.
fn get_text_of_node_worker<'a>(
    ast: &'a Ast,
    generator: &mut NameGenerator,
    state: NodeTextState<'_>,
    node: Node,
    include_trivia: bool,
) -> Cow<'a, str> {
    let emit_context = state.emit_context;
    // PERF: printfast1. Go reads `node.Kind` for `IsMemberName`,
    // `IsStringLiteral` and the switch. A factory node reads its kind in
    // the synthetic arena, so the port reads it once.
    let kind = node.kind(ast);
    if matches!(kind, SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier)
        && emit_context.has_auto_generate_info(node)
    {
        return Cow::Owned(generator.generate_name(node));
    }

    if kind == SyntaxKind::StringLiteral {
        let text_source_node = text_source_of(emit_context, node);
        if text_source_node.is_some() {
            return get_text_of_node_worker(
                ast,
                generator,
                state,
                text_source_node,
                include_trivia,
            );
        }
    }

    let current_source_file = state.current_source_file;

    match kind {
        SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier => {
            if !can_use_source_file(ast, current_source_file, node)
                || get_source_file_of_node(ast, node) != state.current_original
            {
                return Cow::Borrowed(node.text(ast));
            }
        }
        SyntaxKind::StringLiteral
        | SyntaxKind::NumericLiteral
        | SyntaxKind::BigIntLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral
        | SyntaxKind::TemplateHead
        | SyntaxKind::TemplateMiddle
        | SyntaxKind::TemplateTail => {
            return get_literal_text_of_node_worker(
                ast,
                generator,
                state,
                node,
                Node::NIL, /*sourceFile*/
                GetLiteralTextFlags::NONE,
            );
        }
        kind => panic!("unexpected node: {}", kind_string(kind)),
    }
    source_text_of_node_cow(
        ast,
        current_source_file,
        node,
        include_trivia,
        state.skip_trivia_memo,
    )
}

/// Go `canUseSourceFile` of `getTextOfNode` (printer.go:241): the text of
/// `node` can come from `current_source_file`. `get_text_of_node_worker`
/// and `Printer::write_factory_name_text` both use it.
pub(crate) fn can_use_source_file(ast: &Ast, current_source_file: Node, node: Node) -> bool {
    current_source_file.is_some() && node.parent(ast).is_some() && !node_is_synthesized(ast, node)
}

/// Go `scanner.GetSourceTextOfNodeFromSourceFile` that borrows the source
/// slice. The missing-node and JSDoc cases use the String form.
// PERF: no new String for the common case.
// PORT: the JSDoc test is a cheap superset of the private scanner
// `isJSDocTypeExpressionOrChild` (tsgo#4839). The String form makes the exact
// check and strips the ` * ` line prefixes of a JSDoc type.
fn source_text_of_node_cow<'a>(
    ast: &'a Ast,
    source_file: Node,
    node: Node,
    include_trivia: bool,
    skip_trivia_memo: &SkipTriviaMemo,
) -> Cow<'a, str> {
    if node_is_missing(ast, node)
        || is_js_doc_type_expression(ast, node)
        || node.flags(ast).intersects(NodeFlags::JS_DOC)
    {
        return Cow::Owned(get_source_text_of_node_from_source_file(
            ast,
            source_file,
            node,
            include_trivia,
        ));
    }
    let text = source_file_text(ast, source_file);
    let pos = if include_trivia {
        node.pos(ast)
    } else {
        skip_trivia_memo.skip_trivia(ast, source_file, node.pos(ast))
    };
    let range = pos as usize..node.end(ast) as usize;
    // A shared text is not `'static` (`FileText`).
    match text.as_static() {
        Some(text) => Cow::Borrowed(&text[range]),
        None => Cow::Owned(text[range].to_string()),
    }
}

/// Go `getLiteralText` (printer/utilities.go) that borrows where the result
/// is a source slice or `node.text()`. Other cases call `get_literal_text`.
// PERF: no new String for the common literal cases.
fn get_literal_text_cow<'a>(
    ast: &'a Ast,
    node: Node,
    source_file: Node,
    flags: GetLiteralTextFlags,
    skip_trivia_memo: &SkipTriviaMemo,
) -> Cow<'a, str> {
    let text = if source_file.is_some() && can_use_original_text(ast, node, flags) {
        source_text_of_node_cow(
            ast,
            source_file,
            node,
            false, /*includeTrivia*/
            skip_trivia_memo,
        )
    } else if matches!(
        node.kind(ast),
        SyntaxKind::NumericLiteral | SyntaxKind::BigIntLiteral
    ) {
        Cow::Borrowed(node.text(ast))
    } else {
        return Cow::Owned(get_literal_text(ast, node, source_file, flags));
    };
    debug_assert_eq!(&*text, &*get_literal_text(ast, node, source_file, flags));
    text
}

// Go: printer/utilities.go:199 canUseOriginalText
// PORT: a copy of the private `can_use_original_text` in utilities.rs, for
// `get_literal_text_cow`. Keep the two the same. The debug_assert in
// `get_literal_text_cow` checks the result against `get_literal_text`.
fn can_use_original_text(ast: &Ast, node: Node, flags: GetLiteralTextFlags) -> bool {
    // A synthetic node has no original text, nor does a node without a parent as we would be unable to find the
    // containing SourceFile. We also cannot use the original text if the literal was unterminated and the caller has
    // requested proper termination of unterminated literals
    if node_is_synthesized(ast, node)
        || node.parent(ast).is_nil()
        || flags.intersects(GetLiteralTextFlags::TERMINATE_UNTERMINATED_LITERALS)
            && is_unterminated_literal(ast, node)
    {
        return false;
    }

    if node.kind(ast) == SyntaxKind::NumericLiteral {
        let token_flags = node.token_flags(ast);
        // For a numeric literal, we cannot use the original text if the original text was an invalid literal
        if token_flags.intersects(TokenFlags::IS_INVALID) {
            return false;
        }
        // We also cannot use the original text if the literal contains numeric separators, but numeric separators
        // are not permitted
        if token_flags.intersects(TokenFlags::CONTAINS_SEPARATOR) {
            return false;
        }
    }

    // Finally, we do not use the original text of a BigInt literal
    node.kind(ast) != SyntaxKind::BigIntLiteral
}

//
// Low-level writing
//

// Go: printer/printer.go:268 WriteKind
int_enum!(WriteKind, i32 {
    NONE = 0; // WriteKindNone
    KEYWORD = 1; // WriteKindKeyword
    OPERATOR = 2; // WriteKindOperator
    PUNCTUATION = 3; // WriteKindPunctuation
    STRING_LITERAL = 4; // WriteKindStringLiteral
    PARAMETER = 5; // WriteKindParameter
    PROPERTY = 6; // WriteKindProperty
    COMMENT = 7; // WriteKindComment
    LITERAL = 8; // WriteKindLiteral
});
