//! The hints of the syntax errors (DIA-005): what the parser says of a
//! program it could not read is a token it expected, or that it met one it
//! did not, and TypeScript checks nothing more of the program. Each gets:
//!
//! - of a word or a token of another language (`def`, `elif`, `->`), what
//!   TypeScript writes for it (`words`);
//! - of a parameter that a modifier alone on its line names, where the
//!   modifier goes;
//! - else, of a message that names a token or a kind of token alone, how the
//!   construct the parser was reading is written (`forms`);
//! - else the code's note (`advice`).
//!
//! The first error of a file also gets an edit where one is certain: the
//! token the message expects, the other language's word replaced, a token
//! removed. The file is parsed with the edit made, and the edit is offered
//! only where that leaves no error, or fewer and none up to the end of the
//! line. An error after another on its line says that it may follow from it.
//!
//! The work is one walk of the file for the nodes the errors are at, and at
//! most [`EDITS`] parses of a file, within the budgets of `rank::Work` and
//! `repairs::checked`.

mod forms;
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::arithmetic_side_effects
)]
mod tests;
mod words;

use std::collections::BTreeMap;

use submilli_front_end::compiler_error::CompilerFailure;

use super::advice::{Joined, TextEdit, joined_modifier, note, span_edit};
use super::rank::Work;
use super::repairs::{Checked, nodes_holding};
use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Help};
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{Node, SyntaxKind};
use crate::sources::Files;

/// The work of the hints of one program's syntax errors, the parses of the
/// edits aside.
const WORK: u64 = 20_000_000;

/// The most edits tried of one file.
const EDITS: usize = 4;

/// The most operators read around the token before an `->`.
const OPERATORS: usize = 8;

/// The codes whose message says what the parser expected and not of what
/// construct: TS1003 (an identifier), TS1005 (a token), TS1109 (an
/// expression), TS1141 (a module's name), TS1144 (a body).
const FORMED: [i32; 5] = [1003, 1005, 1109, 1141, 1144];

/// The codes of an error at, or right after, a word that TypeScript does not
/// know.
const WORDED: [i32; 12] = [
    1003, 1005, 1109, 1127, 1128, 1135, 1144, 1146, 1434, 1435, 1472, 18_016,
];

/// The words that stand between the parts of an expression or a declaration,
/// not at the start of a statement.
const INFIX: [&str; 4] = ["and", "or", "not", "mut"];

/// The words that a parenthesis follows, as it does a function's name: the
/// parser reads a call, and reports what comes after it.
const CALLED: [&str; 6] = ["elif", "elseif", "elsif", "foreach", "unless", "until"];

/// The quotes of printed text.
const PRINTED_QUOTES: [char; 4] = ['“', '”', '‘', '’'];

/// Adds the hints of each syntax error of `reported` (the parser's, in the
/// order they were projected) to its projection in `projected`, the same
/// index of it.
///
/// # Errors
///
/// An internal failure when a span of a hint is outside its file, or the OS
/// gives no entropy.
pub(crate) fn attach_syntax(
    ast: &Ast,
    files: &Files<'_>,
    reported: &[crate::prelude::Diagnostic],
    projected: &mut [Diagnostic],
) -> Result<(), CompilerFailure> {
    let mut by_file: BTreeMap<Node, Vec<usize>> = BTreeMap::new();
    for (index, diagnostic) in reported.iter().enumerate() {
        if files.is_source(diagnostic.file) {
            by_file.entry(diagnostic.file).or_default().push(index);
        }
    }
    if by_file.is_empty() {
        return Ok(());
    }
    let mut work = Work::new(WORK);
    let mut checked = Checked::new()?;
    for (root, indexes) in by_file {
        let text = FileLike::Source(root).text(ast);
        let mut errors: Vec<SyntaxError<'_>> = indexes
            .into_iter()
            .filter_map(|index| SyntaxError::of(index, reported.get(index)?, &text))
            .collect();
        errors.sort_by_key(|error| (error.start, error.index));
        // The parser was in the construct of the token before the error.
        let mut spans: Vec<(usize, usize, usize)> = errors
            .iter()
            .map(|error| (error.before.saturating_sub(1), error.before, error.index))
            .collect();
        spans.sort_unstable();
        let Some(nodes) = nodes_holding(ast, root, &spans, &mut work) else {
            return Ok(());
        };
        let mut last: Option<usize> = None;
        for (place, error) in errors.iter().enumerate() {
            let same_line = last.replace(error.start).is_some_and(|last| {
                text.get(last..error.start)
                    .is_some_and(|between| !between.contains('\n'))
            });
            let node = nodes.get(&error.index).copied();
            let text_of_note = if same_line {
                Some(
                    "it may follow from the error before it on this line: repair that one first"
                        .to_string(),
                )
            } else {
                error.note(ast, node, &mut work)
            };
            if work.spent() {
                return Ok(());
            }
            let edit = if place == 0 {
                offered(ast, root, files, error, node, errors.len(), &mut checked)
            } else {
                None
            };
            let Some(target) = projected.get_mut(error.index) else {
                continue;
            };
            target
                .help
                .extend(text_of_note.map(|text| Help::Note { text }));
            if let Some(edit) = edit
                && let (Ok(start), Ok(end)) = (i32::try_from(edit.start), i32::try_from(edit.end))
            {
                target.help.push(Help::Rewrite {
                    span: files.span(root, start, end)?,
                    replacement: edit.text,
                    label: edit.label,
                });
            }
        }
    }
    Ok(())
}

/// One syntax error of a file.
struct SyntaxError<'t> {
    index: usize,
    code: i32,
    args: &'t [String],
    text: &'t str,
    start: usize,
    end: usize,
    /// The end of the token before the error (the comments after it aside).
    before: usize,
}

impl<'t> SyntaxError<'t> {
    fn of(index: usize, diagnostic: &'t crate::prelude::Diagnostic, text: &'t str) -> Option<Self> {
        // (The pin puts TS1121 of `- 017` a byte before the number, which may be
        // within a space of several bytes.)
        let start = text.floor_char_boundary(usize::try_from(diagnostic.pos).ok()?);
        let end = text.ceil_char_boundary(usize::try_from(diagnostic.end).ok()?);
        Some(Self {
            index,
            code: diagnostic.code,
            args: &diagnostic.message_args,
            text,
            start,
            end,
            before: text.get(..start)?.trim_end().len(),
        })
    }

    /// The token the message expects, where it names one.
    fn expected(&self) -> &'t str {
        match self.code {
            1005 => self.args.first().map_or("", String::as_str),
            1144 => "{",
            _ => "",
        }
    }

    /// What to write in its place, or the construct's own form.
    fn note(&self, ast: &Ast, node: Option<Node>, work: &mut Work) -> Option<String> {
        if let Some((_, word)) = self.foreign(ast, node) {
            return Some(word.note.to_string());
        }
        if let Some(joined) = self.modifier_alone(ast, node) {
            return Some(joined.text);
        }
        if self.code == 1121
            && let Some(octal) = self.args.first()
            && self.text.get(self.end..)?.starts_with('n')
        {
            return Some(format!(
                "write `{octal}n`, or remove the leading zeros for a decimal `bigint`"
            ));
        }
        if FORMED.contains(&self.code)
            && let Some(form) = self.construct(ast, node, work)
        {
            return Some(form.to_string());
        }
        note(self.code, self.args)
    }

    /// A parameter named by a modifier that is alone at the end of its line,
    /// before an error that a `,` is missing, and the edit that joins it to
    /// the parameter it was written for (DIA-008).
    fn modifier_alone(&self, ast: &Ast, node: Option<Node>) -> Option<Joined> {
        let node = node?;
        let parameter = if node.kind(ast) == SyntaxKind::Parameter {
            node
        } else {
            node.parent(ast)
        };
        let is_name = self.expected() == ","
            && parameter.is_some()
            && parameter.kind(ast) == SyntaxKind::Parameter
            && parameter.parent(ast).kind(ast) == SyntaxKind::Constructor
            && usize::try_from(parameter.name(ast).end(ast)) == Ok(self.before);
        is_name
            .then(|| joined_modifier(self.text, self.before, "parameter"))
            .flatten()
            .filter(|joined| joined.word != "static")
    }

    /// The form of the innermost construct around the token before the error
    /// that takes what the message expects.
    fn construct(&self, ast: &Ast, node: Option<Node>, work: &mut Work) -> Option<&'static str> {
        let mut at = node?;
        while at.is_some() && work.charge(1) {
            // (A name alone has no type arguments to separate.)
            let is_name = matches!(
                at.kind(ast),
                SyntaxKind::TypeReference | SyntaxKind::ExpressionWithTypeArguments
            ) && at.type_arguments(ast).is_empty();
            if !is_name && let Some(form) = forms::form(at.kind(ast), self.expected()) {
                return Some(form);
            }
            // What is around a statement is not what the parser was reading,
            // but for the block it ends.
            if self.expected() == ";" && at.kind(ast) == SyntaxKind::Block {
                return None;
            }
            at = at.parent(ast);
        }
        None
    }

    /// The word or the token of another language at the error, or right
    /// before it, and where it starts.
    fn foreign(&self, ast: &Ast, node: Option<Node>) -> Option<(usize, &'static words::Word)> {
        if !WORDED.contains(&self.code) {
            return None;
        }
        // The token the error is at, or whose second character it is at.
        for start in [Some(self.start), self.start.checked_sub(1)]
            .into_iter()
            .flatten()
        {
            let Some(rest) = self.text.get(start..) else {
                continue;
            };
            if let Some(token) = words::TOKENS.iter().find(|token| {
                rest.starts_with(token.word) && (start == self.start || token.word.len() == 2)
            }) {
                let token = if token.word == "->" {
                    self.arrow(ast, node).unwrap_or(token)
                } else {
                    token
                };
                return Some((start, token));
            }
        }
        let is_letter = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        let here = self.text.get(self.start..)?;
        let here = here.split(|c| !is_letter(c)).next()?;
        let earlier = self.text.get(..self.before)?;
        let from = earlier
            .char_indices()
            .rev()
            .take_while(|(_, c)| is_letter(*c))
            .last()
            .map(|(at, _)| at);
        let previous = from.and_then(|from| Some((from, earlier.get(from..)?)));
        [Some((self.start, here)), previous]
            .into_iter()
            .flatten()
            .find_map(|(start, word)| {
                let entry = words::word(word)?;
                (INFIX.contains(&word) || self.starts_statement(start)).then_some((start, entry))
            })
            .or_else(|| self.called())
    }

    /// What an `->` after the token of `node` stands for, where it is not
    /// before the type a function returns (`f() -> R { … }`).
    fn arrow(&self, ast: &Ast, node: Option<Node>) -> Option<&'static words::Word> {
        if self.expected() == "=>" {
            return Some(words::ARROW_FUNCTION);
        }
        let node = node.filter(|node| node.is_some())?;
        let is_clause = |node: Node| {
            node.is_some()
                && matches!(
                    node.kind(ast),
                    SyntaxKind::CaseClause | SyntaxKind::DefaultClause
                )
        };
        match node.kind(ast) {
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::CallSignature => None,
            _ => {
                // (The parser reads the token as a `-` and a `>`.)
                let mut at = node;
                for _ in 0..OPERATORS {
                    if at.is_nil() || is_clause(at) {
                        break;
                    }
                    at = at.parent(ast);
                    if at.is_some() && at.kind(ast) != SyntaxKind::BinaryExpression {
                        break;
                    }
                }
                Some(if is_clause(at) {
                    words::ARROW_CLAUSE
                } else {
                    words::ARROW_MEMBER
                })
            }
        }
    }

    /// The last word of [`CALLED`] before the error on its line that starts
    /// the line, or follows the `}` of the block before it.
    fn called(&self) -> Option<(usize, &'static words::Word)> {
        let line = self.text.get(..self.start)?;
        let from = line.rfind('\n').map_or(0, |at| at.saturating_add(1));
        let line = line.get(from..)?;
        let (at, word) = CALLED
            .iter()
            .filter_map(|word| {
                let (at, _) = line.rmatch_indices(word).find(|(at, _)| {
                    let before = line.get(..*at).map_or("", str::trim_end);
                    let after = line.get(at.saturating_add(word.len())..).unwrap_or("");
                    (before.is_empty() || before.ends_with('}'))
                        && after.trim_start().starts_with('(')
                })?;
                Some((at, *word))
            })
            .max()?;
        Some((from.checked_add(at)?, words::word(word)?))
    }

    /// Whether the text at `start` may be the first of a statement: it is on
    /// a line of its own, or after the end of another.
    fn starts_statement(&self, start: usize) -> bool {
        let Some(before) = self.text.get(..start) else {
            return false;
        };
        let trimmed = before.trim_end();
        trimmed.is_empty()
            || trimmed.ends_with(['{', '}', ';', ')'])
            || before
                .get(trimmed.len()..)
                .is_some_and(|space| space.contains('\n'))
    }

    /// The end of the line of the error.
    fn line_end(&self) -> usize {
        let rest = self.text.get(self.end..).unwrap_or("");
        self.end
            .saturating_add(rest.find('\n').unwrap_or(rest.len()))
    }

    /// The edits that may repair it, the likeliest first.
    fn edits(&self, ast: &Ast, root: Node, node: Option<Node>) -> Vec<TextEdit> {
        if let Some((start, word)) = self.foreign(ast, node) {
            return self.reworded(start, word).into_iter().collect();
        }
        if let Some(joined) = self.modifier_alone(ast, node) {
            return vec![joined.edit];
        }
        if self.code == 1002 {
            return self.closed_string(ast, root, node);
        }
        if let Some(edit) = span_edit(self.code, self.args, self.text, self.start, self.end) {
            return vec![edit];
        }
        let expected = self.expected();
        // (`let x = 1 y;`: whether a second variable or a second statement
        // was meant, the text does not tell.)
        let declares = node.is_some_and(|node| {
            let around = if node.kind(ast) == SyntaxKind::VariableDeclaration {
                node
            } else {
                node.parent(ast)
            };
            around.is_some() && around.kind(ast) == SyntaxKind::VariableDeclaration
        });
        if expected.is_empty() || expected == "," && declares {
            return Vec::new();
        }
        let at_end = self.text.get(self.start..).is_some_and(str::is_empty);
        let (replacement, label) = match expected {
            "}" if at_end => (
                "\n}".to_string(),
                "write the missing `}` (the block may end earlier)".to_string(),
            ),
            "=>" | "=" | "{" | "from" | "while" | "as" | "is" | "in" | "of" => (
                format!(" {expected}"),
                format!("write the missing `{expected}`"),
            ),
            _ => (
                expected.to_string(),
                format!("write the missing `{expected}`"),
            ),
        };
        let mut places = vec![self.before];
        if self.start != self.before {
            places.push(self.start);
        }
        places
            .into_iter()
            .map(|at| TextEdit {
                start: at,
                end: at,
                text: replacement.clone(),
                label: label.clone(),
            })
            .collect()
    }

    /// The word or the token of another language at `start`, replaced by
    /// TypeScript's.
    fn reworded(&self, start: usize, word: &words::Word) -> Option<TextEdit> {
        let words::Written::As(written) = word.written else {
            return None;
        };
        let end = start.checked_add(word.word.len())?;
        if word.word.starts_with(PRINTED_QUOTES) {
            return self.plain_quotes(start);
        }
        let rest = self.text.get(end..)?;
        let spaces = rest
            .len()
            .saturating_sub(rest.trim_start_matches(' ').len());
        // (`not done` is `!done`, `let mut n` is `let n`.)
        let end = if matches!(written, "" | "!") {
            end.saturating_add(spaces)
        } else {
            end
        };
        // (`f() -> T` is `f(): T`.)
        let start = if written == ":" {
            self.trimmed(start)
        } else {
            start
        };
        Some(TextEdit {
            start,
            end,
            text: written.to_string(),
            label: if written.is_empty() {
                format!("remove `{}`", word.word)
            } else {
                format!("write `{written}` for `{}`", word.word)
            },
        })
    }

    /// The strings between quotes of printed text from `start` to the end of
    /// the line, by plain quotes: what a plain string or a comment holds, and
    /// the quotes within such a string, stay.
    fn plain_quotes(&self, start: usize) -> Option<TextEdit> {
        let line = self.text.get(start..self.line_end())?;
        let mut written = String::new();
        let mut done = 0_usize;
        let mut chars = line.char_indices();
        while let Some((at, open)) = chars.next() {
            let (pair, plain) = match open {
                '“' | '”' => (['“', '”'], '"'),
                '‘' | '’' => (['‘', '’'], '\''),
                '"' | '\'' | '`' => {
                    let mut is_escaped = false;
                    chars.by_ref().find(|(_, c)| {
                        let ends = *c == open && !is_escaped;
                        is_escaped = *c == '\\' && !is_escaped;
                        ends
                    });
                    continue;
                }
                // (A comment, or a regular expression.)
                '/' => break,
                _ => continue,
            };
            let Some((close, last)) = chars.by_ref().find(|(_, c)| pair.contains(c)) else {
                break;
            };
            written.push_str(line.get(done..at)?);
            written.push(plain);
            written.push_str(line.get(at.checked_add(open.len_utf8())?..close)?);
            written.push(plain);
            done = close.checked_add(last.len_utf8())?;
        }
        (done > 0).then(|| TextEdit {
            start,
            end: start.saturating_add(done),
            text: written,
            label: "write plain quotes".to_string(),
        })
    }

    /// The end of the text before `at` without the spaces after it.
    fn trimmed(&self, at: usize) -> usize {
        self.text
            .get(..at)
            .map_or(at, |before| before.trim_end_matches(' ').len())
    }

    /// The quote a string lacks, before the punctuation that ends the line,
    /// or at its end.
    fn closed_string(&self, ast: &Ast, root: Node, node: Option<Node>) -> Vec<TextEdit> {
        let Some(node) = node.filter(|node| node.kind(ast) == SyntaxKind::StringLiteral) else {
            return Vec::new();
        };
        let start = crate::scanner_util::get_token_pos_of_node(ast, node, root, false);
        let Some(line) = usize::try_from(start)
            .ok()
            .and_then(|start| self.text.get(start..self.start))
        else {
            return Vec::new();
        };
        let Some(quote) = line.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            return Vec::new();
        };
        let ending = line.trim_end_matches([';', ',', ')', ']', '}', ' ', '\r']);
        let inside = self
            .start
            .saturating_sub(line.len().saturating_sub(ending.len()));
        // (A string of punctuation alone ends at the line's end.)
        let mut places = Vec::new();
        if ending.len() > 1 {
            places.push(inside);
        }
        if inside != self.start {
            places.push(self.start);
        }
        places
            .into_iter()
            .map(|at| TextEdit {
                start: at,
                end: at,
                text: quote.to_string(),
                label: "end the string".to_string(),
            })
            .collect()
    }
}

/// The first edit of the file's first error `error`, of `errors`, that the
/// parser takes; none in a file whose text is not the caller's.
fn offered(
    ast: &Ast,
    root: Node,
    files: &Files<'_>,
    error: &SyntaxError<'_>,
    node: Option<Node>,
    errors: usize,
    checked: &mut Checked,
) -> Option<TextEdit> {
    let text = error.text;
    let file = files.file_of(root)?;
    files.caller_text(file).filter(|caller| *caller == text)?;
    let line_end = error.line_end();
    error
        .edits(ast, root, node)
        .into_iter()
        .take(EDITS)
        .find(|edit| {
            let (Some(before), Some(after)) = (text.get(..edit.start), text.get(edit.end..)) else {
                return false;
            };
            let Some(left) = checked.errors([before, &edit.text, after]) else {
                return false;
            };
            // The rest of the text moved by what the edit wrote.
            let from = text.len().saturating_sub(line_end);
            let length = [before, &edit.text, after]
                .iter()
                .map(|part| part.len())
                .fold(0, usize::saturating_add);
            left.first
                .is_none_or(|first| left.count < errors && first > length.saturating_sub(from))
        })
}
