//! The hints of the pin's errors that no other family takes (DIA-005): a
//! note of what to do for each code (`notes`), and an edit where the text
//! and the check say what it is:
//!
//! - of any phase, the token the error is at, removed or rewritten
//!   ([`span_edit`]): a modifier, a `?`, a `_`, the zeros of a number;
//! - an assignment to a `const` (TS2588): `let` where it is declared;
//! - an assignment to a read-only member (TS2540): what makes it so, the
//!   `readonly` removed from a declaration of the program;
//! - type arguments of what takes none (TS2315, TS2558), removed;
//! - a call of what is no function (TS2349, TS6234): the empty `()` removed;
//! - a function tested for truth (TS2774), called; a class called (TS2348),
//!   constructed; a class that `extends` an interface (TS2689), which it
//!   `implements`;
//! - an operand of arithmetic that is a text (TS2362, TS2363): converted;
//! - what `for…of` or a spread cannot read (TS2488): the values of an
//!   object, the count of a number;
//! - a text the pin has a suggestion for (TS2820), written;
//! - a class that lacks members of an interface (TS2420): the interface;
//! - a spread of `a && { … }` (TS2698): `a ? { … } : {}` (I-772);
//! - the type argument of `JSON.parse` (TS2558): `as`;
//! - a comparison with `NaN` (TS2845): `Number.isNaN`;
//! - a value of type `unknown` (TS18046, TS2571): the test its use needs;
//! - a comparison of `typeof` with a text it never gives (TS2367): the
//!   texts it does.

mod notes;

use submilli_front_end::compiler_error::CompilerFailure;

use super::Hinter;
use crate::ast::{Ast, skip_parentheses};
use crate::diagnostic::Help;
use crate::frontend::diagnosticwriter::FileLike;
use crate::prelude::{
    FileText, ModifierFlags, Node, SignatureKind, SymbolId, SyntaxKind, TypeFlags,
};
use crate::scanner_util::{get_token_pos_of_node, skip_trivia};

pub(super) use notes::note;

/// The work of one advice: its note, and the questions its edit asks.
const ADVICE: u64 = 512;

/// The most parents an advice reads for the construct an error is in.
const AROUND: usize = 64;

/// One edit of a file's text, by the text's offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TextEdit {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) text: String,
    pub(super) label: String,
}

/// The edit of an error that is a token too many, or one written otherwise,
/// from `start` to `end` of `text`.
pub(super) fn span_edit(
    code: i32,
    args: &[String],
    text: &str,
    start: usize,
    end: usize,
) -> Option<TextEdit> {
    let token = text.get(start..end)?;
    let after = text.get(end..)?;
    let spaces = after
        .len()
        .saturating_sub(after.trim_start_matches(' ').len());
    let remove = |start: usize, end: usize, what: &str| TextEdit {
        start,
        end,
        text: String::new(),
        label: format!("remove {what}"),
    };
    match code {
        // A modifier, with the space after it.
        1024 | 1028 | 1030 | 1070 | 1071 | 1089 | 1090 if is_word(token) => Some(remove(
            start,
            end.checked_add(spaces)?,
            &format!("`{token}`"),
        )),
        // The `?` of a parameter, at the error or after the name it is at.
        1047 | 1051 if token == "?" => Some(remove(start, end, "the `?`")),
        1015 => {
            let mark = end.checked_add(spaces)?;
            text.get(mark..)?.starts_with('?').then_some(())?;
            Some(remove(end, mark.checked_add(1)?, "the `?`"))
        }
        1009 if token == "," => Some(remove(start, end, "the comma")),
        6188 | 6189 if token == "_" => Some(remove(start, end, "the `_`")),
        // A constructor's return type, with the `:` before it.
        1093 => {
            let before = text.get(..start)?.trim_end();
            let colon = before.strip_suffix(':')?.trim_end().len();
            Some(remove(colon, end, "the return type"))
        }
        1121 => {
            // (The message writes the `-` before the number, which stays; of
            // `- 017`, the span starts at the space between.)
            let digits = token.find(|c: char| c.is_ascii_digit())?;
            Some(TextEdit {
                start: start.checked_add(digits)?,
                end,
                text: args.first()?.trim_start_matches('-').to_string(),
                label: "write the octal number as TypeScript does".to_string(),
            })
        }
        1489 => {
            let digits = token.trim_start_matches('0');
            let zeros = token.len().checked_sub(digits.len())?;
            // (Of zeros alone, one is the number.)
            let zeros = if digits.starts_with(|c: char| c.is_ascii_digit()) {
                zeros
            } else {
                zeros.checked_sub(1)?
            };
            Some(remove(
                start,
                start.checked_add(zeros)?,
                "the leading zeros",
            ))
        }
        _ => None,
    }
}

fn is_word(token: &str) -> bool {
    !token.is_empty() && token.chars().all(|c| c.is_ascii_lowercase())
}

/// Whether an error of `code` gets its note.
pub(super) fn advises(code: i32) -> bool {
    notes::NOTES
        .binary_search_by_key(&code, |(code, _)| *code)
        .is_ok()
}

impl Hinter<'_, '_, '_, '_> {
    /// The hints of `diagnostic`, of the file `root`, reported at `node`:
    /// the deepest node that ends where its span does, or holds it.
    pub(super) fn advice(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        node: Option<Node>,
    ) -> Result<Vec<Help>, CompilerFailure> {
        if !self.work.charge(ADVICE) {
            return Ok(Vec::new());
        }
        let code = diagnostic.code;
        if code == 2698
            && let Some(node) = node
        {
            let value = if node.kind(self.ast) == SyntaxKind::SpreadAssignment {
                node.expression(self.ast)
            } else {
                node
            };
            let helps = self.conditional(root, value, "{}", false)?;
            if !helps.is_empty() {
                return Ok(helps);
            }
        }
        let mut helps = Vec::new();
        let own = match node {
            Some(node) => match code {
                2540 => self.read_only(node)?,
                2367 => self.typeof_texts(node),
                2488 => self.not_iterable(diagnostic, node),
                2571 | 18_046 => self.unknown_test(diagnostic, root, node),
                2349 => self.no_value_left(node),
                2558 if diagnostic.message_args.first().is_some_and(|n| n == "0") => {
                    Some("remove the type arguments: it declares no type parameter".to_string())
                }
                _ => None,
            },
            None => None,
        };
        if code == 2558
            && let Some(node) = node
        {
            let parsed = self.parsed_as(root, node)?;
            if !parsed.is_empty() {
                return Ok(parsed);
            }
        }
        let text = own.or_else(|| note(code, &diagnostic.message_args));
        helps.extend(text.map(|text| Help::Note { text }));
        let edit = match (code, node) {
            (2588, Some(node)) => self.declared_by_let(node)?,
            (2540, Some(node)) => self.made_writable(node)?,
            (2315 | 2558, Some(node)) => self.without_type_arguments(diagnostic, root, node)?,
            (2349 | 6234, Some(node)) => self.without_call(root, node)?,
            (2348, Some(_)) => self.inserted(root, diagnostic.pos, "new ", "construct it")?,
            (2774, Some(node)) => self.called(root, node)?,
            (2689, Some(node)) => self.implementing(root, node)?,
            (2845, Some(node)) => self.is_nan(root, node)?,
            (2362 | 2363, Some(node)) => self.operand(diagnostic, root, node)?,
            (2488, Some(node)) => self.values_of(root, node)?,
            (2820, Some(node)) => self.suggested(diagnostic, node)?,
            (2420, Some(node)) => self.implemented(diagnostic, node)?,
            _ => self.edit_of_span(diagnostic, root)?,
        };
        helps.extend(edit);
        Ok(helps)
    }

    /// The repairs of `JSON.parse<T>(text)`: the value it gives, checked by
    /// `as T`.
    fn parsed_as(&mut self, root: Node, node: Node) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let call = self.around(node, |ast, node| {
            node.kind(ast) == SyntaxKind::CallExpression && !node.type_arguments(ast).is_empty()
        });
        let Some(call) = call else {
            return Ok(Vec::new());
        };
        let callee = call.expression(ast);
        let is_parse = callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && callee.name(ast).text(ast) == "parse"
            && callee.expression(ast).kind(ast) == SyntaxKind::Identifier
            && callee.expression(ast).text(ast) == "JSON";
        let (Some(ty), Some(argument)) = (
            call.type_arguments(ast).first(),
            call.arguments(ast).first(),
        ) else {
            return Ok(Vec::new());
        };
        if !is_parse {
            return Ok(Vec::new());
        }
        let mut helps = vec![Help::Note {
            text: "`JSON.parse` takes no type: parse the text, then check the value by `as`, `JSON.parse(text) as T`, which throws where the value is no `T`".to_string(),
        }];
        if let (Some(ty), Some(argument), Some(span)) = (
            self.short_source(root, ty),
            self.short_source(root, argument),
            self.span_of(call)?,
        ) && call.arguments(ast).len() == 1
        {
            let cast = format!("JSON.parse({argument}) as {ty}");
            // (`as` binds looser than a member's read, or an operator.)
            let parent = call.parent(ast);
            let is_whole = match parent.kind(ast) {
                SyntaxKind::VariableDeclaration
                | SyntaxKind::ReturnStatement
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::ArrowFunction => true,
                SyntaxKind::CallExpression => parent.expression(ast) != call,
                _ => false,
            };
            helps.push(Help::Rewrite {
                span,
                replacement: if is_whole { cast } else { format!("({cast})") },
                label: "parse, then check the type".to_string(),
            });
        }
        Ok(helps)
    }

    /// The [`span_edit`] of `diagnostic`.
    fn edit_of_span(
        &self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
    ) -> Result<Option<Help>, CompilerFailure> {
        let text = self.text(root);
        let (Ok(start), Ok(end)) = (
            usize::try_from(diagnostic.pos),
            usize::try_from(diagnostic.end),
        ) else {
            return Ok(None);
        };
        let Some(edit) = span_edit(diagnostic.code, &diagnostic.message_args, &text, start, end)
        else {
            return Ok(None);
        };
        self.rewritten(root, edit.start, edit.end, edit.text, edit.label)
    }

    fn text(&self, root: Node) -> FileText {
        FileLike::Source(root).text(self.ast)
    }

    /// The rewrite of the bytes from `start` to `end` of the file `root`.
    fn rewritten(
        &self,
        root: Node,
        start: usize,
        end: usize,
        replacement: String,
        label: String,
    ) -> Result<Option<Help>, CompilerFailure> {
        let (Ok(start), Ok(end)) = (i32::try_from(start), i32::try_from(end)) else {
            return Ok(None);
        };
        Ok(Some(Help::Rewrite {
            span: self.files.span(root, start, end)?,
            replacement,
            label,
        }))
    }

    fn inserted(
        &self,
        root: Node,
        at: i32,
        text: &str,
        label: &str,
    ) -> Result<Option<Help>, CompilerFailure> {
        Ok(Some(Help::Rewrite {
            span: self.files.span(root, at, at)?,
            replacement: text.to_string(),
            label: label.to_string(),
        }))
    }

    /// The nearest node around `node`, itself included, of which `is` holds.
    fn around(&mut self, node: Node, is: impl Fn(&Ast, Node) -> bool) -> Option<Node> {
        let ast = self.ast;
        let mut at = node;
        for _ in 0..AROUND {
            if at.is_nil() {
                return None;
            }
            if is(ast, at) {
                return Some(at);
            }
            self.work.spend(1);
            at = at.parent(ast);
        }
        None
    }

    /// The declaration the reference `node` reads, in a file of the program.
    fn declared_at(&mut self, node: Node) -> Option<(SymbolId, Node)> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier | SyntaxKind::StringLiteral
        ) {
            return None;
        }
        self.checker.begin_query();
        let symbol = self.checker.get_symbol_at_location(node, true);
        if symbol.is_nil() {
            return None;
        }
        let symbol = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(symbol);
        let declaration = self.checker.sym(symbol).value_declaration;
        (!declaration.is_nil()).then_some((symbol, declaration))
    }

    /// The file of `declaration`, when it is one of the caller's.
    fn caller_file(&self, declaration: Node) -> Option<Node> {
        let root = crate::ast::get_source_file_of_node(self.ast, declaration);
        (root.is_some() && self.files.is_source(root)).then_some(root)
    }

    /// TS2588: the `const` of the variable `node` names, by `let`.
    fn declared_by_let(&mut self, node: Node) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let Some((_, declaration)) = self.declared_at(node) else {
            return Ok(None);
        };
        let Some(list) = self.around(declaration, |ast, node| {
            node.kind(ast) == SyntaxKind::VariableDeclarationList
        }) else {
            return Ok(None);
        };
        let Some(root) = self.caller_file(declaration) else {
            return Ok(None);
        };
        let start = get_token_pos_of_node(ast, list, root, false);
        let Ok(start) = usize::try_from(start) else {
            return Ok(None);
        };
        let is_const = self
            .text(root)
            .get(start..)
            .is_some_and(|text| text.starts_with("const"));
        if !is_const {
            return Ok(None);
        }
        let end = start.saturating_add("const".len());
        self.rewritten(
            root,
            start,
            end,
            "let".to_string(),
            "declare it by `let`".to_string(),
        )
    }

    /// TS2540: what makes the member `node` read-only.
    fn read_only(&mut self, node: Node) -> Result<Option<String>, CompilerFailure> {
        let ast = self.ast;
        let name = crate::sources::text_of(node.text(ast));
        let by_type = format!(
            "the value is read by a type that makes each member read-only, as `Readonly<T>` does: build a new value with the change, `{{ ...value, {name}: next }}`, or declare it by `T` itself"
        );
        let Some((_, declaration)) = self.declared_at(node) else {
            // (A member of a mapped type has no declaration of its own.)
            let is_member = node.kind(ast) == SyntaxKind::Identifier
                && self.checker.get_symbol_at_location(node, true).is_some();
            return Ok(is_member.then_some(by_type));
        };
        if self.caller_file(declaration).is_none() {
            return Ok(Some(format!(
                "the runtime gives `{name}` its value: build a new value in place of writing to it"
            )));
        }
        let is_static = crate::ast::has_syntactic_modifier(ast, declaration, ModifierFlags::STATIC);
        Ok(match declaration.kind(ast) {
            SyntaxKind::GetAccessor => Some(format!(
                "`{name}` has a getter alone: add a setter to the class, `set {name}(value: T) {{ … }}`, or change the field it reads"
            )),
            SyntaxKind::EnumMember => Some(
                "the members of an enum are fixed: hold the value that changes in a variable"
                    .to_string(),
            ),
            SyntaxKind::PropertyDeclaration if is_static => Some(format!(
                "a `static readonly` field is written where it is declared alone: remove `readonly` from the declaration of `{name}` if it changes"
            )),
            SyntaxKind::PropertyDeclaration | SyntaxKind::Parameter => Some(format!(
                "a `readonly` field is assigned in the constructor of its own class alone: remove `readonly` from the declaration of `{name}` if it changes later"
            )),
            SyntaxKind::VariableDeclaration | SyntaxKind::FunctionDeclaration => Some(format!(
                "a module's exports are read-only to the modules that import it: export a function from it that changes `{name}`, and call that"
            )),
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                Some(format!(
                    "`as const` makes each member read-only: build a new value with the change, `{{ ...value, {name}: next }}`, or declare the value by a type of its own in place of `as const`"
                ))
            }
            SyntaxKind::PropertySignature
                if !crate::ast::has_syntactic_modifier(
                    ast,
                    declaration,
                    ModifierFlags::READONLY,
                ) =>
            {
                Some(by_type)
            }
            _ => None,
        })
    }

    /// TS2540: the declaration of the member `node` without its `readonly`.
    fn made_writable(&mut self, node: Node) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let Some((_, declaration)) = self.declared_at(node) else {
            return Ok(None);
        };
        let Some(root) = self.caller_file(declaration) else {
            return Ok(None);
        };
        let modifiers = declaration.modifiers(ast);
        let modifiers: Vec<Node> = modifiers.nodes(ast).iter().take(AROUND).collect();
        // (A parameter of the constructor is a field by its modifier.)
        if declaration.kind(ast) == SyntaxKind::Parameter && modifiers.len() < 2 {
            return Ok(None);
        }
        let Some(readonly) = modifiers
            .into_iter()
            .find(|modifier| modifier.kind(ast) == SyntaxKind::ReadonlyKeyword)
        else {
            return Ok(None);
        };
        let start = get_token_pos_of_node(ast, readonly, root, false);
        let (Ok(start), Ok(end)) = (usize::try_from(start), usize::try_from(readonly.end(ast)))
        else {
            return Ok(None);
        };
        // (The blanks after it, and no comment.)
        let text = self.text(root);
        let after = text.get(end..).unwrap_or("");
        let end = end.saturating_add(
            after
                .len()
                .saturating_sub(after.trim_start_matches([' ', '\t']).len()),
        );
        self.rewritten(
            root,
            start,
            end,
            String::new(),
            "remove `readonly` from its declaration".to_string(),
        )
    }

    /// TS2315, and TS2558 of what takes no type argument: the `<…>` removed.
    fn without_type_arguments(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        node: Node,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        if diagnostic.code == 2558
            && diagnostic.message_args.first().map(String::as_str) != Some("0")
        {
            return Ok(None);
        }
        // The error is at the first of the list (TS2558), or at the reference
        // that has it: an argument may have a list of its own.
        let holder = self.around(node, |ast, node| {
            let arguments = node.type_arguments(ast);
            let at = if diagnostic.code == 2558 {
                arguments.first()
            } else {
                (!arguments.is_empty()).then_some(node)
            };
            at.is_some_and(|at| get_token_pos_of_node(ast, at, root, false) == diagnostic.pos)
        });
        let Some(holder) = holder else {
            return Ok(None);
        };
        let arguments = holder.type_arguments(ast);
        let (Some(first), Some(last)) = (arguments.first(), arguments.last()) else {
            return Ok(None);
        };
        let text = self.text(root);
        let mut close = skip_trivia(&text, last.end(ast));
        let at = |pos: i32| usize::try_from(pos).ok().and_then(|pos| text.get(pos..));
        if at(close).is_some_and(|rest| rest.starts_with(',')) {
            close = skip_trivia(&text, close.saturating_add(1));
        }
        let open = first.pos(ast).saturating_sub(1);
        let is_list = at(open).is_some_and(|rest| rest.starts_with('<'))
            && at(close).is_some_and(|rest| rest.starts_with('>'));
        let (Ok(start), Ok(end)) = (
            usize::try_from(open),
            usize::try_from(close.saturating_add(1)),
        ) else {
            return Ok(None);
        };
        if !is_list {
            return Ok(None);
        }
        self.rewritten(
            root,
            start,
            end,
            String::new(),
            "remove the type arguments".to_string(),
        )
    }

    /// TS2349 at the callee `node` of the type `never`: the tests before it
    /// leave no value to call.
    fn no_value_left(&mut self, node: Node) -> Option<String> {
        let facts = self.checker.typed_facts().expression(node)?;
        self.checker
            .ty(facts.ty)
            .flags
            .intersects(TypeFlags::NEVER)
            .then(|| {
                "the tests before the call leave the function no value (its type here is `never`), so the call never runs: remove it, or correct the test".to_string()
            })
    }

    /// TS2349 and TS6234 at the callee `node`: the call of no arguments
    /// removed, of a value that is no function in any of its types.
    fn without_call(&mut self, root: Node, node: Node) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let call = self.around(node, |ast, node| {
            node.kind(ast) == SyntaxKind::CallExpression
        });
        let Some(call) = call.filter(|call| {
            call.arguments(ast).is_empty()
                && call.type_arguments(ast).is_empty()
                && call.expression(ast).end(ast) == node.end(ast)
        }) else {
            return Ok(None);
        };
        // (A name called is more often the wrong name: only a member is read
        // where other languages call it, `items.length()`.)
        if call.expression(ast).kind(ast) != SyntaxKind::PropertyAccessExpression {
            return Ok(None);
        }
        self.checker.begin_query();
        let callee = self.checker.get_type_of_expression(call.expression(ast));
        let flags = self.checker.ty(callee).flags;
        if flags.intersects(
            TypeFlags::UNION
                .union(TypeFlags::ANY)
                .union(TypeFlags::UNKNOWN)
                .union(TypeFlags::NEVER),
        ) {
            return Ok(None);
        }
        let (Ok(start), Ok(end)) = (
            usize::try_from(call.expression(ast).end(ast)),
            usize::try_from(call.end(ast)),
        ) else {
            return Ok(None);
        };
        self.rewritten(
            root,
            start,
            end,
            String::new(),
            "remove the `()`: it is read, not called".to_string(),
        )
    }

    /// TS2774: the function `node` names, called, where it takes no argument.
    fn called(&mut self, root: Node, node: Node) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let end = node.end(ast);
        let mut tested = node;
        while tested.parent(ast).is_some()
            && tested.parent(ast).kind(ast) == SyntaxKind::PropertyAccessExpression
            && tested.parent(ast).end(ast) == end
        {
            self.work.spend(1);
            tested = tested.parent(ast);
        }
        if !crate::ast::is_expression_node(ast, tested) {
            return Ok(None);
        }
        self.checker.begin_query();
        let ty = self.checker.get_type_of_expression(tested);
        if !self.is_called_with_nothing(ty) {
            return Ok(None);
        }
        self.inserted(root, end, "()", "call it")
    }

    /// Whether `ty` has a signature that takes no argument.
    pub(super) fn is_called_with_nothing(&mut self, ty: crate::prelude::TypeId) -> bool {
        let signatures = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
        self.work.spend(super::count(signatures.len()));
        signatures
            .iter()
            .take(AROUND)
            .any(|&signature| self.checker.get_min_argument_count(signature) == 0)
    }

    /// TS2689: the `extends` of the clause of `node`, by `implements`.
    fn implementing(&mut self, root: Node, node: Node) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let Some(clause) = self.around(node, |ast, node| {
            node.kind(ast) == SyntaxKind::HeritageClause
        }) else {
            return Ok(None);
        };
        // (A class that implements another too would get two clauses.)
        if clause.parent(ast).heritage_clauses(ast).nodes(ast).len() != 1 {
            return Ok(None);
        }
        let start = get_token_pos_of_node(ast, clause, root, false);
        let Ok(start) = usize::try_from(start) else {
            return Ok(None);
        };
        self.rewritten(
            root,
            start,
            start.saturating_add("extends".len()),
            "implements".to_string(),
            "implement the interface".to_string(),
        )
    }

    /// TS2845: the comparison `node` with `NaN`, by `Number.isNaN`.
    fn is_nan(&mut self, root: Node, node: Node) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression {
            return Ok(None);
        }
        let is_nan = |side: Node| {
            let side = skip_parentheses(ast, side);
            side.kind(ast) == SyntaxKind::Identifier && side.text(ast) == "NaN"
        };
        let value = if is_nan(node.right(ast)) {
            node.left(ast)
        } else {
            node.right(ast)
        };
        let not = match node.operator_token(ast).kind(ast) {
            SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::EqualsEqualsToken => "",
            _ => "!",
        };
        let Some(value) = self.short_source(root, skip_parentheses(ast, value)) else {
            return Ok(None);
        };
        let Some(span) = self.span_of(node)? else {
            return Ok(None);
        };
        Ok(Some(Help::Rewrite {
            span,
            replacement: format!("{not}Number.isNaN({value})"),
            label: "test for `NaN`".to_string(),
        }))
    }

    /// TS2367 of a `typeof` compared with a text it never gives.
    fn typeof_texts(&mut self, node: Node) -> Option<String> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression {
            return None;
        }
        [node.left(ast), node.right(ast)]
            .into_iter()
            .any(|side| skip_parentheses(ast, side).kind(ast) == SyntaxKind::TypeOfExpression)
            .then(|| {
                "`typeof` gives one of `\"string\"`, `\"number\"`, `\"boolean\"`, `\"bigint\"`, `\"function\"`, `\"object\"`, `\"symbol\"` and `\"undefined\"`: an array is tested by `Array.isArray(value)`, `null` by `=== null`, a class by `instanceof`".to_string()
            })
    }

    /// TS18046 and TS2571: the test that gives the value `node` of type
    /// `unknown` the type its use needs.
    fn unknown_test(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        node: Node,
    ) -> Option<String> {
        let ast = self.ast;
        let name = diagnostic
            .message_args
            .first()
            .filter(|name| name.len() <= 60 && !name.contains('\n'))
            .map(|name| crate::sources::text_of(name));
        let (name, held) = match name {
            Some(name) => (name, String::new()),
            // An expression that no test narrows is held first.
            None => {
                let source = self.short_source(root, node)?;
                (
                    "value".to_string(),
                    format!("hold it first, `const value: unknown = {source};`, and "),
                )
            }
        };
        // (The deepest node of `o.a` is its name.)
        let end = node.end(ast);
        let mut read = node;
        while read.parent(ast).is_some()
            && read.parent(ast).end(ast) == end
            && matches!(
                read.parent(ast).kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ParenthesizedExpression
            )
        {
            self.work.spend(1);
            read = read.parent(ast);
        }
        let parent = read.parent(ast);
        if parent.is_nil() {
            return None;
        }
        let test = match parent.kind(ast) {
            // (No test, and no `as`, tells what a function takes.)
            SyntaxKind::CallExpression if parent.expression(ast) == read => {
                return Some(
                    "declare the value by the type of the function where it comes from, `name: (a: A) => R`: no test tells what a function takes"
                        .to_string(),
                );
            }
            SyntaxKind::ElementAccessExpression
                if parent.expression(ast) == read
                    && super::conversions::is_text_literal(
                        ast,
                        parent.argument_expression(ast),
                    ) =>
            {
                let key = self.short_source(root, parent.argument_expression(ast))?;
                format!("typeof {name} === \"object\" && {name} !== null && {key} in {name}")
            }
            SyntaxKind::ElementAccessExpression if parent.expression(ast) == read => {
                format!("Array.isArray({name})")
            }
            SyntaxKind::SpreadElement | SyntaxKind::ForOfStatement => {
                format!("Array.isArray({name})")
            }
            SyntaxKind::PropertyAccessExpression => {
                let member = crate::sources::text_of(parent.name(ast).text(ast));
                return Some(format!(
                    "{held}narrow `{name}` before reading `{member}`: `if (typeof {name} === \"string\") {{ … }}`, `if (Array.isArray({name})) {{ … }}`, or for an object `if (typeof {name} === \"object\" && {name} !== null && \"{member}\" in {name}) {{ … }}`"
                ));
            }
            SyntaxKind::BinaryExpression
                if parent.operator_token(ast).kind(ast) == SyntaxKind::PlusToken =>
            {
                return Some(format!(
                    "{held}narrow `{name}` before the `+`: `if (typeof {name} === \"number\") {{ … }}`, or `if (typeof {name} === \"string\") {{ … }}` to join texts"
                ));
            }
            SyntaxKind::BinaryExpression
                if parent.operator_token(ast).kind(ast) == SyntaxKind::InKeyword =>
            {
                format!("typeof {name} === \"object\" && {name} !== null")
            }
            SyntaxKind::BinaryExpression
            | SyntaxKind::PrefixUnaryExpression
            | SyntaxKind::PostfixUnaryExpression => format!("typeof {name} === \"number\""),
            _ => return None,
        };
        Some(format!(
            "{held}narrow `{name}` before this use: `if ({test}) {{ … }}`"
        ))
    }

    /// The expression that ends where `node` does and starts at the error.
    fn expression_at(&mut self, root: Node, node: Node, pos: i32) -> Node {
        let ast = self.ast;
        let end = node.end(ast);
        let mut at = node;
        while get_token_pos_of_node(ast, at, root, false) > pos {
            let parent = at.parent(ast);
            if parent.is_nil() || parent.end(ast) != end {
                break;
            }
            self.work.spend(1);
            at = parent;
        }
        at
    }

    /// TS2362 and TS2363: the operand converted, where it is a text.
    fn operand(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        root: Node,
        node: Node,
    ) -> Result<Option<Help>, CompilerFailure> {
        let node = self.expression_at(root, node, diagnostic.pos);
        // (`text *= 2` writes to it, and `Number("abc")` is no number.)
        if !crate::ast::is_expression_node(self.ast, node)
            || crate::ast::is_assignment_target(self.ast, node)
            || super::conversions::is_text_literal(self.ast, skip_parentheses(self.ast, node))
        {
            return Ok(None);
        }
        self.checker.begin_query();
        let ty = self.checker.get_type_of_expression(node);
        if !self.checker.ty(ty).flags.intersects(TypeFlags::STRING_LIKE) {
            return Ok(None);
        }
        let (Some(source), Some(span)) = (self.short_source(root, node), self.span_of(node)?)
        else {
            return Ok(None);
        };
        Ok(Some(Help::Rewrite {
            span,
            replacement: format!("Number({source})"),
            label: super::conversions::TEXT_TO_NUMBER.to_string(),
        }))
    }

    /// TS2488 of a number.
    fn not_iterable(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        node: Node,
    ) -> Option<String> {
        // (At a pattern the message alone names the type.)
        if diagnostic
            .message_args
            .first()
            .is_some_and(|ty| ty == "unknown")
        {
            return Some("test that the value is an array first: `if (Array.isArray(value)) { … }`, or check its type, `value as string[]`".to_string());
        }
        if !crate::ast::is_expression_node(self.ast, node) {
            return None;
        }
        self.checker.begin_query();
        let ty = self.checker.get_type_of_expression(node);
        let flags = self.checker.ty(ty).flags;
        if flags.intersects(TypeFlags::NUMBER_LIKE) {
            Some("a number has no items: count with `for (let i = 0; i < n; i++) { … }`, or make an array of the counts, `Array.from({ length: n }, (_, i) => i)`".to_string())
        } else {
            None
        }
    }

    /// TS2488 of an object of the program's own fields: its values.
    fn values_of(&mut self, root: Node, node: Node) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier || !crate::ast::is_expression_node(ast, node) {
            return Ok(None);
        }
        // (A pattern reads an object by its fields.)
        if !matches!(
            node.parent(ast).kind(ast),
            SyntaxKind::ForOfStatement | SyntaxKind::SpreadElement
        ) {
            return Ok(None);
        }
        self.checker.begin_query();
        let ty = self.checker.get_type_of_expression(node);
        if !self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT)
            || !self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CALL)
                .is_empty()
        {
            return Ok(None);
        }
        let (Some(source), Some(span)) = (self.short_source(root, node), self.span_of(node)?)
        else {
            return Ok(None);
        };
        let (replacement, label) = if reads_pairs(ast, node.parent(ast)) {
            (
                format!("Object.entries({source})"),
                "read each key of the object with its value",
            )
        } else {
            (
                format!("Object.values({source})"),
                "read the object's values (`Object.entries` gives each key with its value)",
            )
        };
        Ok(Some(Help::Rewrite {
            span,
            replacement,
            label: label.to_string(),
        }))
    }

    /// TS2820: the literal written as the pin suggests.
    fn suggested(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        node: Node,
    ) -> Result<Option<Help>, CompilerFailure> {
        let Some(suggestion) = diagnostic.message_args.get(2) else {
            return Ok(None);
        };
        let Some(checked) = self.checked_against(node) else {
            return Ok(None);
        };
        if checked.value.kind(self.ast) != SyntaxKind::StringLiteral {
            return Ok(None);
        }
        Ok(self.span_of(checked.value)?.map(|span| Help::Rewrite {
            span,
            replacement: suggestion.clone(),
            label: "write the text the type has".to_string(),
        }))
    }

    /// TS2420: the declaration of the interface the class does not fit.
    fn implemented(
        &mut self,
        diagnostic: &crate::prelude::Diagnostic,
        node: Node,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let Some(class) = self.around(node, |ast, node| {
            matches!(
                node.kind(ast),
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
            )
        }) else {
            return Ok(None);
        };
        self.checker.begin_query();
        for clause in class.heritage_clauses(ast).nodes(ast).iter() {
            for named in clause.types(ast).nodes(ast).iter().take(AROUND) {
                let ty = self.checker.get_type_from_type_node(named);
                let shown = super::repairs::scope::shown_type(self.checker, &mut self.work, ty);
                if shown.as_ref() == diagnostic.message_args.get(1) && shown.is_some() {
                    return self.lifted_help(ty);
                }
            }
        }
        Ok(None)
    }
}

/// Whether the statement `node` is a `for…of` whose item is a pattern of two
/// (`const [key, value]`).
fn reads_pairs(ast: &Ast, node: Node) -> bool {
    if node.kind(ast) != SyntaxKind::ForOfStatement {
        return false;
    }
    let declared = node.initializer(ast);
    if declared.is_nil() || declared.kind(ast) != SyntaxKind::VariableDeclarationList {
        return false;
    }
    declared
        .declarations(ast)
        .nodes(ast)
        .first()
        .map(|declaration| declaration.name(ast))
        .is_some_and(|name| {
            name.kind(ast) == SyntaxKind::ArrayBindingPattern && name.elements(ast).len() == 2
        })
}
