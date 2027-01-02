//! Go `ast/symbol.go`, `ast/diagnostic.go`, `ast/precedence.go`,
//! `ast/modifierflags.go`, `ast/flow.go`, `ast/checkflags.go`,
//! `ast/symbolflags.go`, `ast/functionflags.go`, `ast/positionmap.go` and
//! `ast/ids.go` (functions and non-flag types only; the flag consts live in
//! `crate::flags`).

use crate::prelude::*;

// ---------------------------------------------------------------------------
// symbol.go
// ---------------------------------------------------------------------------

// Go: ast/symbol.go:128 GetSourceFileOfSymbol (ts#64518)
// GetSourceFileOfSymbol returns the owning file of a published binder symbol, or
// nil for a non-file-owned symbol, even if it borrows declarations from a file.
// Ownership recovery walks only the first declaration's AST parents.
// PORT: Go reads `symbol.Parent` directly; here the arena that owns the
// symbol is passed in. The result is the SourceFile node (`Node::NIL` for
// Go nil).
#[must_use]
// PORT: each Go `debug.Assert` that fails latches an internal error and
// gives nil, as Go stops there.
pub fn get_source_file_of_symbol(ast: &Ast, symbols: &SymbolArena, symbol: SymbolId) -> Node {
    if symbol.is_nil() {
        ast.fail("Expected a symbol");
        return Node::NIL;
    }
    let mut s = symbols.sym(symbol);
    if s.flags.intersects(SymbolFlags::TRANSIENT) {
        return Node::NIL;
    }
    if s.declarations.is_empty() {
        // A class's implicit prototype has no declaration of its own.
        if !s.flags.intersects(SymbolFlags::PROTOTYPE) {
            ast.fail("File-bound symbol has no declarations");
            return Node::NIL;
        }
        if !(s.parent.is_some() && symbols.sym(s.parent).flags.intersects(SymbolFlags::CLASS)) {
            ast.fail("Prototype has no declaring class");
            return Node::NIL;
        }
        s = symbols.sym(s.parent);
        if s.flags.intersects(SymbolFlags::TRANSIENT) {
            ast.fail("Prototype parent is not file-bound");
            return Node::NIL;
        }
    }
    let Some(&declaration) = s.declarations.first() else {
        ast.fail("Prototype parent has no declarations");
        return Node::NIL;
    };
    let file = get_source_file_of_node(ast, declaration);
    ast.ensure(file.is_some(), "File-bound declaration has no source file");
    file
}

impl Symbol {
    // Go: ast/symbol.go:146 IsExternalModule
    #[must_use]
    pub fn is_external_module(&self, ast: &Ast) -> bool {
        self.flags.intersects(SymbolFlags::MODULE)
            && is_ambient_module_symbol_name(ast.names.text(&self.name))
    }

    // Go: ast/symbol.go:150 IsStatic
    #[must_use]
    pub fn is_static(&self, ast: &Ast) -> bool {
        if self.value_declaration.is_nil() {
            return false;
        }
        let modifier_flags = self.value_declaration.modifier_flags(ast);
        modifier_flags.intersects(ModifierFlags::STATIC)
    }

    // Go: ast/symbol.go:159 CombinedLocalAndExportSymbolFlags
    // See comment on `declareModuleMember` in `binder.go`.
    // PORT: Go follows `s.ExportSymbol` directly; here the arena that owns the
    // export symbol is passed in.
    #[must_use]
    pub fn combined_local_and_export_symbol_flags(&self, symbols: &SymbolArena) -> SymbolFlags {
        if self.export_symbol.is_some() {
            return self.flags | symbols.sym(self.export_symbol).flags;
        }
        self.flags
    }
}

// PORT: Go uses the byte 0xFE, which is invalid UTF-8. A Rust `String` holds
// it in the port form of Go strings (see `scanner_util::UNIT_MARKER`):
// U+FDD0 + U+10F7FE, the invalid byte unit for 0xFE. Source text with the
// byte 0xFE has the same port form, so it names the same internal symbols as
// in Go, and a real U+FFFE char stays an ordinary char. Go byte checks such as
// `name[0] == '\xFE'` port to `name.starts_with(INTERNAL_SYMBOL_NAME_PREFIX)`.
pub const INTERNAL_SYMBOL_NAME_PREFIX: &str = "\u{FDD0}\u{10F7FE}"; // Invalid as IdentifierName

pub const INTERNAL_SYMBOL_NAME_CALL: &str = "\u{FDD0}\u{10F7FE}call"; // Call signatures
pub const INTERNAL_SYMBOL_NAME_CONSTRUCTOR: &str = "\u{FDD0}\u{10F7FE}constructor"; // Constructor implementations
pub const INTERNAL_SYMBOL_NAME_NEW: &str = "\u{FDD0}\u{10F7FE}new"; // Constructor signatures
pub const INTERNAL_SYMBOL_NAME_INDEX: &str = "\u{FDD0}\u{10F7FE}index"; // Index signatures
pub const INTERNAL_SYMBOL_NAME_EXPORT_STAR: &str = "\u{FDD0}\u{10F7FE}export"; // Module export * declarations
pub const INTERNAL_SYMBOL_NAME_GLOBAL: &str = "\u{FDD0}\u{10F7FE}global"; // Global self-reference
pub const INTERNAL_SYMBOL_NAME_MISSING: &str = "\u{FDD0}\u{10F7FE}missing"; // Indicates missing symbol
pub const INTERNAL_SYMBOL_NAME_TYPE: &str = "\u{FDD0}\u{10F7FE}type"; // Anonymous type literal symbol
pub const INTERNAL_SYMBOL_NAME_OBJECT: &str = "\u{FDD0}\u{10F7FE}object"; // Anonymous object literal declaration
pub const INTERNAL_SYMBOL_NAME_CLASS: &str = "\u{FDD0}\u{10F7FE}class"; // Unnamed class expression
pub const INTERNAL_SYMBOL_NAME_FUNCTION: &str = "\u{FDD0}\u{10F7FE}function"; // Unnamed function expression
pub const INTERNAL_SYMBOL_NAME_COMPUTED: &str = "\u{FDD0}\u{10F7FE}computed"; // Computed property name declaration with dynamic name
pub const INTERNAL_SYMBOL_NAME_ASSIGNMENT_DECLARATION: &str = "\u{FDD0}\u{10F7FE}assignment"; // Assignment declarations
pub const INTERNAL_SYMBOL_NAME_INSTANTIATION_EXPRESSION: &str =
    "\u{FDD0}\u{10F7FE}instantiationExpression"; // Instantiation expressions
pub const INTERNAL_SYMBOL_NAME_IMPORT_ATTRIBUTES: &str = "\u{FDD0}\u{10F7FE}importAttributes";
pub const INTERNAL_SYMBOL_NAME_EXPORT_EQUALS: &str = "export="; // Export assignment symbol
pub const INTERNAL_SYMBOL_NAME_DEFAULT: &str = "default"; // Default export symbol (technically not wholly internal, but included here for usability)
pub const INTERNAL_SYMBOL_NAME_THIS: &str = "this";

// Go: ast/symbol.go:195 SymbolName
#[must_use]
pub fn symbol_name(ast: &Ast, symbols: &SymbolArena, symbol: SymbolId) -> String {
    symbol_name_str(ast, symbols, symbol).to_string()
}

/// `symbol_name` as the interned text, with no new String.
// PERF: printfast1. Go `SymbolName` returns a string header; callers that
// only read the text (the node builder's `len(ast.SymbolName(...))`) use
// this.
#[must_use]
pub fn symbol_name_str<'a>(ast: &'a Ast, symbols: &SymbolArena, symbol: SymbolId) -> &'a str {
    let s = symbols.sym(symbol);
    if s.value_declaration.is_some()
        && is_private_identifier_class_element_declaration(ast, s.value_declaration)
    {
        return s.value_declaration.name(ast).text(ast);
    }
    ast.names.text(&s.name)
}

// Go: ast/symbol.go:203 EscapeAllInternalSymbolNames
// EscapeAllInternalSymbolNames replaces internal symbol name markers ("\xFE") with "__".
// PORT: each byte 0xFE is the unit INTERNAL_SYMBOL_NAME_PREFIX in the port
// form. A plain text search could also match a U+FDD0 unit (U+FDD0 twice)
// followed by a real U+10F7FE char, so this reads the units.
#[must_use]
pub fn escape_all_internal_symbol_names(name: &str) -> String {
    if !contains_unit_marker(name) {
        return name.to_string();
    }
    let mut out = String::with_capacity(name.len());
    let mut i = 0usize;
    while i < name.len() {
        let (unit, size) = unit_at(name, i);
        // A unit is at least one byte and ends on a char boundary.
        let next = i.saturating_add(size.max(1));
        if unit == TextUnit::InvalidByte(0xFE) {
            out.push_str("__");
        } else {
            out.push_str(name.get(i..next).unwrap_or_default());
        }
        i = next;
    }
    out
}

// Go: ast/symbol.go:207 EscapeInternalSymbolName
// PORT: Go `strings.CutPrefix(name, "\xFE")` reads the first Go byte. The
// byte 0xFE is the unit `INTERNAL_SYMBOL_NAME_PREFIX` in the port form.
#[must_use]
pub fn escape_internal_symbol_name(name: &str) -> String {
    if let Some(rest) = name.strip_prefix(INTERNAL_SYMBOL_NAME_PREFIX) {
        return format!("__{rest}");
    }
    name.to_string()
}

// Go: ast/symbol.go:218 EscapeSymbolName
// EscapeSymbolName converts a binder symbol name into its escaped "__String"
// form. Internal names (prefixed with the "\xFE" sentinel) become "__"-prefixed,
// and user names that already begin with "__" gain an extra leading underscore
// so they can be distinguished from internal names.
#[must_use]
pub fn escape_symbol_name(name: &str) -> String {
    if let Some(rest) = name.strip_prefix(INTERNAL_SYMBOL_NAME_PREFIX) {
        return format!("__{rest}");
    }
    if name.starts_with("__") {
        return format!("_{name}");
    }
    name.to_string()
}

// ---------------------------------------------------------------------------
// diagnostic.go
// ---------------------------------------------------------------------------

/// Go `ast.RepopulateDiagnosticKind`: the kind of repopulation for a
/// diagnostic chain entry.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct RepopulateDiagnosticKind(pub i32);

impl RepopulateDiagnosticKind {
    pub const MODULE_NOT_FOUND: Self = Self(2); // RepopulateModuleNotFound
}

/// Go `ast.RepopulateDiagnosticInfo`. It stores information needed to
/// recompute a diagnostic chain entry during incremental builds when the
/// program state may have changed.
/// PORT: Go `core.ResolutionMode` is an alias of `core.ModuleKind`.
#[derive(Clone, Debug, Default)]
pub struct RepopulateDiagnosticInfo {
    pub kind: RepopulateDiagnosticKind,
    pub module_reference: String,
    pub mode: ModuleKind,
    pub package_name: String,
}

// PORT: `core::Diagnostic` has no `messageKey` field. The message key is
// always `message.key()`.
impl Diagnostic {
    // Go: ast/diagnostic.go:58 File
    #[must_use]
    pub fn file(&self) -> Node {
        self.file
    }

    // Go: ast/diagnostic.go:59 Pos
    #[must_use]
    pub fn pos(&self) -> i32 {
        self.pos
    }

    // Go: ast/diagnostic.go:60 End
    #[must_use]
    pub fn end(&self) -> i32 {
        self.end
    }

    // Go: ast/diagnostic.go:61 Len
    /// Saturates as `TextRange::len` does.
    #[must_use]
    pub fn len(&self) -> i32 {
        self.end.saturating_sub(self.pos)
    }

    // Go: ast/diagnostic.go:62 Loc
    #[must_use]
    pub fn loc(&self) -> TextRange {
        TextRange::new(self.pos, self.end)
    }

    // Go: ast/diagnostic.go:63 Code
    #[must_use]
    pub fn code(&self) -> i32 {
        self.code
    }

    // Go: ast/diagnostic.go:64 Category
    #[must_use]
    pub fn category(&self) -> crate::diagnostics::Category {
        self.category
    }

    // Go: ast/diagnostic.go:65 Source (tsgo#4712)
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    // Go: ast/diagnostic.go:66 MessageText (tsgo#4712)
    #[must_use]
    pub fn message_text(&self) -> &str {
        &self.message_text
    }

    // Go: ast/diagnostic.go:67 MessageKey
    // PORT: a diagnostic with the Go nil message (`NIL_MESSAGE`) has the key
    // "", as in Go.
    #[must_use]
    pub fn message_key(&self) -> std::borrow::Cow<'static, str> {
        self.message.key()
    }

    // Go: ast/diagnostic.go:68 MessageArgs
    #[must_use]
    pub fn message_args(&self) -> &[String] {
        &self.message_args
    }

    // Go: ast/diagnostic.go:69 MessageChain
    #[must_use]
    pub fn message_chain(&self) -> &[Diagnostic] {
        &self.message_chain
    }

    // Go: ast/diagnostic.go:70 RelatedInformation
    #[must_use]
    pub fn related_information(&self) -> &[Diagnostic] {
        &self.related_information
    }

    // Go: ast/diagnostic.go:71 ReportsUnnecessary
    #[must_use]
    pub fn reports_unnecessary(&self) -> bool {
        self.reports_unnecessary
    }

    // Go: ast/diagnostic.go:72 ReportsDeprecated
    #[must_use]
    pub fn reports_deprecated(&self) -> bool {
        self.reports_deprecated
    }

    // Go: ast/diagnostic.go:74 RepopulateInfo
    #[must_use]
    pub fn repopulate_info(&self) -> Option<Rc<RepopulateDiagnosticInfo>> {
        self.repopulate_info.clone()
    }

    // Go: ast/diagnostic.go:76 SetFile
    pub fn set_file(&mut self, file: Node) {
        self.file = file;
    }

    // Go: ast/diagnostic.go:77 SetLocation
    pub fn set_location(&mut self, loc: TextRange) {
        self.pos = loc.pos();
        self.end = loc.end();
    }

    // Go: ast/diagnostic.go:78 SetCategory
    pub fn set_category(&mut self, category: crate::diagnostics::Category) {
        self.category = category;
    }

    // Go: ast/diagnostic.go:80 SetRepopulateInfo
    pub fn set_repopulate_info(&mut self, info: Option<Rc<RepopulateDiagnosticInfo>>) {
        self.repopulate_info = info;
    }

    // Go: ast/diagnostic.go:88 SetMessageChain
    // PORT: Go returns the receiver for chaining; this returns `&mut Self`.
    pub fn set_message_chain(&mut self, message_chain: Vec<Diagnostic>) -> &mut Self {
        self.message_chain = message_chain;
        self
    }

    // Go: ast/diagnostic.go:93 AddMessageChain
    pub fn add_message_chain(&mut self, message_chain: Option<Diagnostic>) -> &mut Self {
        if let Some(message_chain) = message_chain {
            self.message_chain.push(message_chain);
        }
        self
    }

    // Go: ast/diagnostic.go:100 SetRelatedInfo
    pub fn set_related_info(&mut self, related_information: Vec<Diagnostic>) -> &mut Self {
        self.related_information = related_information;
        self
    }

    // Go: ast/diagnostic.go:105 AddRelatedInfo
    pub fn add_related_info(&mut self, related_information: Option<Diagnostic>) -> &mut Self {
        if let Some(related_information) = related_information {
            self.related_information.push(related_information);
        }
        self
    }

    // Go: ast/diagnostic.go:112 Clone
    // PORT: Go `d.Clone()` is a shallow copy; use the derived `Clone::clone`.
    // Go shares the slices between the copies, but no Go caller mutates them
    // in place after cloning, so a deep clone behaves the same.

    // Go: ast/diagnostic.go:117 Localize
    // PORT: a port diagnostic has its message from the start, so the Go
    // `d.messageKey` is read only for the Go nil message (`NIL_MESSAGE`, with
    // the key ""), and Go panics there as it does here.
    // PORT: Go returns the message text when `d.message == nil`. Go sets the
    // text only on a diagnostic with a nil message (`NewExternalDiagnostic`),
    // so the text alone decides.
    // PORT: Go takes the locale; the messages are English only (DEL-007,
    // D-045), so this is Go's `Localize(locale.Default)`.
    /// The message of the diagnostic with its arguments.
    ///
    /// # Errors
    ///
    /// Where Go panics: the nil message with no text, whose key "" names no
    /// message, or a placeholder past the arguments
    /// (`diagnostics::text::message_or_key_text`). A renderer latches it on
    /// the program's budget.
    pub fn formatted_text(&self) -> Result<String, submilli_tsc_core::failure::InternalError> {
        if !self.message_text.is_empty() {
            return Ok(self.message_text.clone());
        }
        let message = (!is_nil_message(self.message)).then_some(self.message);
        // The key goes only with the nil message: a catalog message makes
        // its key on demand (`Message::key`).
        let key = if message.is_some() {
            std::borrow::Cow::Borrowed("")
        } else {
            self.message_key()
        };
        crate::diagnostics::text::message_or_key_text(message, &key, &self.message_args)
    }

    /// `formatted_text`, or "" with its internal error latched on `ast`'s
    /// budget (`Ast::fail`), for a renderer whose program then publishes
    /// nothing.
    #[must_use]
    pub fn formatted_text_or_fail(&self, ast: &Ast) -> String {
        self.formatted_text().unwrap_or_else(|error| {
            ast.fail(error.message().to_owned());
            String::new()
        })
    }

    // Go: ast/diagnostic.go:125 String
    // For debugging only.
    // PORT: as `formatted_text`, the text alone decides. For the Go nil message
    // with no text, Go panics on the unknown key ""; this returns "".
    #[must_use]
    pub fn string(&self) -> String {
        if !self.message_text.is_empty() {
            return self.message_text.clone();
        }
        // A placeholder past the arguments (Go panics): the message text, for
        // this debugging string.
        format_message(self.message, &self.message_args)
            .unwrap_or_else(|| self.message.text().to_string())
    }
}

/// The Go nil `*diagnostics.Message` of a diagnostic: `NewExternalDiagnostic`
/// makes one (tsgo#4712).
// PORT: `core::Diagnostic.message` is `&'static Message`, so the nil message
// is this empty one. Its key is "" and its code 0; the diagnostic keeps its
// own code and category.
pub static NIL_MESSAGE: &crate::diagnostics::Message = &crate::diagnostics::Message::new(
    0,
    crate::diagnostics::Category::Error,
    "",
    "",
    false,
    false,
    false,
);

/// True for the Go nil message, `NIL_MESSAGE`.
#[must_use]
pub fn is_nil_message(message: &'static crate::diagnostics::Message) -> bool {
    std::ptr::eq(message, NIL_MESSAGE)
}

// Go: diagnostics/diagnostics.go:129 Format
// PORT: also Go `diagnostics.Localize` with the default locale; the port has
// only the English messages. `Message::format` replaces the placeholders.
// Go panics on a bad placeholder (one past the arguments); here that is
// `None`.
pub fn format_message(
    message: &'static crate::diagnostics::Message,
    args: &[String],
) -> Option<String> {
    // Replace invalid UTF-8 with Unicode replacement character
    // PORT: each arg is the port form of a Go string (see
    // `scanner_util::UNIT_MARKER`), so only an arg with a marker can
    // hold invalid bytes.
    let valid: Vec<String>;
    let args = if args.iter().any(|arg| contains_unit_marker(arg)) {
        valid = args
            .iter()
            .map(|arg| bytes_to_valid_utf8(arg).into_owned())
            .collect();
        &valid[..]
    } else {
        args
    };
    message.format(args).ok()
}

// Go: ast/diagnostic.go:218 NewDiagnostic
#[must_use]
pub fn new_diagnostic(
    file: Node,
    loc: TextRange,
    message: &'static crate::diagnostics::Message,
    args: Vec<String>,
) -> Diagnostic {
    Diagnostic {
        file,
        pos: loc.pos(),
        end: loc.end(),
        code: message.code().cast_signed(),
        category: message.category(),
        source: String::new(),
        message,
        message_text: String::new(),
        message_args: args,
        message_chain: Vec::new(),
        related_information: Vec::new(),
        reports_unnecessary: message.reports_unnecessary(),
        reports_deprecated: message.reports_deprecated(),
        repopulate_info: None,
        // SUBMILLI INTERVENTION (D-906): no row's; Go: ast/diagnostic.go:NewDiagnostic.
        submilli_rule: None,
        is_of_an_empty_array: false,
    }
}

// Go: ast/diagnostic.go:232 NewDiagnosticChain
#[must_use]
pub fn new_diagnostic_chain(
    chain: Option<Diagnostic>,
    message: &'static crate::diagnostics::Message,
    args: Vec<String>,
) -> Diagnostic {
    if let Some(chain) = chain {
        let related_information = chain.related_information.clone();
        let mut result = new_diagnostic(chain.file, chain.loc(), message, args);
        result
            .add_message_chain(Some(chain))
            .set_related_info(related_information);
        return result;
    }
    new_diagnostic(Node::NIL, TextRange::new(0, 0), message, args)
}

// Go: ast/diagnostic.go:239 NewCompilerDiagnostic
// PORT: Go `core.UndefinedTextRange()` is `TextRange{-1, -1}`.
#[must_use]
pub fn new_compiler_diagnostic(
    message: &'static crate::diagnostics::Message,
    args: Vec<String>,
) -> Diagnostic {
    new_diagnostic(Node::NIL, TextRange::new(-1, -1), message, args)
}

// Go: ast/diagnostic.go:247 NewExternalDiagnostic (tsgo#4712)
// NewExternalDiagnostic creates a diagnostic reported by an external source such as a content mapper.
// The message text is already localized (the external source owns localization) and the code is shown
// with the given source prefix (e.g. "vue") instead of "TS". The location refers to the file's original,
// untransformed content.
// PORT: Go `file *SourceFile` is the SourceFile node (nil is `Node::NIL`).
// The Go nil message is `NIL_MESSAGE`.
#[must_use]
pub fn new_external_diagnostic(
    file: Node,
    loc: TextRange,
    source: &str,
    category: crate::diagnostics::Category,
    code: i32,
    message_text: &str,
) -> Diagnostic {
    Diagnostic {
        file,
        pos: loc.pos(),
        end: loc.end(),
        code,
        category,
        source: source.to_string(),
        message: NIL_MESSAGE,
        message_text: message_text.to_string(),
        message_args: Vec::new(),
        message_chain: Vec::new(),
        related_information: Vec::new(),
        reports_unnecessary: false,
        reports_deprecated: false,
        repopulate_info: None,
        // SUBMILLI INTERVENTION (D-906): no row's; Go: ast/diagnostic.go:NewExternalDiagnostic.
        submilli_rule: None,
        is_of_an_empty_array: false,
    }
}

/// Go `ast.DiagnosticsCollection`. The mutex is dropped (single thread).
/// PORT: Go keeps `*Diagnostic` pointers in the file lists and the location
/// index, and `Add` and `Lookup` return the stored pointer, which callers
/// change later (for example, they add related information). Here the
/// collection owns each stored diagnostic in `diagnostics`, the lists and the
/// index hold its position there, and `add` and `lookup` return
/// `&mut Diagnostic`.
/// PORT: `file_diagnostics` is an `IndexMap` so `get_diagnostics` sees a
/// deterministic order before its sort. Go map order is random there.
/// Go keys the file lists and the location index by `file.Path()`
/// (tsgo#4901), so a replaced SourceFile of the same path shares its list.
/// Here the key is the file name: one program has one file name per path, so
/// the lists are the same.
#[derive(Clone, Debug, Default)]
pub struct DiagnosticsCollection {
    pub count: i32,
    diagnostics: Vec<Diagnostic>,
    file_diagnostics: IndexMap<Name, Vec<usize>>,
    file_diagnostics_sorted: FxHashSet<Name>,
    non_file_diagnostics: Vec<usize>,
    non_file_diagnostics_sorted: bool,
    // #4825: the stored diagnostics by location, for the `add` dedup.
    diagnostic_index: FxHashMap<DiagnosticLocationKey, usize>,
    diagnostic_collisions: FxHashMap<DiagnosticLocationKey, Vec<usize>>,
}

impl DiagnosticsCollection {
    // Go: ast/diagnostic.go:269 Add
    // #4825: returns the stored diagnostic: an equal one that is already
    // stored, or `diagnostic`.
    /// # Errors
    ///
    /// `diagnostic`, unstored, with an internal error latched, when the
    /// equal diagnostic that the index names is not stored.
    pub fn add(
        &mut self,
        ast: &Ast,
        diagnostic: Diagnostic,
    ) -> Result<&mut Diagnostic, Diagnostic> {
        let key = get_diagnostic_location_key(ast, &diagnostic);
        if let Some(existing) = self.find_equal(ast, key, &diagnostic) {
            return self.diagnostics.get_mut(existing).ok_or_else(|| {
                ast.fail("a diagnostic index names no stored diagnostic");
                diagnostic
            });
        }
        let id = self.diagnostics.len();
        match self.diagnostic_index.entry(key) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(id);
            }
            std::collections::hash_map::Entry::Occupied(_) => {
                self.diagnostic_collisions.entry(key).or_default().push(id);
            }
        }

        self.count = self.count.saturating_add(1);

        if diagnostic.file().is_some() {
            // The key path is the file name (`get_diagnostic_path_name`).
            let path = key.path;
            let ids = self.file_diagnostics.entry(path).or_default();
            // PORT: Go sorts the file's list again at the next read, after any
            // one. A sorted list stays so with one that comes last, as most
            // do, and the sort is stable, so the order is the same (I-493).
            let stays_sorted = ids.last().is_some_and(|last| {
                self.file_diagnostics_sorted.contains(&path)
                    && self.diagnostics.get(*last).is_some_and(|last| {
                        let path = |d: &Diagnostic| get_diagnostic_path(ast, d);
                        compare_diagnostics_by(last, &diagnostic, &path) <= 0
                    })
            });
            ids.push(id);
            if !stays_sorted {
                self.file_diagnostics_sorted.remove(&path);
            }
        } else {
            self.non_file_diagnostics.push(id);
            self.non_file_diagnostics_sorted = false;
        }
        Ok(self.diagnostics.push_mut(diagnostic))
    }

    // The equal-diagnostic search at the start of Go `Add` (#4825).
    // PORT: split out so `add` can return the stored entry after the search
    // borrows end.
    fn find_equal(
        &self,
        ast: &Ast,
        key: DiagnosticLocationKey,
        diagnostic: &Diagnostic,
    ) -> Option<usize> {
        let path = |d: &Diagnostic| get_diagnostic_path(ast, d);
        let equal = |id: usize| {
            self.diagnostics
                .get(id)
                .is_some_and(|stored| equal_diagnostics_by(stored, diagnostic, &path))
        };
        let existing = *self.diagnostic_index.get(&key)?;
        if equal(existing) {
            return Some(existing);
        }
        let collisions = self.diagnostic_collisions.get(&key)?;
        ast.count_steps(collisions.len().saturating_mul(STEPS_PER_SORTED));
        collisions
            .iter()
            .copied()
            .find(|&collision| equal(collision))
    }

    // Go: ast/diagnostic.go:330 Lookup
    // PORT: returns the stored diagnostic (Go returns the pointer).
    // `diagnostic` can be a copy of a stored one, so its path is read as a
    // stored one's.
    pub fn lookup(&mut self, ast: &Ast, diagnostic: &Diagnostic) -> Option<&mut Diagnostic> {
        let diagnostics = if diagnostic.file().is_some() {
            self.get_diagnostics_for_file_locked(ast, get_diagnostic_path_name(ast, diagnostic))
        } else {
            self.get_global_diagnostics_locked(ast)
        };
        let path = |d: &Diagnostic| get_diagnostic_path(ast, d);
        // An id of the lists names a stored diagnostic (`add`).
        let compare = |id: usize| {
            self.diagnostics.get(id).map_or(0, |stored| {
                compare_diagnostics_by(stored, diagnostic, &path)
            })
        };
        // Go slices.BinarySearchFunc: the first index where cmp >= 0.
        let i = diagnostics.partition_point(|&d| compare(d) < 0);
        let found = diagnostics.get(i).copied().filter(|&id| compare(id) == 0)?;
        self.diagnostics.get_mut(found)
    }

    // Go: ast/diagnostic.go:346 GetGlobalDiagnostics
    pub fn get_global_diagnostics(&mut self, ast: &Ast) -> Vec<Diagnostic> {
        let ids = self.get_global_diagnostics_locked(ast);
        self.stored(&ids)
    }

    /// The stored diagnostics of `ids`, in order.
    fn stored(&self, ids: &[usize]) -> Vec<Diagnostic> {
        ids.iter()
            .filter_map(|&id| self.diagnostics.get(id).cloned())
            .collect()
    }

    // Go: ast/diagnostic.go:353 getGlobalDiagnosticsLocked
    // PORT: returns positions in `diagnostics` (Go returns the pointers).
    fn get_global_diagnostics_locked(&mut self, ast: &Ast) -> Vec<usize> {
        if !self.non_file_diagnostics_sorted {
            // Go: ast/diagnostic.go:355 slices.SortStableFunc(c.nonFileDiagnostics, CompareDiagnostics)
            sort_diagnostic_ids(ast, &mut self.non_file_diagnostics, &self.diagnostics);
            self.non_file_diagnostics_sorted = true;
        }
        self.non_file_diagnostics.clone()
    }

    // Go: ast/diagnostic.go:361 GetDiagnosticsForFile
    // #4825: takes the source file, not its name.
    pub fn get_diagnostics_for_file(&mut self, ast: &Ast, file: Node) -> Vec<Diagnostic> {
        self.get_diagnostics_for_file_name(ast, source_file_name(ast, file))
    }

    /// `get_diagnostics_for_file` for the file named `name` (see
    /// `file_names`).
    pub fn get_diagnostics_for_file_name(&mut self, ast: &Ast, name: Name) -> Vec<Diagnostic> {
        let ids = self.get_diagnostics_for_file_locked(ast, name);
        self.stored(&ids)
    }

    /// The names of the files that have diagnostics (Go `fileDiagnostics`
    /// keys), in the order of their first diagnostic.
    pub fn file_names(&self) -> impl Iterator<Item = Name> + '_ {
        self.file_diagnostics.keys().copied()
    }

    // Go: ast/diagnostic.go:368 getDiagnosticsForFileLocked
    // PORT: returns positions in `diagnostics` (Go returns the pointers).
    // Takes the file name, the key of the lists.
    fn get_diagnostics_for_file_locked(&mut self, ast: &Ast, path: Name) -> Vec<usize> {
        if !self.file_diagnostics_sorted.contains(&path) {
            if let Some(ids) = self.file_diagnostics.get_mut(&path) {
                // (A sort's comparisons each read two paths and two places.)
                ast.count_steps(ids.len().saturating_mul(STEPS_PER_SORTED));
                // Go: ast/diagnostic.go:371 slices.SortStableFunc(c.fileDiagnostics[path], CompareDiagnostics)
                sort_diagnostic_ids(ast, ids, &self.diagnostics);
            }
            self.file_diagnostics_sorted.insert(path);
        }
        self.file_diagnostics
            .get(&path)
            .cloned()
            .unwrap_or_default()
    }

    // Go: ast/diagnostic.go:377 GetDiagnostics
    #[must_use]
    pub fn get_diagnostics(&self, ast: &Ast) -> Vec<Diagnostic> {
        let mut diagnostics: Vec<Diagnostic> =
            Vec::with_capacity(usize::try_from(self.count).unwrap_or_default());
        let lists =
            std::iter::once(&self.non_file_diagnostics).chain(self.file_diagnostics.values());
        for ids in lists {
            diagnostics.extend(self.stored(ids));
        }
        // Go: ast/diagnostic.go:386 slices.SortFunc(diagnostics, CompareDiagnostics)
        let path = |d: &Diagnostic| get_diagnostic_path(ast, d);
        crate::gostd::slices::sort_func(&mut diagnostics, |a, b| {
            compare_diagnostics_by(a, b, &path)
        });
        diagnostics
    }
}

/// The steps of work of each diagnostic that a sort of a file's orders.
const STEPS_PER_SORTED: usize = 128;

// Go `slices.SortStableFunc(list, CompareDiagnostics)` on a list of
// positions in `diagnostics`.
fn sort_diagnostic_ids(ast: &Ast, ids: &mut [usize], diagnostics: &[Diagnostic]) {
    let path = |d: &Diagnostic| get_diagnostic_path(ast, d);
    // An id of the lists names a stored diagnostic (`add`).
    crate::gostd::slices::sort_stable_func(ids, |&a, &b| {
        match (diagnostics.get(a), diagnostics.get(b)) {
            (Some(a), Some(b)) => compare_diagnostics_by(a, b, &path),
            _ => 0,
        }
    });
}

// Go: ast/diagnostic.go:312 diagnosticLocationKey (#4825)
// PORT: `path` is the file name (see `DiagnosticsCollection`). Go `loc` is
// `pos` and `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct DiagnosticLocationKey {
    path: Name,
    pos: i32,
    end: i32,
    code: i32,
}

// Go: ast/diagnostic.go:318 getDiagnosticLocationKey (#4825)
// PORT: `get_diagnostic_path_name` is the Go path part: the file name, or ""
// when there is no file.
fn get_diagnostic_location_key(ast: &Ast, diagnostic: &Diagnostic) -> DiagnosticLocationKey {
    DiagnosticLocationKey {
        path: get_diagnostic_path_name(ast, diagnostic),
        pos: diagnostic.pos(),
        end: diagnostic.end(),
        code: diagnostic.code(),
    }
}

// Go: ast/diagnostic.go:390 getDiagnosticPath
#[must_use]
pub fn get_diagnostic_path<'a>(ast: &'a Ast, d: &Diagnostic) -> &'a str {
    ast.names.text(&get_diagnostic_path_name(ast, d))
}

/// `get_diagnostic_path` as the `Name`, which `DiagnosticsCollection` keeps
/// its lists by: a `Program` holds a collection, so it cannot hold a text that
/// borrows the `Ast` of that `Program`.
#[must_use]
pub fn get_diagnostic_path_name(ast: &Ast, d: &Diagnostic) -> Name {
    if d.file().is_some() {
        return source_file_name(ast, d.file());
    }
    Name::default()
}

// Go: ast/diagnostic.go:397 EqualDiagnostics
#[must_use]
pub fn equal_diagnostics(ast: &Ast, d1: &Diagnostic, d2: &Diagnostic) -> bool {
    equal_diagnostics_by(d1, d2, &|d| get_diagnostic_path(ast, d))
}

/// `equal_diagnostics` with Go `getDiagnosticPath` read by `path`
/// (`DiagnosticsCollection` closes over the `Ast`).
fn equal_diagnostics_by<'p, P: Fn(&Diagnostic) -> &'p str>(
    d1: &Diagnostic,
    d2: &Diagnostic,
    path: &P,
) -> bool {
    if std::ptr::eq(d1, d2) {
        return true;
    }
    equal_diagnostics_no_related_info_by(d1, d2, path)
        && d1.related_information().len() == d2.related_information().len()
        && d1
            .related_information()
            .iter()
            .zip(d2.related_information())
            .all(|(a, b)| equal_diagnostics_by(a, b, path))
}

// Go: ast/diagnostic.go:405 EqualDiagnosticsNoRelatedInfo
#[must_use]
pub fn equal_diagnostics_no_related_info(ast: &Ast, d1: &Diagnostic, d2: &Diagnostic) -> bool {
    equal_diagnostics_no_related_info_by(d1, d2, &|d| get_diagnostic_path(ast, d))
}

/// `equal_diagnostics_no_related_info` with Go `getDiagnosticPath` read by
/// `path`.
fn equal_diagnostics_no_related_info_by<'p, P: Fn(&Diagnostic) -> &'p str>(
    d1: &Diagnostic,
    d2: &Diagnostic,
    path: &P,
) -> bool {
    if std::ptr::eq(d1, d2) {
        return true;
    }
    path(d1) == path(d2) && equal_diagnostics_no_related_info_after_path(d1, d2)
}

/// `equal_diagnostics_no_related_info` of two diagnostics whose paths
/// (`get_diagnostic_path`) are equal: the checks after the path.
/// `program::sort_and_deduplicate_diagnostics` reads each file name once.
#[must_use]
pub fn equal_diagnostics_no_related_info_after_path(d1: &Diagnostic, d2: &Diagnostic) -> bool {
    d1.pos() == d2.pos()
        && d1.end() == d2.end()
        && d1.code() == d2.code()
        // tsgo#4712
        && d1.category() == d2.category()
        && d1.source() == d2.source()
        // #4825
        // PORT: the arguments before the message: what differs is found sooner.
        && d1.message_args() == d2.message_args()
        && get_diagnostic_message_identity(d1) == get_diagnostic_message_identity(d2)
        && d1.message_chain().len() == d2.message_chain().len()
        && d1
            .message_chain()
            .iter()
            .zip(d2.message_chain())
            .all(|(a, b)| equal_message_chain(a, b))
}

// Go: ast/diagnostic.go:419 getDiagnosticMessageIdentity (#4825, tsgo#4712)
// PORT: a port diagnostic has its message, or `NIL_MESSAGE` for the Go nil
// message, whose text and key are both "". Go `message.String()` is the
// message text.
fn get_diagnostic_message_identity(diagnostic: &Diagnostic) -> std::borrow::Cow<'_, str> {
    if !diagnostic.message_text().is_empty() {
        return std::borrow::Cow::Borrowed(diagnostic.message_text());
    }
    if diagnostic.code() == -1 {
        return std::borrow::Cow::Borrowed(diagnostic.message.text());
    }
    diagnostic.message_key()
}

// Go: ast/diagnostic.go:429 equalMessageChain
fn equal_message_chain(c1: &Diagnostic, c2: &Diagnostic) -> bool {
    if std::ptr::eq(c1, c2) {
        return true;
    }
    c1.code() == c2.code()
        && c1.message_args() == c2.message_args()
        && c1.message_chain().len() == c2.message_chain().len()
        && c1
            .message_chain()
            .iter()
            .zip(c2.message_chain())
            .all(|(a, b)| equal_message_chain(a, b))
}

// Go `slices.Compare` / `strings.Compare` as -1, 0, 1.
fn ordering_to_int(ordering: std::cmp::Ordering) -> i32 {
    match ordering {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

// Go: ast/diagnostic.go:438 compareMessageChainSize
fn compare_message_chain_size(c1: &[Diagnostic], c2: &[Diagnostic]) -> i32 {
    let mut c = len_difference(c2.len(), c1.len());
    if c != 0 {
        return c;
    }
    for (d1, d2) in c1.iter().zip(c2) {
        c = compare_message_chain_size(d1.message_chain(), d2.message_chain());
        if c != 0 {
            return c;
        }
    }
    0
}

/// Go `len(a) - len(b)` as an `int`: the difference, which fits for the
/// lengths of a program's chains and lists (`i32` saturates otherwise, with
/// Go's sign).
fn len_difference(a: usize, b: usize) -> i32 {
    let len = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
    len(a).saturating_sub(len(b))
}

// Go: ast/diagnostic.go:452 compareMessageChainContent
// PORT: Go indexes `c2[i]` for each `i` of `c1`; the callers compared the
// chain sizes first (`compare_message_chain_size`), so they are equal.
fn compare_message_chain_content(c1: &[Diagnostic], c2: &[Diagnostic]) -> i32 {
    for (d1, d2) in c1.iter().zip(c2) {
        let mut c = ordering_to_int(compare_text_bytes_slices(
            d1.message_args(),
            d2.message_args(),
        ));
        if c != 0 {
            return c;
        }
        // PORT: Go checks `!= nil`; an empty chain recurses over nothing and
        // returns 0, so `!is_empty()` is equivalent.
        if !d1.message_chain().is_empty() {
            c = compare_message_chain_content(d1.message_chain(), d2.message_chain());
            if c != 0 {
                return c;
            }
        }
    }
    0
}

// Go: ast/diagnostic.go:468 compareRelatedInfo
// PORT: Go `getDiagnosticPath` is read by `path` (`compare_diagnostics_by`).
fn compare_related_info<'p, P: Fn(&Diagnostic) -> &'p str>(
    r1: &[Diagnostic],
    r2: &[Diagnostic],
    path: &P,
) -> i32 {
    let mut c = len_difference(r2.len(), r1.len());
    if c != 0 {
        return c;
    }
    for (d1, d2) in r1.iter().zip(r2) {
        c = compare_diagnostics_by(d1, d2, path);
        if c != 0 {
            return c;
        }
    }
    0
}

// Go: ast/diagnostic.go:482 CompareDiagnostics
#[must_use]
pub fn compare_diagnostics(ast: &Ast, d1: &Diagnostic, d2: &Diagnostic) -> i32 {
    compare_diagnostics_by(d1, d2, &|d| get_diagnostic_path(ast, d))
}

/// `compare_diagnostics` with Go `getDiagnosticPath` read by `path`
/// (`DiagnosticsCollection` closes over the `Ast`).
fn compare_diagnostics_by<'p, P: Fn(&Diagnostic) -> &'p str>(
    d1: &Diagnostic,
    d2: &Diagnostic,
    path: &P,
) -> i32 {
    if std::ptr::eq(d1, d2) {
        return 0;
    }
    // PORT: Go compares the bytes of the strings, which are port forms here
    // (see `scanner_util::compare_text_bytes`).
    let c = ordering_to_int(compare_text_bytes(path(d1), path(d2)));
    if c != 0 {
        return c;
    }
    compare_diagnostics_after_path_by(d1, d2, path)
}

/// `compare_diagnostics` of two diagnostics whose paths
/// (`get_diagnostic_path`) compare equal: the compares after the path.
/// `program::sort_and_deduplicate_diagnostics` ranks each file name once.
#[must_use]
pub fn compare_diagnostics_after_path(ast: &Ast, d1: &Diagnostic, d2: &Diagnostic) -> i32 {
    compare_diagnostics_after_path_by(d1, d2, &|d| get_diagnostic_path(ast, d))
}

/// `compare_diagnostics_by` after the path compare.
fn compare_diagnostics_after_path_by<'p, P: Fn(&Diagnostic) -> &'p str>(
    d1: &Diagnostic,
    d2: &Diagnostic,
    path: &P,
) -> i32 {
    // PORT: Go subtracts these int32 values as Go ints (64 bits), so the
    // sign is their true order. An `i32` difference can wrap on the values
    // of a bad `.tsbuildinfo` (category -2147483648 and 1), so the port
    // compares them.
    let mut c = ordering_to_int(d1.pos().cmp(&d2.pos()));
    if c != 0 {
        return c;
    }
    c = ordering_to_int(d1.end().cmp(&d2.end()));
    if c != 0 {
        return c;
    }
    c = ordering_to_int(d1.code().cmp(&d2.code()));
    if c != 0 {
        return c;
    }
    // tsgo#4712
    c = ordering_to_int(d1.category().cmp(&d2.category()));
    if c != 0 {
        return c;
    }
    // PORT: sources, keys and message texts are plain UTF-8 (not port
    // forms: external sources and texts come from JSON, which Go decodes to
    // valid UTF-8), so the `str` order is the Go byte order.
    c = ordering_to_int(d1.source().cmp(d2.source()));
    if c != 0 {
        return c;
    }
    // #4825
    c = ordering_to_int(
        get_diagnostic_message_identity(d1).cmp(&get_diagnostic_message_identity(d2)),
    );
    if c != 0 {
        return c;
    }
    c = ordering_to_int(compare_text_bytes_slices(
        d1.message_args(),
        d2.message_args(),
    ));
    if c != 0 {
        return c;
    }
    c = compare_message_chain_size(d1.message_chain(), d2.message_chain());
    if c != 0 {
        return c;
    }
    c = compare_message_chain_content(d1.message_chain(), d2.message_chain());
    if c != 0 {
        return c;
    }
    compare_related_info(d1.related_information(), d2.related_information(), path)
}

// ---------------------------------------------------------------------------
// precedence.go (OperatorPrecedence, OperatorPrecedenceFlags and
// TypePrecedence consts are in `crate::flags`)
// ---------------------------------------------------------------------------

// Go: ast/precedence.go:189 getOperator
fn get_operator(ast: &Ast, expression: Node) -> SyntaxKind {
    match expression.kind(ast) {
        SyntaxKind::BinaryExpression => expression.operator_token(ast).kind(ast),
        SyntaxKind::PrefixUnaryExpression => expression.operator(ast),
        SyntaxKind::PostfixUnaryExpression => expression.operator(ast),
        _ => expression.kind(ast),
    }
}

// Go: ast/precedence.go:203 GetExpressionPrecedence
// Gets the precedence of an expression
#[must_use]
pub fn get_expression_precedence(ast: &Ast, expression: Node) -> OperatorPrecedence {
    let operator = get_operator(ast, expression);
    let mut flags = OperatorPrecedenceFlags::NONE;
    if expression.kind(ast) == SyntaxKind::NewExpression && expression.argument_list(ast).is_nil() {
        flags = OperatorPrecedenceFlags::NEW_WITHOUT_ARGUMENTS;
    } else if is_optional_chain(ast, expression) {
        flags = OperatorPrecedenceFlags::OPTIONAL_CHAIN;
    }
    get_operator_precedence(expression.kind(ast), operator, flags)
}

// Go: ast/precedence.go:223 GetOperatorPrecedence
// Gets the precedence of an operator
#[must_use]
pub fn get_operator_precedence(
    node_kind: SyntaxKind,
    operator_kind: SyntaxKind,
    flags: OperatorPrecedenceFlags,
) -> OperatorPrecedence {
    match node_kind {
        SyntaxKind::SpreadElement => OperatorPrecedence::SPREAD,
        SyntaxKind::YieldExpression => OperatorPrecedence::YIELD,
        // !!! By necessity, this differs from the old compiler to better align with ParenthesizerRules. consider backporting
        SyntaxKind::ArrowFunction => OperatorPrecedence::ASSIGNMENT,
        SyntaxKind::ConditionalExpression => OperatorPrecedence::CONDITIONAL,
        SyntaxKind::BinaryExpression => match operator_kind {
            SyntaxKind::CommaToken => OperatorPrecedence::COMMA,

            SyntaxKind::EqualsToken
            | SyntaxKind::PlusEqualsToken
            | SyntaxKind::MinusEqualsToken
            | SyntaxKind::AsteriskAsteriskEqualsToken
            | SyntaxKind::AsteriskEqualsToken
            | SyntaxKind::SlashEqualsToken
            | SyntaxKind::PercentEqualsToken
            | SyntaxKind::LessThanLessThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken
            | SyntaxKind::AmpersandEqualsToken
            | SyntaxKind::CaretEqualsToken
            | SyntaxKind::BarEqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken => OperatorPrecedence::ASSIGNMENT,

            _ => get_binary_operator_precedence(operator_kind),
        },
        // TODO: Should prefix `++` and `--` be moved to the `Update` precedence?
        SyntaxKind::TypeAssertionExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::TypeOfExpression
        | SyntaxKind::VoidExpression
        | SyntaxKind::DeleteExpression
        | SyntaxKind::AwaitExpression => OperatorPrecedence::UNARY,

        SyntaxKind::PostfixUnaryExpression => OperatorPrecedence::UPDATE,

        // !!! By necessity, this differs from the old compiler to better align with ParenthesizerRules. consider backporting
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
            if flags.intersects(OperatorPrecedenceFlags::OPTIONAL_CHAIN) {
                return OperatorPrecedence::OPTIONAL_CHAIN;
            }
            OperatorPrecedence::MEMBER
        }

        SyntaxKind::CallExpression => {
            if flags.intersects(OperatorPrecedenceFlags::OPTIONAL_CHAIN) {
                return OperatorPrecedence::OPTIONAL_CHAIN;
            }
            OperatorPrecedence::MEMBER
        }

        // !!! By necessity, this differs from the old compiler to better align with ParenthesizerRules. consider backporting
        SyntaxKind::NewExpression => {
            if flags.intersects(OperatorPrecedenceFlags::NEW_WITHOUT_ARGUMENTS) {
                return OperatorPrecedence::LEFT_HAND_SIDE;
            }
            OperatorPrecedence::MEMBER
        }

        // !!! By necessity, this differs from the old compiler to better align with ParenthesizerRules. consider backporting
        SyntaxKind::TaggedTemplateExpression
        | SyntaxKind::MetaProperty
        | SyntaxKind::ExpressionWithTypeArguments => OperatorPrecedence::MEMBER,

        SyntaxKind::AsExpression | SyntaxKind::SatisfiesExpression => {
            OperatorPrecedence::RELATIONAL
        }

        SyntaxKind::ThisKeyword
        | SyntaxKind::SuperKeyword
        | SyntaxKind::ImportKeyword
        | SyntaxKind::Identifier
        | SyntaxKind::PrivateIdentifier
        | SyntaxKind::NullKeyword
        | SyntaxKind::TrueKeyword
        | SyntaxKind::FalseKeyword
        | SyntaxKind::NumericLiteral
        | SyntaxKind::BigIntLiteral
        | SyntaxKind::StringLiteral
        | SyntaxKind::ArrayLiteralExpression
        | SyntaxKind::ObjectLiteralExpression
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ClassExpression
        | SyntaxKind::RegularExpressionLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral
        | SyntaxKind::TemplateExpression
        | SyntaxKind::OmittedExpression
        | SyntaxKind::MissingDeclaration => OperatorPrecedence::PRIMARY,

        // !!! By necessity, this differs from the old compiler to support emit. consider backporting
        SyntaxKind::ParenthesizedExpression => OperatorPrecedence::PARENTHESES,

        _ => OperatorPrecedence::INVALID,
    }
}

// Go: ast/precedence.go:336 GetBinaryOperatorPrecedence
// Gets the precedence of a binary operator
#[must_use]
pub fn get_binary_operator_precedence(operator_kind: SyntaxKind) -> OperatorPrecedence {
    match operator_kind {
        SyntaxKind::QuestionQuestionToken => return OperatorPrecedence::COALESCE,
        SyntaxKind::BarBarToken => return OperatorPrecedence::LOGICAL_OR,
        SyntaxKind::AmpersandAmpersandToken => return OperatorPrecedence::LOGICAL_AND,
        SyntaxKind::BarToken => return OperatorPrecedence::BITWISE_OR,
        SyntaxKind::CaretToken => return OperatorPrecedence::BITWISE_XOR,
        SyntaxKind::AmpersandToken => return OperatorPrecedence::BITWISE_AND,
        SyntaxKind::EqualsEqualsToken
        | SyntaxKind::ExclamationEqualsToken
        | SyntaxKind::EqualsEqualsEqualsToken
        | SyntaxKind::ExclamationEqualsEqualsToken => return OperatorPrecedence::EQUALITY,
        SyntaxKind::LessThanToken
        | SyntaxKind::GreaterThanToken
        | SyntaxKind::LessThanEqualsToken
        | SyntaxKind::GreaterThanEqualsToken
        | SyntaxKind::InstanceOfKeyword
        | SyntaxKind::InKeyword
        | SyntaxKind::AsKeyword
        | SyntaxKind::SatisfiesKeyword => return OperatorPrecedence::RELATIONAL,
        SyntaxKind::LessThanLessThanToken
        | SyntaxKind::GreaterThanGreaterThanToken
        | SyntaxKind::GreaterThanGreaterThanGreaterThanToken => return OperatorPrecedence::SHIFT,
        SyntaxKind::PlusToken | SyntaxKind::MinusToken => return OperatorPrecedence::ADDITIVE,
        SyntaxKind::AsteriskToken | SyntaxKind::SlashToken | SyntaxKind::PercentToken => {
            return OperatorPrecedence::MULTIPLICATIVE;
        }
        SyntaxKind::AsteriskAsteriskToken => return OperatorPrecedence::EXPONENTIATION,
        _ => {}
    }
    // -1 is lower than all other precedences.  Returning it will cause binary expression
    // parsing to stop.
    OperatorPrecedence::INVALID
}

// Go: ast/precedence.go:370 GetLeftmostExpression
// Gets the leftmost expression of an expression, e.g. `a` in `a.b`, `a[b]`, `a++`, `a+b`, `a?b:c`, `a as B`, etc.
#[must_use]
pub fn get_leftmost_expression(ast: &Ast, mut node: Node, stop_at_call_expressions: bool) -> Node {
    loop {
        match node.kind(ast) {
            SyntaxKind::PostfixUnaryExpression => {
                node = node.operand(ast);
                continue;
            }
            SyntaxKind::BinaryExpression => {
                node = node.left(ast);
                continue;
            }
            SyntaxKind::ConditionalExpression => {
                node = node.condition(ast);
                continue;
            }
            SyntaxKind::TaggedTemplateExpression => {
                node = node.tag(ast);
                continue;
            }
            SyntaxKind::CallExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::PartiallyEmittedExpression
            | SyntaxKind::SatisfiesExpression => {
                // Go: `case KindCallExpression: if stopAtCallExpressions { return node }; fallthrough`
                if node.kind(ast) == SyntaxKind::CallExpression && stop_at_call_expressions {
                    return node;
                }
                node = node.expression(ast);
                continue;
            }
            _ => {}
        }
        return node;
    }
}

// Go: ast/precedence.go:655 GetTypeNodePrecedence
// Gets the precedence of a TypeNode
#[must_use]
pub fn get_type_node_precedence(ast: &Ast, n: Node) -> TypePrecedence {
    type_node_precedence_of_kind(ast, n, n.kind(ast))
}

/// `get_type_node_precedence` of `n`, whose kind `kind` the caller has read.
// PERF: printfast1. A factory node reads its kind in the synthetic arena;
// `Printer::emit_type_node` reads it once for this and its switch.
#[must_use]
pub fn type_node_precedence_of_kind(ast: &Ast, n: Node, kind: SyntaxKind) -> TypePrecedence {
    ast.debug_ensure(
        || kind == n.kind(ast),
        "a type node precedence of another kind",
    );
    match kind {
        SyntaxKind::ConditionalType => TypePrecedence::CONDITIONAL,
        SyntaxKind::JsDocOptionalType | SyntaxKind::JsDocVariadicType => TypePrecedence::JS_DOC,
        SyntaxKind::FunctionType | SyntaxKind::ConstructorType => TypePrecedence::FUNCTION,
        SyntaxKind::UnionType => TypePrecedence::UNION,
        SyntaxKind::IntersectionType => TypePrecedence::INTERSECTION,
        SyntaxKind::TypeOperator => TypePrecedence::TYPE_OPERATOR,
        SyntaxKind::InferType => {
            if n.type_parameter(ast).constraint(ast).is_some() {
                // `infer T extends U` must be treated as FunctionTypeNode precedence as the `extends` clause eagerly consumes
                // TypeNode
                return TypePrecedence::FUNCTION;
            }
            TypePrecedence::TYPE_OPERATOR
        }
        SyntaxKind::IndexedAccessType | SyntaxKind::ArrayType | SyntaxKind::OptionalType => TypePrecedence::POSTFIX,
        SyntaxKind::TypeQuery => {
            // TypeQueryNode is actually a NonArrayType, but we treat it as TypeOperatorNode
            // precedence so that it is parenthesized when used in a PostfixType
            // context (e.g., `(typeof C)[]` instead of `typeof C[]`)
            TypePrecedence::TYPE_OPERATOR
        }
        SyntaxKind::AnyKeyword
        | SyntaxKind::UnknownKeyword
        | SyntaxKind::StringKeyword
        | SyntaxKind::NumberKeyword
        | SyntaxKind::BigIntKeyword
        | SyntaxKind::SymbolKeyword
        | SyntaxKind::BooleanKeyword
        | SyntaxKind::UndefinedKeyword
        | SyntaxKind::NeverKeyword
        | SyntaxKind::ObjectKeyword
        | SyntaxKind::IntrinsicKeyword
        | SyntaxKind::VoidKeyword
        | SyntaxKind::JsDocAllType
        | SyntaxKind::JsDocNullableType
        | SyntaxKind::JsDocNonNullableType
        | SyntaxKind::LiteralType
        | SyntaxKind::TypePredicate
        | SyntaxKind::TypeReference
        | SyntaxKind::TypeLiteral
        | SyntaxKind::TupleType
        | SyntaxKind::RestType
        | SyntaxKind::ParenthesizedType
        | SyntaxKind::ThisType
        | SyntaxKind::MappedType
        | SyntaxKind::NamedTupleMember
        | SyntaxKind::TemplateLiteralType
        | SyntaxKind::ImportType
        // These occur in pseudo-types like `f<T>.C`, where `f` is a generic function and `C` is a local type
        | SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ExpressionWithTypeArguments => TypePrecedence::NON_ARRAY,
        // Go panics; `%v` of a Kind is `Kind.String()`.
        kind => {
            ast.fail(format!("unhandled TypeNode: {}", crate::debug::kind_string(kind)));
            TypePrecedence::NON_ARRAY
        }
    }
}

// ---------------------------------------------------------------------------
// modifierflags.go, checkflags.go, symbolflags.go: consts only (in
// `crate::flags`).
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// flow.go (FlowFlags consts are in `crate::flags`; `FlowNode` is in
// `crate::core`, with `antecedents: Vec<FlowNodeId>` in place of Go `FlowList`)
// ---------------------------------------------------------------------------

/// Go `ast.FlowSwitchClauseData` (synthetic AST node for
/// `FlowFlags::SWITCH_CLAUSE`).
/// PORT: Go wraps this in a synthetic `*Node` of `KindUnknown` stored in
/// `FlowNode.Node`. `core::FlowNode.node` is a handle into parsed files and
/// cannot hold a synthetic node, so this is a plain value. The owner of the
/// flow node storage decides where it lives.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FlowSwitchClauseData {
    pub switch_statement: Node,
    pub clause_start: i32, // Start index of case/default clause range
    pub clause_end: i32,   // End index of case/default clause range
}

// Go: ast/flow.go:59 NewFlowSwitchClauseData
// PORT: returns the data value instead of a synthetic `*Node` (see the struct).
#[must_use]
pub fn new_flow_switch_clause_data(
    switch_statement: Node,
    clause_start: i32,
    clause_end: i32,
) -> FlowSwitchClauseData {
    FlowSwitchClauseData {
        switch_statement,
        clause_start,
        clause_end,
    }
}

impl FlowSwitchClauseData {
    // Go: ast/flow.go:67 IsEmpty
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.clause_start == self.clause_end
    }
}

/// Go `ast.FlowReduceLabelData` (synthetic AST node for
/// `FlowFlags::REDUCE_LABEL`).
/// PORT: plain value, like `FlowSwitchClauseData`. Go `*FlowList` becomes
/// `Vec<FlowNodeId>` in the same order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FlowReduceLabelData {
    pub target: FlowNodeId,           // Target label
    pub antecedents: Vec<FlowNodeId>, // Temporary antecedent list
}

impl FlowNode {
    /// Go `flow.Node.AsFlowSwitchClauseData()`: the switch statement and the
    /// clause range in the first two antecedent words. Go's type assertion
    /// panics on another flow node; here that is the empty data, with an
    /// internal error latched.
    pub fn as_flow_switch_clause_data(&self, ast: &Ast) -> FlowSwitchClauseData {
        let word = |flow: FlowNodeId| {
            let [b0, b1, b2, b3, ..] = flow.0.to_le_bytes();
            u32::from_le_bytes([b0, b1, b2, b3]).cast_signed()
        };
        match self.antecedents.as_slice() {
            [start, end, ..] if self.flags.intersects(FlowFlags::SWITCH_CLAUSE) => {
                FlowSwitchClauseData {
                    switch_statement: self.node,
                    clause_start: word(*start),
                    clause_end: word(*end),
                }
            }
            _ => {
                ast.fail("not a switch clause flow node");
                FlowSwitchClauseData::default()
            }
        }
    }

    /// Go `flow.Node.AsFlowReduceLabelData()`, with the empty data and an
    /// internal error latched for another flow node.
    pub fn as_flow_reduce_label_data(&self, ast: &Ast) -> FlowReduceLabelData {
        match self.antecedents.as_slice() {
            [target, antecedents @ ..] if self.flags.intersects(FlowFlags::REDUCE_LABEL) => {
                FlowReduceLabelData {
                    target: *target,
                    antecedents: antecedents.to_vec(),
                }
            }
            _ => {
                ast.fail("not a reduce label flow node");
                FlowReduceLabelData::default()
            }
        }
    }
}

// Go: ast/flow.go:81 NewFlowReduceLabelData
// PORT: returns the data value instead of a synthetic `*Node` (see the struct).
#[must_use]
pub fn new_flow_reduce_label_data(
    target: FlowNodeId,
    antecedents: Vec<FlowNodeId>,
) -> FlowReduceLabelData {
    FlowReduceLabelData {
        target,
        antecedents,
    }
}

// ---------------------------------------------------------------------------
// functionflags.go (FunctionFlags consts are in `crate::flags`)
// ---------------------------------------------------------------------------

/// Go `*ast.BodyBase` of a node (`body_data`), with the node's kind.
#[derive(Clone, Copy, Debug)]
pub struct BodyData {
    pub kind: SyntaxKind,
    pub asterisk_token: Node,
    pub body: Node,
}

/// The fields of Go `*ast.ParameterDeclaration` that the grammar and arity
/// checks read (`parameter_parts`).
#[derive(Clone, Copy, Debug)]
pub struct ParameterParts {
    pub dot_dot_dot_token: Node,
    pub question_token: Node,
    pub initializer: Node,
}

/// Go `nil` for an optional child id of the node data of a node in `file`.
fn child_node(ast: &Ast, file: usize, id: Option<crate::astdata::NodeId>) -> Node {
    id.map_or(Node::NIL, |id| Node::new(ast, file, id))
}

// Go: ast_generated.go:11585 BodyData (read by ast/functionflags.go:13 GetFunctionFlags)
/// Go `node.BodyData()`: the kind, `AsteriskToken` and `Body` of a node that
/// embeds `BodyBase`, from one node data load. `None` for any other node (Go
/// `BodyData()` is nil).
// PERF: portonly1 item 3. `get_function_flags` read the kind, the asterisk
// and the body with one lookup each. Go reads one struct.
// PORT: here, not in `node.rs`: `node.rs` is a key source of the lib blobs.
#[must_use]
pub fn body_data(ast: &Ast, node: Node) -> Option<BodyData> {
    use crate::ast::synthetic::with_data;
    use crate::astdata::NodeData;
    let file = node.file_index();
    let parts = |kind, asterisk, body| {
        Some(BodyData {
            kind,
            asterisk_token: child_node(ast, file, asterisk),
            body: child_node(ast, file, body),
        })
    };
    let data = with_data!(ast, node, |d| match d {
        NodeData::FunctionDeclaration(d) => {
            parts(SyntaxKind::FunctionDeclaration, d.asterisk_token, d.body)
        }
        NodeData::MethodDeclaration(d) => {
            parts(SyntaxKind::MethodDeclaration, d.asterisk_token, d.body)
        }
        NodeData::ConstructorDeclaration(d) => {
            parts(SyntaxKind::Constructor, d.asterisk_token, d.body)
        }
        NodeData::GetAccessorDeclaration(d) => {
            parts(SyntaxKind::GetAccessor, d.asterisk_token, d.body)
        }
        NodeData::SetAccessorDeclaration(d) => {
            parts(SyntaxKind::SetAccessor, d.asterisk_token, d.body)
        }
        NodeData::FunctionExpression(d) => {
            parts(
                SyntaxKind::FunctionExpression,
                d.asterisk_token,
                Some(d.body),
            )
        }
        NodeData::ArrowFunction(d) => {
            parts(SyntaxKind::ArrowFunction, d.asterisk_token, Some(d.body))
        }
        NodeData::ModuleDeclaration(d) => {
            parts(SyntaxKind::ModuleDeclaration, d.asterisk_token, d.body)
        }
        _ => None,
    });
    ast.debug_ensure(
        || {
            data.is_none_or(|d| {
                d.kind == node.kind(ast)
                    && d.body == node.body(ast)
                    && d.asterisk_token == node.asterisk_token(ast)
            })
        },
        "body data",
    );
    data
}

// Go: ast/ast_generated.go:12389 AsParameterDeclaration (its DotDotDotToken,
// QuestionToken and Initializer fields)
/// Go `node.AsParameterDeclaration()`: its `DotDotDotToken`, `QuestionToken`
/// and `Initializer`, from one node data load. `None` when the node data is
/// not a parameter declaration.
// PERF: portonly1 item 3. `check_grammar_parameter_list` and
// `is_arity_smaller` read the three fields of each parameter with one lookup
// each. Go reads one struct.
// PORT: here, not in `node.rs`: `node.rs` is a key source of the lib blobs.
#[must_use]
pub fn parameter_parts(ast: &Ast, node: Node) -> Option<ParameterParts> {
    use crate::ast::synthetic::with_data;
    use crate::astdata::NodeData;
    let file = node.file_index();
    let parts = with_data!(ast, node, |d| match d {
        NodeData::ParameterDeclaration(d) => Some(ParameterParts {
            dot_dot_dot_token: child_node(ast, file, d.dot_dot_dot_token),
            question_token: child_node(ast, file, d.question_token),
            initializer: child_node(ast, file, d.initializer),
        }),
        _ => None,
    });
    ast.debug_ensure(
        || {
            parts.is_none_or(|p| {
                p.dot_dot_dot_token == node.dot_dot_dot_token(ast)
                    && p.question_token == node.question_token(ast)
                    && p.initializer == node.initializer(ast)
            })
        },
        "parameter parts",
    );
    parts
}

// Go: ast/functionflags.go:13 GetFunctionFlags
// PERF: portonly1 item 3. Go reads `node.BodyData()` once (functionflags.go:17)
// and then its `AsteriskToken` and `Body` fields. `body_data` reads the kind,
// the asterisk and the body with one node data load, not one lookup each.
#[must_use]
pub fn get_function_flags(ast: &Ast, node: Node) -> FunctionFlags {
    if node.is_nil() {
        return FunctionFlags::INVALID;
    }
    // Go `node.BodyData()` is non-nil exactly for the kinds that embed
    // `BodyBase` (FunctionDeclaration, MethodDeclaration, Constructor,
    // Get/SetAccessor, FunctionExpression, ArrowFunction, ModuleDeclaration).
    let Some(data) = body_data(ast, node) else {
        return FunctionFlags::INVALID;
    };
    let mut flags = FunctionFlags::NORMAL;
    match data.kind {
        SyntaxKind::FunctionDeclaration
        | SyntaxKind::FunctionExpression
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::ArrowFunction => {
            // Go: generator check, then `fallthrough` to the ArrowFunction case.
            if data.kind != SyntaxKind::ArrowFunction && data.asterisk_token.is_some() {
                flags |= FunctionFlags::GENERATOR;
            }
            if has_syntactic_modifier(ast, node, ModifierFlags::ASYNC) {
                flags |= FunctionFlags::ASYNC;
            }
        }
        _ => {}
    }
    if data.body.is_nil() {
        flags |= FunctionFlags::INVALID;
    }
    flags
}

// ---------------------------------------------------------------------------
// positionmap.go
// ---------------------------------------------------------------------------

/// Go `ast.PositionMap`: bidirectional mapping between UTF-8 byte offsets
/// (used by Go) and UTF-16 code unit offsets (used by JavaScript/TypeScript).
///
/// For ASCII-only text, the two are identical. For text containing non-ASCII
/// characters, the offsets diverge because multi-byte UTF-8 sequences map to
/// different numbers of UTF-16 code units:
///   - U+0000..U+007F:   1 byte  in UTF-8, 1 code unit  in UTF-16
///   - U+0080..U+07FF:   2 bytes in UTF-8, 1 code unit  in UTF-16
///   - U+0800..U+FFFF:   3 bytes in UTF-8, 1 code unit  in UTF-16
///   - U+10000..U+10FFFF: 4 bytes in UTF-8, 2 code units in UTF-16 (surrogate pair)
#[derive(Clone, Debug, Default)]
pub struct PositionMap {
    /// True if the text contains only ASCII characters, meaning UTF-8 byte
    /// offsets and UTF-16 code unit offsets are identical.
    pub ascii_only: bool,
    /// For each multi-byte character: the UTF-8 byte offset after it and the
    /// cumulative delta (utf8Offset - utf16Offset) through it. This allows
    /// O(log n) conversion in either direction.
    pub entries: Vec<PositionMapEntry>,
    /// PORT: the port offset of each rune whose Go bytes are in more than
    /// one unit of the port form (`SPLIT_RUNE_LEN`). Usually empty.
    split_runes: Vec<i32>,
}

/// PORT: the port size of the only Go rune that is more than one unit of the
/// port form: a WTF-8 lone surrogate in source text, which is 3 invalid byte
/// units of 7 bytes (see `scanner_util::UNIT_MARKER`). Every other
/// rune is at most one unit of at most 7 bytes. Go reads its 3 bytes as one
/// rune (`DecodeJSStringRune`), and a position k bytes into it is the end of
/// its k-th unit here.
const SPLIT_RUNE_UNIT_LEN: i32 = 7;
const SPLIT_RUNE_LEN: i32 = 3 * SPLIT_RUNE_UNIT_LEN;

/// Go `ast.positionMapEntry`.
#[derive(Clone, Copy, Debug, Default)]
pub struct PositionMapEntry {
    pub utf8_pos: i32, // UTF-8 byte offset AFTER this multi-byte character
    pub delta: i32,    // cumulative (utf8 - utf16) offset difference after this character
}

// Go: ast/positionmap.go:40 ComputePositionMap
// ComputePositionMap builds a PositionMap for the given text.
// PORT: `text` is the port form of the Go text (see
// `scanner_util::UNIT_MARKER`), and the "UTF-8" offsets are offsets in
// it. `decode_js_string_rune_with_byte_len` reads one Go `DecodeJSStringRune` rune and
// gives its size in the port form, so each entry holds a port offset and the
// UTF-16 length of the Go rune. An invalid byte and a WTF-8 lone surrogate
// are each one UTF-16 unit, as in Go. A WTF-8 lone surrogate is 3 units
// here; `split_runes` keeps its offset for the positions inside it.
#[must_use]
pub fn compute_position_map(text: &str) -> PositionMap {
    let mut pm = PositionMap::default();
    let mut delta: i32 = 0;
    // A text is at most `MAX_SOURCE_TEXT_BYTES` (`i32::MAX`) bytes, so every
    // offset and size fits an `i32`; they saturate otherwise.
    let position = |offset: usize| i32::try_from(offset).unwrap_or(i32::MAX);
    let mut i = 0usize;
    while let Some(&byte) = text.as_bytes().get(i) {
        if byte < 0x80 {
            i = i.saturating_add(1);
            continue;
        }
        let rest = text.get(i..).unwrap_or_default();
        let (r, size, _) = decode_js_string_rune_with_byte_len(rest);
        // A rune is at least one byte.
        let size = size.max(1);
        let utf16_size: i32 = if r >= 0x10000 { 2 } else { 1 };
        if position(size) > SPLIT_RUNE_UNIT_LEN {
            pm.split_runes.push(position(i));
        }
        delta = delta.saturating_add(position(size).saturating_sub(utf16_size));
        i = i.saturating_add(size);
        pm.entries.push(PositionMapEntry {
            utf8_pos: position(i),
            delta,
        });
    }
    pm.ascii_only = pm.entries.is_empty();
    pm
}

impl PositionMap {
    // Go: ast/positionmap.go:64 IsAsciiOnly
    // IsAsciiOnly returns true if the text is ASCII-only,
    // meaning UTF-8 and UTF-16 offsets are identical.
    #[must_use]
    pub fn is_ascii_only(&self) -> bool {
        self.ascii_only
    }

    // Go: ast/positionmap.go:69 UTF8ToUTF16
    // UTF8ToUTF16 converts a UTF-8 byte offset to a UTF-16 code unit offset.
    #[must_use]
    pub fn utf8_to_utf16(&self, utf8_offset: i32) -> i32 {
        if self.ascii_only {
            return utf8_offset;
        }
        // Binary search: find the last entry where utf8Pos <= utf8Offset
        let lo = self
            .entries
            .partition_point(|entry| entry.utf8_pos <= utf8_offset);
        match lo.checked_sub(1).and_then(|last| self.entries.get(last)) {
            // Before any multi-byte character
            None => self.split_rune_utf16(utf8_offset, 0),
            Some(entry) => self.split_rune_utf16(utf8_offset, entry.delta),
        }
    }

    /// `utf8_offset - delta`, the Go result for an offset after the last
    /// multi-byte character before it, whose cumulative delta is `delta`.
    // PORT: an offset inside a split rune (`SPLIT_RUNE_LEN`) is k units into
    // it, and Go's offset is k bytes into it: Go's result is the UTF-16
    // offset of the rune plus k.
    #[inline]
    fn split_rune_utf16(&self, utf8_offset: i32, delta: i32) -> i32 {
        if !self.split_runes.is_empty() {
            let i = self
                .split_runes
                .partition_point(|&start| start < utf8_offset);
            if let Some(&start) = i.checked_sub(1).and_then(|i| self.split_runes.get(i))
                && utf8_offset.saturating_sub(start) < SPLIT_RUNE_LEN
            {
                // `utf8_offset - start` is in 0..SPLIT_RUNE_LEN here.
                let units = utf8_offset.saturating_sub(start) / SPLIT_RUNE_UNIT_LEN;
                return start.saturating_sub(delta).saturating_add(units);
            }
        }
        utf8_offset.saturating_sub(delta)
    }

    // Go: ast/positionmap.go:91 UTF16ToUTF8
    // UTF16ToUTF8 converts a UTF-16 code unit offset to a UTF-8 byte offset.
    #[must_use]
    pub fn utf16_to_utf8(&self, utf16_offset: i32) -> i32 {
        if self.ascii_only {
            return utf16_offset;
        }
        // We need the last entry where (utf8Pos - delta) <= utf16Offset.
        // (utf8Pos - delta) is the UTF-16 offset of that entry's character.
        let lo = self
            .entries
            .partition_point(|entry| entry.utf8_pos.saturating_sub(entry.delta) <= utf16_offset);
        match lo.checked_sub(1).and_then(|last| self.entries.get(last)) {
            None => utf16_offset,
            Some(entry) => utf16_offset.saturating_add(entry.delta),
        }
    }
}

// ---------------------------------------------------------------------------
// ast_generated.go As* type assertions
// ---------------------------------------------------------------------------

// PORT: Go `node.AsX()` on a node whose data is not an `X` panics; the
// field reads latch an internal error instead (`fields.rs`
// `missing_field`).

// ---------------------------------------------------------------------------
// ids.go
// ---------------------------------------------------------------------------

// PORT: Go `ast.NodeId` and `ast.SymbolId` are plain `uint64` ids. The port
// uses the `core::Node` and `core::SymbolId` handles instead, so there is
// nothing to define here.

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
    use super::*;
    use std::panic::AssertUnwindSafe;

    // Go `n.data.(*X)` (ast_generated.go `AsX`) on other data panics with
    // the runtime's type assertion text, which a Go LSP request recover
    // sends back in its internal error.
    // Go prints `%v` of the Kind in this panic (ast/precedence.go:715
    // `panic(fmt.Sprintf("unhandled TypeNode: %v", n.Kind))`), which is
    // `Kind.String()`. The API's printNode reaches it (gaps2a skeptic repro
    // r-typenode). Here the internal error latches with that text, and the
    // precedence reads as a non-array type's.
    #[test]
    fn unhandled_type_node_latches_the_go_kind() {
        let ast = &Ast::for_tests();
        let f = NodeFactory::new(ast);
        let name = f.new_identifier("x");
        assert_eq!(
            get_type_node_precedence(ast, name),
            TypePrecedence::NON_ARRAY
        );
        assert_eq!(
            crate::ast::store::failure_message(ast).as_deref(),
            Some("unhandled TypeNode: KindIdentifier")
        );
    }
}
