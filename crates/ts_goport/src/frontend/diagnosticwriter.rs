//! Go: diagnosticwriter/diagnosticwriter.go, the text form of diagnostics:
//! `file(line,col): error TS1234: message`, the `--pretty` form with source
//! context, and the error summary. The compiler runner writes its
//! `.errors.txt` baselines with it and `submilli-tsc check` its text output.
//!
//! PORT: moved from `execute/tsc/diagnostics.rs` when DEL-004 deleted the
//! command line; Go's `execute/tsc/diagnostics.go` reporters went with it.
//! Go `diagnosticwriter.Diagnostic` is an interface. Every Go caller
//! of these writers passes an `*ast.Diagnostic` wrapped in
//! `diagnosticwriter.ASTDiagnostic` (`WrapASTDiagnostic`,
//! `FromASTDiagnostics`). The writers here take the `Diagnostic` and wrap it
//! themselves (`AstDiagnostic`), so a diagnostic with an external source
//! (tsgo#4712) is shown as Go shows it.

use crate::prelude::*;

use std::borrow::Cow;
use std::hash::{Hash, Hasher};

use crate::diagnostics::Category;
use crate::diagnostics_loc::message_localize;
use crate::frontend::tspath::{ComparePathsOptions, convert_to_relative_path, path_is_absolute};
use crate::locale::Locale;

/// Go `io.Writer`. A caller that wants the text back (Go `bytes.Buffer`)
/// keeps its own `Rc<RefCell<Vec<u8>>>` and passes a clone as a `Writer`.
// PORT: moved from `execute/tsc/compile.rs` (DEL-004).
pub type Writer = Rc<RefCell<dyn std::io::Write>>;

/// Writes `text` to `w`. Go ignores the `fmt.Fprint` error, so this does too.
// PORT: `text` is the port form of a Go string (see
// `scanner_util::GO_STRING_MARKER`), and a writer keeps that form.
// Moved from `execute/tsc/compile.rs` (DEL-004).
pub fn write_str(w: &Writer, text: &str) {
    let _ = w.borrow_mut().write_all(text.as_bytes());
}

// Go: diagnosticwriter/diagnosticwriter.go:203 FormattingOptions
#[derive(Clone, Debug, Default)]
pub struct FormattingOptions {
    pub new_line: String,
    pub compare_paths_options: ComparePathsOptions,
    pub locale: Locale,
}

// Go: diagnosticwriter/diagnosticwriter.go:21 FileLike
/// Go `diagnosticwriter.FileLike`: the file whose text a diagnostic is shown
/// against.
// PORT: the Go interface has two implementations here: the
// `*ast.SourceFile` (a source file node) and the `originalTextFile` of a
// diagnostic with an external source (tsgo#4712; the last producer of
// such a diagnostic, the build info, went with DEL-004). Go's `renamedFile` of a
// supplemental file (ts#63936) went with the content mappers (DEL-001). Go
// compares the interface values as pointers, so two values are equal when
// they are the same node or the same `Rc`.
#[derive(Clone)]
pub enum FileLike {
    Source(Node),
    Original(Rc<OriginalTextFile>),
}

impl FileLike {
    /// Go `FileLike.FileName`.
    #[must_use]
    pub fn file_name(&self) -> &str {
        match self {
            FileLike::Source(file) => source_file_file_name(*file),
            FileLike::Original(file) => file.file_name,
        }
    }

    /// Go `FileLike.Text`.
    #[must_use]
    pub fn text(&self) -> FileText {
        match self {
            FileLike::Source(file) => source_file_text(*file),
            FileLike::Original(file) => file.text.clone(),
        }
    }

    /// Go `FileLike.ECMALineMap`.
    #[must_use]
    pub fn ecma_line_map(&self) -> LineMapRef<'_> {
        match self {
            FileLike::Source(file) => LineMapRef::File(get_ecma_line_starts(*file)),
            FileLike::Original(file) => LineMapRef::Original(&file.line_map),
        }
    }
}

/// The line map of a `FileLike`: the guard of a source file's map (it pins a
/// freeable file version, lsshells M3b) or the map of an original text file.
pub enum LineMapRef<'a> {
    File(FileRef<[i32]>),
    Original(&'a [i32]),
}

impl std::ops::Deref for LineMapRef<'_> {
    type Target = [i32];

    fn deref(&self) -> &[i32] {
        match self {
            LineMapRef::File(map) => map,
            LineMapRef::Original(map) => map,
        }
    }
}

impl From<Node> for FileLike {
    fn from(file: Node) -> Self {
        FileLike::Source(file)
    }
}

impl PartialEq for FileLike {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (FileLike::Source(a), FileLike::Source(b)) => a == b,
            (FileLike::Original(a), FileLike::Original(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for FileLike {}

impl Hash for FileLike {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            FileLike::Source(file) => file.hash(state),
            FileLike::Original(file) => Rc::as_ptr(file).hash(state),
        }
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:51 ASTDiagnostic
// ASTDiagnostic wraps ast.Diagnostic to implement the Diagnostic interface
// PORT: Go reads `Code`, `Category` and `Localize` through the embedded
// `*ast.Diagnostic`; the port reads them from `.0`. The api lane calls it
// (ts#63935 `NewDiagnosticResponse`).
#[derive(Clone, Copy)]
pub struct AstDiagnostic<'a>(pub &'a Diagnostic);

impl<'a> AstDiagnostic<'a> {
    // Go: diagnosticwriter/diagnosticwriter.go:55 (*ASTDiagnostic).RelatedInformation
    pub fn related_information(self) -> impl Iterator<Item = AstDiagnostic<'a>> {
        self.0.related_information.iter().map(AstDiagnostic)
    }

    // Go: diagnosticwriter/diagnosticwriter.go:64 (*ASTDiagnostic).File (tsgo#4712, ts#63936)
    // PORT: Go also gives a supplemental file the name of its canonical file
    // and maps a compiler diagnostic of a content-mapped file to its original
    // text (`resolve`); DEL-001 deleted the content mappers. A diagnostic
    // with an external source (`Source() != ""`) still renders against the
    // original text, which is the file's text now: a new `FileLike` per call,
    // as Go's `newOriginalTextFile`, so the error summary keys each apart.
    pub fn file(self) -> Option<FileLike> {
        let file = self.0.file;
        if file.is_nil() {
            return None;
        }
        if !self.0.source().is_empty() {
            return Some(FileLike::Original(new_original_text_file(
                file,
                source_file_file_name(file),
            )));
        }
        Some(FileLike::Source(file))
    }

    // Go: diagnosticwriter/diagnosticwriter.go:85 (*ASTDiagnostic).Source (tsgo#4712)
    pub fn source(self) -> &'a str {
        self.0.source()
    }

    // Go: diagnosticwriter/diagnosticwriter.go:89 (*ASTDiagnostic).Pos (tsgo#4712)
    // PORT: Go maps the range of a diagnostic in a content-mapped file to its
    // original text (`resolve`); DEL-001 deleted the content mappers.
    pub fn pos(self) -> i32 {
        self.0.loc().pos()
    }

    // Go: diagnosticwriter/diagnosticwriter.go:90 (*ASTDiagnostic).End (ts#63935)
    pub fn end(self) -> i32 {
        self.0.loc().end()
    }

    // Go: diagnosticwriter/diagnosticwriter.go:91 (*ASTDiagnostic).Len (tsgo#4712)
    // PORT: Go `TextRange.Len` subtracts the int32 ends, which wraps for a
    // bad range from a `.tsbuildinfo` (core/text.go:30).
    fn len(self) -> i32 {
        let loc = self.0.loc();
        loc.end().wrapping_sub(loc.pos())
    }

    // Go: diagnosticwriter/diagnosticwriter.go:153 (*ASTDiagnostic).MessageChain (tsgo#4712)
    // PORT: the chain entries are borrowed. Go adds a note to a diagnostic
    // in the synthesized code of a content-mapped file; DEL-001 deleted the
    // content mappers.
    pub fn message_chain(self) -> Vec<Cow<'a, Diagnostic>> {
        self.0.message_chain.iter().map(Cow::Borrowed).collect()
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:171 WrapASTDiagnostic (ts#63935)
pub fn wrap_ast_diagnostic(d: &Diagnostic) -> AstDiagnostic<'_> {
    AstDiagnostic(d)
}

// Go: diagnosticwriter/diagnosticwriter.go:125 originalTextFile (tsgo#4712)
/// Go `originalTextFile`: the original (untransformed) text of a diagnostic's
/// file as a `FileLike`. With the content mappers gone (DEL-001) it is the
/// file's text; a diagnostic with an external source renders against it.
pub struct OriginalTextFile {
    file_name: &'static str,
    text: FileText,
    line_map: Vec<i32>,
}

// Go: diagnosticwriter/diagnosticwriter.go:131 newOriginalTextFile (tsgo#4712, ts#63936)
// PORT: Go's `OriginalText()` is the file's text without a content mapper.
fn new_original_text_file(file: Node, file_name: &'static str) -> Rc<OriginalTextFile> {
    let text = source_file_text(file);
    Rc::new(OriginalTextFile {
        file_name,
        line_map: compute_ecma_line_starts(&text),
        text,
    })
}

// Go: scanner/scanner.go:2677 GetECMALineOfPosition
// PORT: Go takes an `ast.SourceFileLike`. The Rust scanner function takes a
// file node, so this is its code on a `FileLike`.
fn get_ecma_line_of_file_position(file: &FileLike, pos: i32) -> i32 {
    compute_line_of_position(&file.ecma_line_map(), pos)
}

// Go: scanner/scanner.go:2685 GetECMALineAndUTF16CharacterOfPosition
// PORT: Go takes an `ast.SourceFileLike`. The code is
// `scanner_util::ecma_line_and_utf16_character_of_text_position` (a `pos`
// inside a char, and the Go panics for a `pos` out of the text) on a
// `FileLike`.
pub fn get_ecma_line_and_utf16_character_of_file_position(file: &FileLike, pos: i32) -> (i32, i32) {
    crate::scanner_util::ecma_line_and_utf16_character_of_text_position(
        &file.ecma_line_map(),
        &file.text(),
        pos,
    )
}

// Go: diagnosticwriter/diagnosticwriter.go:211 foregroundColorEscapeGrey
const FOREGROUND_COLOR_ESCAPE_GREY: &str = "\u{1b}[90m";
// Go: diagnosticwriter/diagnosticwriter.go:212 foregroundColorEscapeRed
const FOREGROUND_COLOR_ESCAPE_RED: &str = "\u{1b}[91m";
// Go: diagnosticwriter/diagnosticwriter.go:213 foregroundColorEscapeYellow
const FOREGROUND_COLOR_ESCAPE_YELLOW: &str = "\u{1b}[93m";
// Go: diagnosticwriter/diagnosticwriter.go:214 foregroundColorEscapeBlue
const FOREGROUND_COLOR_ESCAPE_BLUE: &str = "\u{1b}[94m";
// Go: diagnosticwriter/diagnosticwriter.go:215 foregroundColorEscapeCyan
const FOREGROUND_COLOR_ESCAPE_CYAN: &str = "\u{1b}[96m";

// Go: diagnosticwriter/diagnosticwriter.go:219 gutterStyleSequence
const GUTTER_STYLE_SEQUENCE: &str = "\u{1b}[7m";
// Go: diagnosticwriter/diagnosticwriter.go:220 gutterSeparator
const GUTTER_SEPARATOR: &str = " ";
// Go: diagnosticwriter/diagnosticwriter.go:221 resetEscapeSequence
const RESET_ESCAPE_SEQUENCE: &str = "\u{1b}[0m";
// Go: diagnosticwriter/diagnosticwriter.go:222 ellipsis
const ELLIPSIS: &str = "...";

// Go: diagnosticwriter/diagnosticwriter.go:237 FormatDiagnosticWithColorAndContext
pub fn format_diagnostic_with_color_and_context(
    output: &Writer,
    diagnostic: &Diagnostic,
    format_opts: &FormattingOptions,
) {
    let diagnostic = AstDiagnostic(diagnostic);
    let file = diagnostic.file();
    if let Some(file) = &file {
        let pos = diagnostic.pos();
        write_location(
            output,
            file.clone(),
            pos,
            Some(format_opts),
            write_with_style_and_reset,
        );
        write_str(output, " - ");
    }

    write_with_style_and_reset(
        output,
        diagnostic.0.category.name(),
        get_category_format(diagnostic.0.category),
    );
    write_str(
        output,
        &format!(
            "{FOREGROUND_COLOR_ESCAPE_GREY} {}{}: {RESET_ESCAPE_SEQUENCE}",
            diagnostic_prefix(diagnostic),
            diagnostic.0.code
        ),
    );
    write_flattened_diagnostic_message(
        output,
        diagnostic.0,
        &format_opts.new_line,
        &format_opts.locale,
    );

    let snippet_file = file
        .as_ref()
        .filter(|_| diagnostic.0.code != diag::File_appears_to_be_binary.code() as i32);
    if let Some(file) = snippet_file {
        write_str(output, &format_opts.new_line);
        write_code_snippet(
            output,
            file,
            diagnostic.pos(),
            diagnostic.len(),
            get_category_format(diagnostic.0.category),
            "",
            format_opts,
        );
        write_str(output, &format_opts.new_line);
    }

    for related_information in diagnostic.related_information() {
        if let Some(file) = related_information.file() {
            write_str(output, &format_opts.new_line);
            write_str(output, "  ");
            let pos = related_information.pos();
            write_location(
                output,
                file.clone(),
                pos,
                Some(format_opts),
                write_with_style_and_reset,
            );
            write_str(output, " - ");
            write_flattened_diagnostic_message(
                output,
                related_information.0,
                &format_opts.new_line,
                &format_opts.locale,
            );
            write_code_snippet(
                output,
                &file,
                pos,
                related_information.len(),
                FOREGROUND_COLOR_ESCAPE_CYAN,
                "    ",
                format_opts,
            );
        }
        write_str(output, &format_opts.new_line);
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:272 writeCodeSnippet
fn write_code_snippet(
    writer: &Writer,
    source_file: &FileLike,
    start: i32,
    length: i32,
    squiggle_color: &str,
    indent: &str,
    format_opts: &FormattingOptions,
) {
    let (first_line, first_line_char) =
        get_ecma_line_and_utf16_character_of_file_position(source_file, start);
    // Go `start+length` is a Go int. `length` is the wrapped int32 length
    // of a bad range from a `.tsbuildinfo` (`Len`), so the sum can pass the
    // int32 range: then Go panics in `text[lineMap[line]:pos]`.
    // PORT: `start` and `length` are port offsets (see `go_byte_offset`).
    // When their sum stays in the int32 range, so does Go's, and both are
    // the end of the range. Else Go's sum is taken on the Go offsets of the
    // ends: `start` is in the text (the first call above did not panic), so
    // a wrapped Go sum is past it.
    let end = i64::from(start) + i64::from(length);
    let (last_line, mut last_line_char) = match i32::try_from(end) {
        Ok(end) => get_ecma_line_and_utf16_character_of_file_position(source_file, end),
        Err(_) => {
            let text = source_file.text();
            let end = start.wrapping_add(length);
            let go_start = crate::scanner_util::go_byte_offset(&text, start);
            let go_end = crate::scanner_util::go_byte_offset(&text, end);
            let go_sum = i64::from(go_start) + i64::from(go_end.wrapping_sub(go_start));
            if go_sum == i64::from(go_end) {
                get_ecma_line_and_utf16_character_of_file_position(source_file, end)
            } else {
                crate::scanner_util::panic_past_text(&text, go_sum)
            }
        }
    };
    if length == 0 {
        last_line_char += 1; // When length is zero, squiggle the character right after the start position.
    }

    let text = source_file.text();
    let last_line_of_file = get_ecma_line_of_file_position(source_file, text.len() as i32);

    let has_more_than_five_lines = last_line - first_line >= 4;
    let mut gutter_width = (last_line + 1).to_string().len() as i32;
    if has_more_than_five_lines {
        gutter_width = (ELLIPSIS.len() as i32).max(gutter_width);
    }

    let mut i = first_line;
    while i <= last_line {
        write_str(writer, &format_opts.new_line);

        // If the error spans over 5 lines, we'll only show the first 2 and last 2 lines,
        // so we'll skip ahead to the second-to-last line.
        if has_more_than_five_lines && first_line + 1 < i && i < last_line - 1 {
            write_str(writer, indent);
            write_str(writer, GUTTER_STYLE_SEQUENCE);
            write_str(writer, &go_pad(ELLIPSIS, gutter_width, false));
            write_str(writer, RESET_ESCAPE_SEQUENCE);
            write_str(writer, GUTTER_SEPARATOR);
            write_str(writer, &format_opts.new_line);
            i = last_line - 1;
        }

        // Go scanner.GetECMAPositionOfLineAndByteOffset
        let line_starts = &*source_file.ecma_line_map();
        let line_start = compute_position_of_line_and_byte_offset(line_starts, i, 0);
        let line_end = if i < last_line_of_file {
            compute_position_of_line_and_byte_offset(line_starts, i + 1, 0)
        } else {
            text.len() as i32
        };

        // Go `unicode.IsSpace` is the Unicode White_Space property, like
        // `char::is_whitespace`.
        let line_content =
            text[line_start as usize..line_end as usize].trim_end_matches(char::is_whitespace); // trim from end
        let line_content = line_content.replace('\t', " "); // convert tabs to single spaces

        // Output the gutter and the actual contents of the line.
        write_str(writer, indent);
        write_str(writer, GUTTER_STYLE_SEQUENCE);
        write_str(writer, &go_pad(&(i + 1).to_string(), gutter_width, false));
        write_str(writer, RESET_ESCAPE_SEQUENCE);
        write_str(writer, GUTTER_SEPARATOR);
        write_str(writer, &line_content);
        write_str(writer, &format_opts.new_line);

        // Output the gutter and the error span for the line using tildes.
        write_str(writer, indent);
        write_str(writer, GUTTER_STYLE_SEQUENCE);
        write_str(writer, &go_pad("", gutter_width, false));
        write_str(writer, RESET_ESCAPE_SEQUENCE);
        write_str(writer, GUTTER_SEPARATOR);
        write_str(writer, squiggle_color);
        if i == first_line {
            // If we're on the last line, then limit it to the last character of the last line.
            // Otherwise, we'll just squiggle the rest of the line, giving 'slice' no end position.
            let last_char_for_line = if i == last_line {
                last_line_char
            } else {
                utf16_len(&line_content)
            };

            // Fill with spaces until the first character,
            // then squiggle the remainder of the line.
            write_str(writer, &go_repeat(" ", first_line_char));
            write_str(
                writer,
                &go_repeat("~", last_char_for_line - first_line_char),
            );
        } else if i == last_line {
            // Squiggle until the final character.
            write_str(writer, &go_repeat("~", last_line_char));
        } else {
            // Squiggle the entire line.
            write_str(writer, &go_repeat("~", utf16_len(&line_content)));
        }

        write_str(writer, RESET_ESCAPE_SEQUENCE);
        i += 1;
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:366 WriteFlattenedDiagnosticMessage
// PORT: also Go `WriteFlattenedASTDiagnosticMessage` (:338): the port takes
// the ast diagnostic and wraps it.
pub fn write_flattened_diagnostic_message(
    writer: &Writer,
    diagnostic: &Diagnostic,
    newline: &str,
    locale: &Locale,
) {
    write_str(writer, &diagnostic.localize(locale));

    for chain in AstDiagnostic(diagnostic).message_chain() {
        flatten_diagnostic_message_chain(writer, &chain, newline, locale, 1);
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:374 flattenDiagnosticMessageChain
fn flatten_diagnostic_message_chain(
    writer: &Writer,
    chain: &Diagnostic,
    new_line: &str,
    locale: &Locale,
    level: usize,
) {
    write_str(writer, new_line);
    for _ in 0..level {
        write_str(writer, "  ");
    }

    write_str(writer, &chain.localize(locale));
    for child in AstDiagnostic(chain).message_chain() {
        flatten_diagnostic_message_chain(writer, &child, new_line, locale, level + 1);
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:388 diagnosticPrefix (tsgo#4712)
// diagnosticPrefix returns the prefix shown before a diagnostic's code, e.g. "TS" for compiler
// diagnostics or a content mapper's custom source for its diagnostics.
fn diagnostic_prefix(diagnostic: AstDiagnostic<'_>) -> &str {
    let source = diagnostic.source();
    if !source.is_empty() {
        return source;
    }
    "TS"
}

// Go: diagnosticwriter/diagnosticwriter.go:395 getCategoryFormat
fn get_category_format(category: Category) -> &'static str {
    match category {
        Category::Error => FOREGROUND_COLOR_ESCAPE_RED,
        Category::Warning => FOREGROUND_COLOR_ESCAPE_YELLOW,
        Category::Suggestion => FOREGROUND_COLOR_ESCAPE_GREY,
        Category::Message => FOREGROUND_COLOR_ESCAPE_BLUE,
        _ => crate::core::go_panic("Unhandled diagnostic category".to_string()),
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:409 FormattedWriter
pub type FormattedWriter = fn(output: &Writer, text: &str, format_style: &str);

// Go: diagnosticwriter/diagnosticwriter.go:411 writeWithStyleAndReset
fn write_with_style_and_reset(output: &Writer, text: &str, format_style: &str) {
    write_str(output, format_style);
    write_str(output, text);
    write_str(output, RESET_ESCAPE_SEQUENCE);
}

// Go: diagnosticwriter/diagnosticwriter.go:417 WriteLocation
// PORT: `file` is a `FileLike` or a source file node.
pub fn write_location(
    output: &Writer,
    file: impl Into<FileLike>,
    pos: i32,
    format_opts: Option<&FormattingOptions>,
    write_with_style_and_reset: FormattedWriter,
) {
    let file = file.into();
    let (first_line, first_char) = get_ecma_line_and_utf16_character_of_file_position(&file, pos);
    let relative_file_name = match format_opts {
        Some(format_opts) => {
            convert_to_relative_path(file.file_name(), &format_opts.compare_paths_options)
        }
        None => file.file_name().to_string(),
    };

    write_with_style_and_reset(output, &relative_file_name, FOREGROUND_COLOR_ESCAPE_CYAN);
    write_str(output, ":");
    write_with_style_and_reset(
        output,
        &(first_line + 1).to_string(),
        FOREGROUND_COLOR_ESCAPE_YELLOW,
    );
    write_str(output, ":");
    write_with_style_and_reset(
        output,
        &(first_char + 1).to_string(),
        FOREGROUND_COLOR_ESCAPE_YELLOW,
    );
}

// Some of these lived in watch.ts, but they're not specific to the watch API.

// Go: diagnosticwriter/diagnosticwriter.go:435 ErrorSummary
// PORT: the lists borrow the diagnostics.
struct ErrorSummary<'a> {
    total_error_count: i32,
    global_errors: Vec<&'a Diagnostic>,
    errors_by_file: FxHashMap<FileLike, Vec<&'a Diagnostic>>,
    sorted_files: Vec<FileLike>,
}

// Go: diagnosticwriter/diagnosticwriter.go:442 WriteErrorSummaryText
pub fn write_error_summary_text(
    output: &Writer,
    all_diagnostics: &[Diagnostic],
    format_opts: &FormattingOptions,
) {
    // Roughly corresponds to 'getErrorSummaryText' from watch.ts

    let error_summary = get_error_summary(all_diagnostics);
    let total_error_count = error_summary.total_error_count;
    if total_error_count == 0 {
        return;
    }

    let first_file = error_summary.sorted_files.first();
    let first_file_name = pretty_path_for_file_error(
        first_file,
        first_file
            .and_then(|file| error_summary.errors_by_file.get(file))
            .map(Vec::as_slice)
            .unwrap_or_default(),
        format_opts,
    );
    let num_erroring_files = error_summary.errors_by_file.len();

    let locale = &format_opts.locale;
    let message = if total_error_count == 1 {
        // Special-case a single error.
        if !error_summary.global_errors.is_empty() || first_file_name.is_empty() {
            message_localize(diag::Found_1_error, locale, &[])
        } else {
            message_localize(diag::Found_1_error_in_0, locale, &args![first_file_name])
        }
    } else {
        match num_erroring_files {
            // No file-specific errors.
            0 => message_localize(diag::Found_0_errors, locale, &args![total_error_count]),
            // One file with errors.
            1 => message_localize(
                diag::Found_0_errors_in_the_same_file_starting_at_Colon_1,
                locale,
                &args![total_error_count, first_file_name],
            ),
            // Multiple files with errors.
            _ => message_localize(
                diag::Found_0_errors_in_1_files,
                locale,
                &args![total_error_count, num_erroring_files],
            ),
        }
    };
    write_str(output, &format_opts.new_line);
    write_str(output, &message);
    write_str(output, &format_opts.new_line);
    write_str(output, &format_opts.new_line);
    if num_erroring_files > 1 {
        write_tabular_errors_display(output, &error_summary, format_opts);
        write_str(output, &format_opts.new_line);
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:489 getErrorSummary
// PORT: Go calls `File()` twice for each diagnostic. For a content-mapped
// file each call makes a new `originalTextFile`, so each such diagnostic has
// its own entry (tsgo#4712). One call per diagnostic gives the same entries.
fn get_error_summary(diags: &[Diagnostic]) -> ErrorSummary<'_> {
    let mut total_error_count = 0;
    let mut global_errors = Vec::new();
    let mut errors_by_file: FxHashMap<FileLike, Vec<&Diagnostic>> = FxHashMap::default();
    // The files in the order of their first diagnostic.
    let mut sorted_files: Vec<FileLike> = Vec::new();

    for diagnostic in diags {
        if diagnostic.category != Category::Error {
            continue;
        }

        total_error_count += 1;
        match AstDiagnostic(diagnostic).file() {
            None => {
                global_errors.push(diagnostic);
            }
            Some(file) => {
                let file_errors = errors_by_file.entry(file.clone()).or_default();
                if file_errors.is_empty() {
                    sorted_files.push(file);
                }
                file_errors.push(diagnostic);
            }
        }
    }

    // !!!
    // Need an ordered map here, but sorting for consistency.
    // Go: diagnosticwriter/diagnosticwriter.go:488 slices.SortedFunc(maps.Keys(errorsByFile), ...)
    // PORT: Go compares the bytes of the names (see `compare_go_bytes`). Go
    // sorts the keys in map order, so the entries of one content-mapped file
    // (same name) come in any order. Here the sort starts from diagnostic
    // order.
    crate::gostd::slices::sort_func(&mut sorted_files, |a, b| {
        compare_go_bytes(a.file_name(), b.file_name()) as i32
    });

    ErrorSummary {
        total_error_count,
        global_errors,
        errors_by_file,
        sorted_files,
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:524 writeTabularErrorsDisplay
fn write_tabular_errors_display(
    output: &Writer,
    error_summary: &ErrorSummary<'_>,
    format_opts: &FormattingOptions,
) {
    let sorted_files = &error_summary.sorted_files;

    let mut max_errors = 0;
    for errors_for_file in error_summary.errors_by_file.values() {
        max_errors = max_errors.max(errors_for_file.len());
    }

    // !!!
    // TODO (drosen): This was never localized.
    // Should make this better.
    let header_row = message_localize(diag::Errors_Files, &format_opts.locale, &[]);
    let left_column_heading_length = header_row.split(' ').next().unwrap_or_default().len() as i32;
    let length_of_biggest_error_count = max_errors.to_string().len() as i32;
    let left_padding_goal = left_column_heading_length.max(length_of_biggest_error_count);
    let header_padding = (length_of_biggest_error_count - left_column_heading_length).max(0);

    write_str(output, &go_repeat(" ", header_padding));
    write_str(output, &header_row);
    write_str(output, &format_opts.new_line);

    for file in sorted_files {
        let file_errors = &error_summary.errors_by_file[file];
        let error_count = file_errors.len();

        write_str(
            output,
            &format!(
                "{}  ",
                go_pad(&error_count.to_string(), left_padding_goal, false)
            ),
        );
        write_str(
            output,
            &pretty_path_for_file_error(Some(file), file_errors, format_opts),
        );
        write_str(output, &format_opts.new_line);
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:555 prettyPathForFileError
fn pretty_path_for_file_error(
    file: Option<&FileLike>,
    file_errors: &[&Diagnostic],
    format_opts: &FormattingOptions,
) -> String {
    let Some(file) = file else {
        return String::new();
    };
    if file_errors.is_empty() {
        return String::new();
    }
    let line = get_ecma_line_of_file_position(file, AstDiagnostic(file_errors[0]).pos());
    let mut file_name = file.file_name().to_string();
    if path_is_absolute(&file_name)
        && path_is_absolute(&format_opts.compare_paths_options.current_directory)
    {
        file_name = convert_to_relative_path(file.file_name(), &format_opts.compare_paths_options);
    }
    format!(
        "{}{}:{}{}",
        file_name,
        FOREGROUND_COLOR_ESCAPE_GREY,
        line + 1,
        RESET_ESCAPE_SEQUENCE,
    )
}

// Go: diagnosticwriter/diagnosticwriter.go:576 WriteFormatDiagnostic
pub fn write_format_diagnostic(
    output: &Writer,
    diagnostic: &Diagnostic,
    format_opts: &FormattingOptions,
) {
    let wrapped = AstDiagnostic(diagnostic);
    if let Some(file) = wrapped.file() {
        let (line, character) =
            get_ecma_line_and_utf16_character_of_file_position(&file, wrapped.pos());
        let file_name = file.file_name();
        let relative_file_name =
            convert_to_relative_path(file_name, &format_opts.compare_paths_options);
        write_str(
            output,
            &format!("{}({},{}): ", relative_file_name, line + 1, character + 1),
        );
    }

    write_str(
        output,
        &format!(
            "{} {}{}: ",
            diagnostic.category.name(),
            diagnostic_prefix(wrapped),
            diagnostic.code
        ),
    );
    write_flattened_diagnostic_message(
        output,
        diagnostic,
        &format_opts.new_line,
        &format_opts.locale,
    );
    write_str(output, &format_opts.new_line);
}

// Go: diagnosticwriter/diagnosticwriter.go:570 WriteFormatDiagnostics
pub fn write_format_diagnostics_to(
    output: &Writer,
    diagnostics: &[Diagnostic],
    format_opts: &FormattingOptions,
) {
    for diagnostic in diagnostics {
        write_format_diagnostic(output, diagnostic, format_opts);
    }
}

// Go: diagnosticwriter/diagnosticwriter.go:589 FormatDiagnosticsStatusWithColorAndTime
pub fn format_diagnostics_status_with_color_and_time(
    output: &Writer,
    time: &str,
    diag: &Diagnostic,
    format_opts: &FormattingOptions,
) {
    write_str(output, "[");
    write_with_style_and_reset(output, time, FOREGROUND_COLOR_ESCAPE_GREY);
    write_str(output, "] ");
    write_flattened_diagnostic_message(output, diag, &format_opts.new_line, &format_opts.locale);
}

// Go: diagnosticwriter/diagnosticwriter.go:596 FormatDiagnosticsStatusAndTime
pub fn format_diagnostics_status_and_time(
    output: &Writer,
    time: &str,
    diag: &Diagnostic,
    format_opts: &FormattingOptions,
) {
    write_str(output, &format!("{time} - "));
    write_flattened_diagnostic_message(output, diag, &format_opts.new_line, &format_opts.locale);
}

// Go: diagnosticwriter/diagnosticwriter.go:606 TryClearScreen
pub fn try_clear_screen(output: &Writer, diag: &Diagnostic, options: &CompilerOptions) -> bool {
    // Go: diagnosticwriter/diagnosticwriter.go:596 ScreenStartingCodes
    let screen_starting_codes = [
        diag::Starting_compilation_in_watch_mode.code() as i32,
        diag::File_change_detected_Starting_incremental_compilation.code() as i32,
    ];
    if !options.preserve_watch_output.is_true()
        && !options.extended_diagnostics.is_true()
        && !options.diagnostics.is_true()
        && screen_starting_codes.contains(&diag.code)
    {
        write_str(output, "\x1B[2J\x1B[3J\x1B[H"); // Clear screen and move cursor to home position
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// Go standard library helpers used above
// ---------------------------------------------------------------------------

/// Go `fmt.Sprintf("%*s", width, s)`, or `"%-*s"` when `left` is true. Go
/// pads to `width` runes, and a negative width pads on the right.
fn go_pad(s: &str, width: i32, left: bool) -> String {
    let left = left || width < 0;
    let width = width.unsigned_abs() as usize;
    if left {
        format!("{s:<width$}")
    } else {
        format!("{s:>width$}")
    }
}

// Go: strings/strings.go:597 Repeat (go1.27.1)
/// Go `strings.Repeat`, which panics on a negative count.
// PORT: the Go panic ends the run with Go's exit code 2 (`core::go_panic`),
// not the port crash code 70. `--pretty` reaches it in Go too
// (diagnosticwriter.go:335), when a squiggle ends before it starts.
fn go_repeat(s: &str, count: i32) -> String {
    match usize::try_from(count) {
        Ok(count) => s.repeat(count),
        Err(_) => crate::core::go_panic("strings: negative Repeat count".to_string()),
    }
}

#[cfg(test)]
mod tests {
    /// Go `strings.Repeat` panics on a negative count. `--pretty` reaches it
    /// when a squiggle ends before it starts (diagnosticwriter.go:335), and
    /// Go ends the run with exit code 2. It is a Go panic, not a port gap
    /// (exit 70).
    #[test]
    fn go_repeat_with_a_negative_count_is_a_go_panic() {
        assert_eq!(super::go_repeat("~", 2), "~~");
        let payload = std::panic::catch_unwind(|| super::go_repeat("~", -1))
            .expect_err("a negative count panics");
        let panic = payload
            .downcast_ref::<crate::core::GoPanic>()
            .expect("a Go panic");
        assert_eq!(panic.message, "strings: negative Repeat count");
    }
}
