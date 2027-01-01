//! The install-time overrides of a package's `config` module (INT-134,
//! D-754), as upstream's front end applies a request's `config`
//! (`package_config`, `front_end::check_package`): with overrides (an
//! empty map too), the `config` module is a list of parameters, each
//! `export const name[: string | number | boolean] = <literal>;` (a
//! default) or `export declare const name: string | number | boolean;` (a
//! required one), and the module the package is checked with gives each
//! parameter its override or its default as the initializer of an
//! `export const`. An override of no parameter, one that is no value of
//! its parameter's type, a required parameter given none, or a module of
//! another form is an error, and nothing is checked, as upstream's front
//! end stops. A package of no `config` module takes no override.
//!
//! Upstream substitutes the module's tokens and keeps the author's spans.
//! This compiler checks text, so the substitution edits the module's text
//! in place: a `declare` keyword becomes spaces, and an override's literal
//! is written over the default's (or, ` = <literal>`, after a required
//! parameter's type), padded with spaces to the default's length. Each
//! region written is an [`Edit`] of the module's source, which gives every
//! span of the text back in the author's (`sources`): the literal's is its
//! default's place (upstream's too), a required parameter's the place
//! after its type, and what follows a literal longer than its place is
//! where the author wrote it.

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

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::rc::Rc;

use submilli_front_end::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_front_end::{Diagnostic, FileId, Severity, Span};

use crate::ast::{Ast, is_keyword};
use crate::frontend::diagnosticwriter::FileLike;
use crate::frontend::scanner::{Scanner, new_scanner};
use crate::prelude::{Node, SyntaxKind};
use crate::sources::{Edit, Files, literal_text};

/// The path of the module the overrides are of.
pub(crate) const CONFIG_MODULE: &str = "config";

/// The help of every error of the module's form (upstream's).
const FORM_HELP: &str = "src/config.ts accepts only exported const primitive literals and exported declare const primitive types";

/// A parameter's value.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    String(String),
    Number(f64),
    Boolean(bool),
}

impl Value {
    fn type_of(&self) -> ParameterType {
        match self {
            Self::String(_) => ParameterType::String,
            Self::Number(_) => ParameterType::Number,
            Self::Boolean(_) => ParameterType::Boolean,
        }
    }

    /// The value as a literal of the source: a string's every character
    /// that a literal cannot hold as itself escaped, a number by Rust's
    /// shortest text that reads back as it (a valid numeric literal, with
    /// its sign as a unary minus).
    fn literal(&self) -> String {
        match self {
            Self::String(text) => string_literal(text),
            Self::Number(number) => number.to_string(),
            Self::Boolean(flag) => flag.to_string(),
        }
    }
}

/// The type of a parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParameterType {
    String,
    Number,
    Boolean,
}

impl ParameterType {
    fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
        }
    }
}

/// Where an override's literal goes, by the parameter's form.
#[derive(Clone, Copy, Debug)]
enum Place {
    /// `export const name[: type] = <literal>;`: the byte range of the
    /// default (its minus too), which an override's literal replaces.
    Default((usize, usize)),
    /// `export declare const name: type;`: the byte range of the `declare`
    /// keyword, which the substitution blanks, and the empty place after
    /// the type, where ` = <literal>` goes.
    Required {
        declare: (usize, usize),
        after_type: usize,
    },
}

/// One parameter of the module: its name and where it is, its type, and
/// where an override's literal goes.
struct Parameter {
    name: String,
    /// The span of its name, where its errors are.
    span: Span,
    ty: ParameterType,
    place: Place,
}

/// The text of the `config` module `source` (the file `file`) with the
/// overrides `inputs` substituted (see the module documentation), and the
/// edits that made it, which give its spans back in `source`.
///
/// # Errors
///
/// The module's syntax errors, the first error of its form or of an
/// override, or the errors of every required parameter given no value;
/// or the parse's failure.
pub(crate) fn substituted(
    source: &str,
    file: FileId,
    inputs: &BTreeMap<String, String>,
) -> Result<(String, Vec<Edit>), CompileError> {
    // Upstream's order: its lexer's errors (the scanner's, which the
    // parse reports too), then its reader's, then (of the substituted
    // module) its parser's.
    // (A scanner's error the parse does not report, of a text it reads
    // otherwise, leaves the reader's: never an error of no diagnostic.)
    let ((read, scanner_error), syntax) = crate::front_end::read_parsed(source, file, parameters)?;
    if !syntax.is_empty() && (scanner_error || read.is_ok()) {
        return Err(crate::diagnostic::project_all(&syntax).into());
    }
    let parameters = read.map_err(IntoError::into_error)?;
    let values = resolve(&parameters, inputs, file)?;
    rewrite(source, &parameters, &values, file).map_err(CompileError::from)
}

/// The error of overrides `inputs` of a package of no `config` module:
/// each names no parameter (upstream's `resolve(&[], …)`).
///
/// # Errors
///
/// The error of the first override, by name.
pub(crate) fn check_without_module(
    inputs: &BTreeMap<String, String>,
    file: FileId,
) -> Result<(), CompileError> {
    resolve(&[], inputs, file).map(|_| ())
}

/// A token of the module as upstream's reader sees it (its lexer's
/// `TokenKind` and keywords, `interpreter/src/token.rs`).
#[derive(Clone, Debug, PartialEq)]
enum Token {
    Export,
    Const,
    /// An identifier, or a word upstream's lexer has no keyword for
    /// (`declare`, `var`, `string`, …).
    Identifier,
    Colon,
    Equals,
    Minus,
    Semicolon,
    String(String),
    Number(f64),
    Boolean(bool),
    Eof,
    /// Any other token.
    Other,
}

impl Token {
    /// The name upstream's messages give a token it expects (its
    /// `TokenKind`'s `Debug`).
    fn expected(&self) -> &'static str {
        match self {
            Self::Export => "Export",
            Self::Const => "Const",
            Self::Colon => "Colon",
            Self::Equals => "Equals",
            Self::Minus => "Minus",
            Self::Semicolon => "Semicolon",
            Self::Identifier => "Identifier",
            Self::String(_) => "StringLiteral",
            Self::Number(_) => "NumberLiteral",
            Self::Boolean(_) => "BooleanLiteral",
            Self::Eof => "Eof",
            Self::Other => "Other",
        }
    }
}

/// A token with where it is: its span in the caller's text and its byte
/// range there, and its text as written.
struct Read {
    token: Token,
    span: Span,
    text: String,
}

/// The words upstream's lexer reads as keywords of no literal
/// (`interpreter/src/token.rs`); every other word is an identifier.
const UPSTREAM_KEYWORDS: [SyntaxKind; 33] = [
    SyntaxKind::LetKeyword,
    SyntaxKind::ConstKeyword,
    SyntaxKind::FunctionKeyword,
    SyntaxKind::IfKeyword,
    SyntaxKind::ElseKeyword,
    SyntaxKind::WhileKeyword,
    SyntaxKind::DoKeyword,
    SyntaxKind::ForKeyword,
    SyntaxKind::BreakKeyword,
    SyntaxKind::ContinueKeyword,
    SyntaxKind::ReturnKeyword,
    SyntaxKind::SwitchKeyword,
    SyntaxKind::CaseKeyword,
    SyntaxKind::DefaultKeyword,
    SyntaxKind::ExportKeyword,
    SyntaxKind::VoidKeyword,
    SyntaxKind::InterfaceKeyword,
    SyntaxKind::EnumKeyword,
    SyntaxKind::InKeyword,
    SyntaxKind::TypeOfKeyword,
    SyntaxKind::ImportKeyword,
    SyntaxKind::InstanceOfKeyword,
    SyntaxKind::NewKeyword,
    SyntaxKind::TryKeyword,
    SyntaxKind::CatchKeyword,
    SyntaxKind::FinallyKeyword,
    SyntaxKind::ThrowKeyword,
    SyntaxKind::ClassKeyword,
    SyntaxKind::ExtendsKeyword,
    SyntaxKind::ImplementsKeyword,
    SyntaxKind::SuperKeyword,
    SyntaxKind::ThisKeyword,
    SyntaxKind::NullKeyword,
];

/// The tokens of a module's text: those before its end, and its end.
struct Tokens {
    read: Vec<Read>,
    end: Read,
}

/// A token as the scanner gives it, before the automatic semicolons.
struct Scanned {
    kind: SyntaxKind,
    read: Read,
    /// Whether a line break precedes it.
    line_break: bool,
}

/// The tokens of the module's text, as upstream's lexer and its automatic
/// semicolon insertion give them (`Asi`), and whether the scanner reported
/// an error (upstream's lexer's errors come before its reader's). The
/// scanner reads by context as the parser and upstream's lexer do: a `/`
/// where an operand is awaited begins a regular expression, and the `}`
/// that closes a template's substitution resumes the template.
fn tokens(ast: &Ast, root: Node, files: &Files<'_>) -> Result<(Tokens, bool), CompilerFailure> {
    let text = FileLike::Source(root).text(ast);
    let mut scanner = new_scanner(&ast.names);
    let lexed = Rc::new(Cell::new(true));
    let flag = Rc::clone(&lexed);
    scanner.set_on_error(Some(Box::new(move |_, _, _, _| flag.set(false))));
    scanner.set_text(&text);
    let mut scanned: Vec<Scanned> = Vec::new();
    // The braces open, and of each template open, the braces open where
    // its substitution began.
    let mut braces = 0usize;
    let mut templates: Vec<usize> = Vec::new();
    let end = loop {
        let mut kind = scanner.scan();
        let previous = scanned.last().map(|token| token.kind);
        match kind {
            SyntaxKind::SlashToken | SyntaxKind::SlashEqualsToken
                if previous.is_none_or(cannot_end_statement) =>
            {
                kind = scanner.re_scan_slash_token(true);
            }
            SyntaxKind::OpenBraceToken => braces = braces.saturating_add(1),
            SyntaxKind::CloseBraceToken if templates.last() == Some(&braces) => {
                kind = scanner.re_scan_template_token(false);
                if kind == SyntaxKind::TemplateTail {
                    templates.pop();
                }
            }
            SyntaxKind::CloseBraceToken => braces = braces.saturating_sub(1),
            _ => {}
        }
        if kind == SyntaxKind::TemplateHead {
            templates.push(braces);
        }
        let read = Read {
            token: token_of(kind, &scanner),
            span: files.span(root, scanner.token_start(), scanner.token_end())?,
            text: literal_text(scanner.token_text()),
        };
        if kind == SyntaxKind::EndOfFile {
            break read;
        }
        scanned.push(Scanned {
            kind,
            read,
            line_break: scanner.has_preceding_line_break(),
        });
    };
    Ok((with_semicolons(scanned, end), !lexed.get()))
}

/// The token upstream's lexer gives for the scanner's token `kind`.
fn token_of(kind: SyntaxKind, scanner: &Scanner<'_>) -> Token {
    match kind {
        SyntaxKind::EndOfFile => Token::Eof,
        SyntaxKind::ExportKeyword => Token::Export,
        SyntaxKind::ConstKeyword => Token::Const,
        SyntaxKind::ColonToken => Token::Colon,
        SyntaxKind::EqualsToken => Token::Equals,
        SyntaxKind::MinusToken => Token::Minus,
        SyntaxKind::SemicolonToken => Token::Semicolon,
        SyntaxKind::TrueKeyword => Token::Boolean(true),
        SyntaxKind::FalseKeyword => Token::Boolean(false),
        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
            Token::String(literal_text(scanner.token_value()))
        }
        SyntaxKind::NumericLiteral => Token::Number(
            submilli_tsc_core::jsnum::from_string(&literal_text(scanner.token_value())).0,
        ),
        SyntaxKind::Identifier => Token::Identifier,
        keyword if is_keyword(keyword) && !UPSTREAM_KEYWORDS.contains(&keyword) => {
            Token::Identifier
        }
        _ => Token::Other,
    }
}

/// `scanned` (and its `end`) with upstream's automatic semicolons
/// (`Asi::next_token`): one of no extent before a token on a new line
/// that cannot continue the statement (`can_continue_here`), and before
/// the end, where the token before can end a statement (`needs_semi`).
/// (The brackets, braces and headers upstream's `Asi` tracks are never
/// before the token the reader stops at: each is no token of the form.)
fn with_semicolons(scanned: Vec<Scanned>, end: Read) -> Tokens {
    let mut read: Vec<Read> = Vec::with_capacity(scanned.len());
    let mut last: Option<SyntaxKind> = None;
    let needs_semi =
        |last: Option<SyntaxKind>| last.is_some_and(|kind| !cannot_end_statement(kind));
    let mut tokens = scanned.into_iter().peekable();
    while let Some(token) = tokens.next() {
        let continues = match token.kind {
            // A clause keyword that names a property (`else:`) does not.
            SyntaxKind::ElseKeyword
            | SyntaxKind::CatchKeyword
            | SyntaxKind::FinallyKeyword
            | SyntaxKind::ExtendsKeyword
            | SyntaxKind::ImplementsKeyword => !tokens.peek().is_some_and(|next| {
                matches!(
                    next.kind,
                    SyntaxKind::ColonToken | SyntaxKind::QuestionToken
                )
            }),
            kind => can_continue(kind),
        };
        if token.line_break && !continues && needs_semi(last) {
            read.push(semicolon_at(token.read.span));
        }
        last = Some(token.kind);
        read.push(token.read);
    }
    if needs_semi(last) {
        read.push(semicolon_at(end.span));
    }
    Tokens { read, end }
}

/// A semicolon of no extent at the start of `span`.
fn semicolon_at(span: Span) -> Read {
    Read {
        token: Token::Semicolon,
        span: Span {
            file: span.file,
            start: span.start,
            end: span.start,
        },
        text: String::new(),
    }
}

/// Whether a statement cannot end on a token of the kind `kind`
/// (upstream's `cannot_end_statement`: a `;`, an opening bracket, a `,`,
/// an operator that awaits its operand, a clause keyword that awaits its
/// body).
fn cannot_end_statement(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::SemicolonToken
            | SyntaxKind::OpenBraceToken
            | SyntaxKind::OpenParenToken
            | SyntaxKind::OpenBracketToken
            | SyntaxKind::CommaToken
            | SyntaxKind::TildeToken
            | SyntaxKind::TryKeyword
            | SyntaxKind::ElseKeyword
            | SyntaxKind::DoKeyword
            | SyntaxKind::FinallyKeyword
            | SyntaxKind::CatchKeyword
    ) || awaits_operand(kind)
}

/// Whether a token of the kind `kind` awaits an operand (upstream's
/// `awaits_operand` but its `~`: `cannot_end_expression`, `=>` and a
/// class header's clause keywords).
fn awaits_operand(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::EqualsToken
            | SyntaxKind::PlusEqualsToken
            | SyntaxKind::MinusEqualsToken
            | SyntaxKind::AsteriskEqualsToken
            | SyntaxKind::SlashEqualsToken
            | SyntaxKind::PercentEqualsToken
            | SyntaxKind::AsteriskAsteriskEqualsToken
            | SyntaxKind::PlusToken
            | SyntaxKind::MinusToken
            | SyntaxKind::AsteriskToken
            | SyntaxKind::SlashToken
            | SyntaxKind::PercentToken
            | SyntaxKind::AsteriskAsteriskToken
            | SyntaxKind::EqualsEqualsEqualsToken
            | SyntaxKind::EqualsEqualsToken
            | SyntaxKind::ExclamationEqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken
            | SyntaxKind::LessThanToken
            | SyntaxKind::GreaterThanToken
            | SyntaxKind::LessThanEqualsToken
            | SyntaxKind::GreaterThanEqualsToken
            | SyntaxKind::AmpersandAmpersandToken
            | SyntaxKind::AmpersandToken
            | SyntaxKind::AmpersandEqualsToken
            | SyntaxKind::BarEqualsToken
            | SyntaxKind::CaretToken
            | SyntaxKind::CaretEqualsToken
            | SyntaxKind::BarToken
            | SyntaxKind::BarBarToken
            | SyntaxKind::QuestionToken
            | SyntaxKind::QuestionQuestionToken
            | SyntaxKind::ColonToken
            | SyntaxKind::EqualsGreaterThanToken
            | SyntaxKind::ExtendsKeyword
            | SyntaxKind::ImplementsKeyword
    )
}

/// Whether a token of the kind `kind` on a new line continues the
/// statement before it (upstream's `can_continue`: an operator that
/// awaits its operand, a member access, a call, an index, a template's
/// middle or tail; the clause keywords, which [`with_semicolons`] reads
/// with the token after them).
fn can_continue(kind: SyntaxKind) -> bool {
    awaits_operand(kind)
        || matches!(
            kind,
            SyntaxKind::DotToken
                | SyntaxKind::QuestionDotToken
                | SyntaxKind::OpenParenToken
                | SyntaxKind::OpenBracketToken
                | SyntaxKind::TemplateMiddle
                | SyntaxKind::TemplateTail
        )
}

/// The module's parameters, in order, or the first error of its form
/// (upstream's `parameters`, over [`tokens`]), and whether the scanner
/// reported an error.
fn parameters(
    ast: &Ast,
    root: Node,
    files: &Files<'_>,
) -> Result<(Result<Vec<Parameter>, Diagnostic>, bool), CompilerFailure> {
    let (tokens, scanner_error) = tokens(ast, root, files)?;
    Ok((read_parameters(&tokens), scanner_error))
}

/// The parameters `tokens` declare, or the first error of their form.
fn read_parameters(tokens: &Tokens) -> Result<Vec<Parameter>, Diagnostic> {
    let mut reader = Reader {
        tokens: &tokens.read,
        end: &tokens.end,
        at: 0,
    };
    let mut parameters = Vec::new();
    let mut names = BTreeSet::new();
    while reader.peek().token != Token::Eof {
        if reader.take(&Token::Semicolon) {
            continue;
        }
        let parameter = reader.parameter()?;
        if !names.insert(parameter.name.clone()) {
            return Err(form_error(
                parameter.span,
                format!("duplicate configuration parameter `{}`", parameter.name),
            ));
        }
        parameters.push(parameter);
    }
    Ok(parameters)
}

/// Upstream's `ConfigReader` over the module's tokens: those before the
/// end, which it reads one by one, and the end, where it stays.
struct Reader<'t> {
    tokens: &'t [Read],
    end: &'t Read,
    at: usize,
}

impl Reader<'_> {
    /// The parameter at the reader, or the error of its form (upstream's
    /// `ConfigReader::parameter`).
    fn parameter(&mut self) -> Result<Parameter, Diagnostic> {
        self.expect(&Token::Export)?;
        let declare = (self.peek().token == Token::Identifier && self.peek().text == "declare")
            .then(|| range(self.advance().span));
        self.expect(&Token::Const)?;
        let name = self.expect(&Token::Identifier)?;
        let annotated = if self.take(&Token::Colon) {
            let token = self.expect(&Token::Identifier)?;
            Some(match token.text.as_str() {
                "string" => ParameterType::String,
                "number" => ParameterType::Number,
                "boolean" => ParameterType::Boolean,
                _ => {
                    return Err(form_error(
                        token.span,
                        "configuration types must be string, number, or boolean".to_string(),
                    ));
                }
            })
        } else {
            None
        };
        let after = range(self.peek().span).0;
        let (ty, place) = if let Some(declare) = declare {
            let Some(ty) = annotated else {
                return Err(form_error(
                    name.span,
                    "required configuration needs an explicit primitive type".to_string(),
                ));
            };
            (
                ty,
                Place::Required {
                    declare,
                    after_type: self.type_end(after),
                },
            )
        } else {
            self.expect(&Token::Equals)?;
            let minus = self.take(&Token::Minus).then(|| self.previous_start());
            let literal = self.advance();
            let value = match (&literal.token, minus) {
                (Token::String(text), None) => Value::String(text.clone()),
                (Token::Number(number), _) if number.is_finite() => {
                    Value::Number(if minus.is_some() { -number } else { *number })
                }
                (Token::Boolean(flag), None) => Value::Boolean(*flag),
                _ => {
                    return Err(form_error(
                        literal.span,
                        "configuration defaults must be primitive literals".to_string(),
                    ));
                }
            };
            if annotated.is_some_and(|ty| ty != value.type_of()) {
                return Err(form_error(
                    literal.span,
                    "configuration default does not match its declared type".to_string(),
                ));
            }
            let (start, end) = range(literal.span);
            (
                annotated.unwrap_or_else(|| value.type_of()),
                Place::Default((minus.unwrap_or(start), end)),
            )
        };
        if self.peek().token != Token::Eof {
            self.expect(&Token::Semicolon)?;
        }
        Ok(Parameter {
            name: name.text,
            span: name.span,
            ty,
            place,
        })
    }

    /// The end of the type annotation just read: the end of the token
    /// before the reader (`after`, where the next begins, if there is
    /// none).
    fn type_end(&self, after: usize) -> usize {
        self.at
            .checked_sub(1)
            .and_then(|previous| self.tokens.get(previous))
            .map_or(after, |token| range(token.span).1)
    }

    /// The start of the token just read.
    fn previous_start(&self) -> usize {
        self.at
            .checked_sub(1)
            .and_then(|previous| self.tokens.get(previous))
            .map_or(0, |token| range(token.span).0)
    }

    fn peek(&self) -> &Read {
        self.tokens.get(self.at).unwrap_or(self.end)
    }

    fn advance(&mut self) -> Read {
        let read = self.peek();
        let read = Read {
            token: read.token.clone(),
            span: read.span,
            text: read.text.clone(),
        };
        if self.at < self.tokens.len() {
            self.at = self.at.saturating_add(1);
        }
        read
    }

    fn take(&mut self, token: &Token) -> bool {
        if &self.peek().token != token {
            return false;
        }
        self.advance();
        true
    }

    fn expect(&mut self, token: &Token) -> Result<Read, Diagnostic> {
        if &self.peek().token != token {
            return Err(form_error(
                self.peek().span,
                format!(
                    "invalid configuration declaration: expected {}",
                    token.expected()
                ),
            ));
        }
        Ok(self.advance())
    }
}

/// Each parameter's value: its override, else its default (upstream's
/// `resolve`, with `validate_inputs` first).
fn resolve(
    parameters: &[Parameter],
    inputs: &BTreeMap<String, String>,
    file: FileId,
) -> Result<BTreeMap<String, Option<Value>>, CompileError> {
    let names: BTreeSet<&str> = parameters
        .iter()
        .map(|parameter| parameter.name.as_str())
        .collect();
    for name in inputs.keys() {
        if !names.contains(name.as_str()) {
            return Err(form_error(
                Span::at(file),
                format!(
                    "unknown configuration parameter `{name}`; declare it in src/config.ts or remove the override with --reset-config {name}"
                ),
            )
            .into_error());
        }
    }
    let mut values = BTreeMap::new();
    for parameter in parameters {
        if let Some(input) = inputs.get(&parameter.name) {
            values.insert(parameter.name.clone(), Some(parse_input(parameter, input)?));
        }
    }
    let mut missing = Vec::new();
    for parameter in parameters {
        if values.contains_key(&parameter.name) {
            continue;
        }
        if let Place::Default(_) = parameter.place {
            // The default, as written.
            values.insert(parameter.name.clone(), None);
            continue;
        }
        let type_name = parameter.ty.name();
        missing.push(Diagnostic {
            severity: Severity::Error,
            span: parameter.span,
            message: format!(
                "missing required configuration parameter `{}` ({type_name})",
                parameter.name
            ),
            help: vec![format!(
                "supply --config {}=<{type_name}> for this package",
                parameter.name
            )],
            notes: Vec::new(),
        });
    }
    if !missing.is_empty() {
        return Err(missing.into());
    }
    Ok(values)
}

/// The override `input` of `parameter` as a value of its type.
fn parse_input(parameter: &Parameter, input: &str) -> Result<Value, CompileError> {
    let value = match parameter.ty {
        ParameterType::String => Some(Value::String(input.to_string())),
        ParameterType::Number => input
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(Value::Number),
        ParameterType::Boolean => input.parse::<bool>().ok().map(Value::Boolean),
    };
    value.ok_or_else(|| {
        let type_name = parameter.ty.name();
        form_error(
            parameter.span,
            format!(
                "configuration parameter `{}` requires {type_name}; supply --config {}=<{type_name}>",
                parameter.name, parameter.name
            ),
        )
        .into_error()
    })
}

/// `source` with each parameter's `declare` blanked and each override
/// written in (see the module documentation), with the regions written
/// (each the caller's value's, or the empty place after a required
/// parameter's type).
///
/// # Errors
///
/// An internal failure where a range is not in source order or not on a
/// char boundary (the ranges are the scanner's token bounds, in order).
fn rewrite(
    source: &str,
    parameters: &[Parameter],
    values: &BTreeMap<String, Option<Value>>,
    file: FileId,
) -> Result<(String, Vec<Edit>), CompilerFailure> {
    let mut out = String::with_capacity(source.len());
    let mut edits = Vec::new();
    let mut at = 0usize;
    // The text from `at` to `to`, a region in order and on char
    // boundaries.
    let region = |at: usize, to: usize| {
        source.get(at..to).ok_or_else(|| CompilerFailure::Internal {
            stage: CompilerStage::Parse,
            span: Some(Span::at(file)),
            message: format!(
                "a `config` substitution's range {at}..{to} is out of order or off a char boundary"
            ),
        })
    };
    let copy_to = |out: &mut String, at: &mut usize, to: usize| {
        out.push_str(region(*at, to)?);
        *at = to;
        Ok::<(), CompilerFailure>(())
    };
    let skip_to = |at: &mut usize, to: usize| {
        region(*at, to)?;
        *at = to;
        Ok::<(), CompilerFailure>(())
    };
    for parameter in parameters {
        let (start, end) = match parameter.place {
            Place::Default(range) => range,
            Place::Required {
                declare: (start, end),
                after_type,
            } => {
                copy_to(&mut out, &mut at, start)?;
                out.extend(std::iter::repeat_n(' ', end.saturating_sub(start)));
                skip_to(&mut at, end)?;
                (after_type, after_type)
            }
        };
        let Some(Some(value)) = values.get(&parameter.name) else {
            continue;
        };
        copy_to(&mut out, &mut at, start)?;
        let written = match parameter.place {
            Place::Default(_) => value.literal(),
            Place::Required { .. } => format!(" = {}", value.literal()),
        };
        let room = end.saturating_sub(start);
        let pad = room.saturating_sub(written.len());
        let written_at = out.len();
        out.push_str(&written);
        out.extend(std::iter::repeat_n(' ', pad));
        edits.push(Edit {
            text: (written_at, out.len()),
            caller: (start, end),
        });
        skip_to(&mut at, end)?;
    }
    copy_to(&mut out, &mut at, source.len())?;
    Ok((out, edits))
}

/// The double-quoted literal of `text`: a quote, a backslash, a line
/// terminator and every other control character escaped.
pub(crate) fn string_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len().saturating_add(2));
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{2028}' | '\u{2029}' => {
                let _ = write!(out, "\\u{:04x}", u32::from(character));
            }
            control if control.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// The byte range of `span`.
fn range(span: Span) -> (usize, usize) {
    let start = usize::try_from(span.start).unwrap_or(usize::MAX);
    let end = usize::try_from(span.end).unwrap_or(usize::MAX);
    (start, end)
}

/// The compile error of one diagnostic.
trait IntoError {
    fn into_error(self) -> CompileError;
}

impl IntoError for Diagnostic {
    fn into_error(self) -> CompileError {
        vec![self].into()
    }
}

/// An error of the module's form or of an override, with upstream's help.
fn form_error(span: Span, message: String) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        span,
        message,
        help: vec![FORM_HELP.to_string()],
        notes: Vec::new(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    /// The rewrite of `source` with the one parameter `a`, a number at
    /// `place`, overridden by 7.
    fn rewritten(source: &str, place: Place) -> Result<(String, Vec<Edit>), CompilerFailure> {
        let parameter = Parameter {
            name: "a".to_string(),
            span: Span::at(FileId(0)),
            ty: ParameterType::Number,
            place,
        };
        let values = BTreeMap::from([("a".to_string(), Some(Value::Number(7.0)))]);
        rewrite(source, &[parameter], &values, FileId(0))
    }

    #[test]
    fn a_rewrite_writes_the_override_over_its_default() {
        let (text, edits) = rewritten("export const a = 1;", Place::Default((17, 18))).unwrap();
        assert_eq!(text, "export const a = 7;");
        assert_eq!(
            edits,
            [Edit {
                text: (17, 18),
                caller: (17, 18)
            }]
        );
    }

    #[test]
    fn a_rewrite_of_a_range_out_of_order_or_off_a_char_boundary_is_an_internal_failure() {
        for (source, place) in [
            ("export const a = 1;", Place::Default((18, 17))),
            ("export const a = \"\u{e9}\";", Place::Default((17, 19))),
            (
                "export declare const a: number;",
                Place::Required {
                    declare: (7, 14),
                    after_type: 3,
                },
            ),
        ] {
            assert!(
                matches!(
                    rewritten(source, place),
                    Err(CompilerFailure::Internal {
                        stage: CompilerStage::Parse,
                        ..
                    })
                ),
                "{source}"
            );
        }
    }
}
