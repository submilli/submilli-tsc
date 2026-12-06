//! Tagged templates (INT-045, CD-016, D-341): `` tag`a${x}b` `` is a call
//! of its tag, as JavaScript makes it (`EvaluateCall` of a
//! `TaggedTemplate`): the tag is evaluated (a member tag's receiver
//! first, which the call passes as `this`), then the site's template
//! object (`GetTemplateObject`), then each substitution, in order, and the
//! tag is called with the template object first and the substitutions'
//! values after it, which is the order of the contract's call nodes.
//!
//! The pin's checker reads a tagged template as such a call too
//! (`getEffectiveCallArguments`: a synthetic first argument of the type
//! `TemplateStringsArray`, then the substitutions), resolves its signature
//! at the template expression's node and reports its errors as at a call's
//! (`getErrorNodeForCallNode`: the tag, or a member tag's name). So every
//! call path of the lowering takes a tagged template: the callee is the
//! tag ([`Lowerer::callee_of`]) and the arguments are the call's
//! [`Argument`]s ([`Lowerer::call_arguments`]), which a call binds to its
//! callee's parameters as it binds written ones (`calls`), and a dispatch
//! holds as it holds written ones (`dispatch`). A tagged template has no
//! spread argument.
//!
//! The template object is the contract's `TemplateObject` (CD-016, built
//! upstream as SUB-2417): the cooked strings, `None` where a part holds an
//! escape no string holds (which only a tagged template allows, and which
//! JavaScript cooks to `undefined`; row `template-invalid-escape`), and the
//! raw strings, each part's source text with its escapes unprocessed and
//! its line terminators `\r\n` and `\r` normalized to `\n` (the template
//! raw value, TRV), each written as upstream writes literal text
//! (`literal_text`). Its type is `readonly string[]`, the contract's: the
//! contract has no `TemplateStringsArray`, which user code cannot name
//! (STC0027), and a type that is it (a generic tag's type argument) is
//! refused ([`Lowerer::is_template_strings_type`], owner EXT-001).
//!
//! The back end makes one object per node, at its first evaluation, so the
//! lowering builds one node per site: each template is lowered once, where
//! its call is, and a dispatch reads it from the temporary it holds, as it
//! reads a written argument (the validator rejects a tree with two nodes
//! for one site).

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, Type};

use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, NodeFlags, SyntaxKind, TokenFlags, TypeId};
use crate::sources::literal_text;

/// An argument of a call, as JavaScript passes it: an expression the call
/// writes, or the template object of a tagged template, given by its
/// template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Argument {
    Written(Node),
    TemplateObject(Node),
}

impl Argument {
    /// The node the argument is at: the written expression, or the
    /// template.
    pub(super) fn node(self) -> Node {
        match self {
            Self::Written(node) | Self::TemplateObject(node) => node,
        }
    }

    /// The written expression, of an argument that is one.
    pub(super) fn written(self) -> Option<Node> {
        match self {
            Self::Written(node) => Some(node),
            Self::TemplateObject(_) => None,
        }
    }
}

/// The type of every template object: `readonly string[]` (CD-016).
pub(super) fn template_object_type() -> Type {
    Type::Readonly(Box::new(Type::Array(Box::new(Type::String))))
}

impl Lowerer<'_, '_> {
    /// The callee of the call-like `node`: a call's or a `new`'s
    /// expression, or a tagged template's tag.
    pub(super) fn callee_of(&self, node: Node) -> Node {
        crate::call_like::callee_of(self.ast, node)
    }

    /// The arguments of the call-like `node`, in order: a call's or a
    /// `new`'s written ones, or a tagged template's template object and
    /// its substitutions (the pin's `getEffectiveCallArguments`).
    pub(super) fn call_arguments(&self, node: Node) -> Vec<Argument> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::TaggedTemplateExpression {
            return node.arguments(ast).iter().map(Argument::Written).collect();
        }
        let mut arguments = vec![Argument::TemplateObject(node.template(ast))];
        arguments.extend(
            crate::call_like::written_arguments(ast, node)
                .into_iter()
                .map(|(_, written)| Argument::Written(written)),
        );
        arguments
    }

    /// The stop of the tagged template `node` in an optional chain
    /// (`` o?.m`x` ``, `` f?.`x` ``), which JavaScript does not parse: the
    /// pin's grammar error at its template (TS1358,
    /// `checkGrammarTaggedTemplateChain`) covers it; hidden by a
    /// suppression directive, it is refused as "an optional chain" (no
    /// chain the lowering builds holds one, INT-062). `None` for one in no
    /// optional chain.
    pub(super) fn stop_of_tagged_template_chain(&mut self, node: Node) -> Step<Option<Stop>> {
        if !self.is_in_optional_chain(node) {
            return Ok(None);
        }
        if self.is_reported_at(node.template(self.ast))? {
            return Ok(Some(Stop::Covered));
        }
        Ok(Some(self.refuse_syntax(node, "an optional chain")))
    }

    /// Whether the tagged template `node` is in an optional chain: its
    /// tag is one, or `?.` is before its template (the pin's
    /// `checkGrammarTaggedTemplateChain`).
    pub(super) fn is_in_optional_chain(&self, node: Node) -> bool {
        let ast = self.ast;
        node.question_dot_token(ast).is_some()
            || node.flags(ast).contains(NodeFlags::OPTIONAL_CHAIN)
    }

    /// The argument `argument` lowered, a level below the current one.
    pub(super) fn lower_argument(&mut self, argument: Argument) -> Step<(ExprId, Type)> {
        match argument {
            Argument::Written(node) => self.lower_expression(node),
            Argument::TemplateObject(template) => self.lower_template_object(template),
        }
    }

    /// The template object of the tagged template whose template is
    /// `template`, a level below the current one: the site's cooked and
    /// raw strings, of the type `readonly string[]`.
    fn lower_template_object(&mut self, template: Node) -> Step<(ExprId, Type)> {
        let ast = self.ast;
        let parts: Vec<Node> = match template.kind(ast) {
            SyntaxKind::TemplateExpression => std::iter::once(template.head(ast))
                .chain(
                    template
                        .template_spans(ast)
                        .nodes(ast)
                        .iter()
                        .map(|span| span.literal(ast)),
                )
                .collect(),
            // A template without substitutions is its one part.
            _ => vec![template],
        };
        let mut cooked = Vec::with_capacity(parts.len());
        let mut raw = Vec::with_capacity(parts.len());
        for part in parts {
            let invalid = part
                .template_flags(ast)
                .contains(TokenFlags::CONTAINS_INVALID_ESCAPE);
            cooked.push((!invalid).then(|| literal_text(part.text(ast))));
            raw.push(literal_text(&normalized_line_terminators(
                &self.raw_text_of(part),
            )));
        }
        let span = self.span(template)?;
        let ty = template_object_type();
        self.enter(template)?;
        let pushed = self.push_expr(
            TypedExprKind::TemplateObject { cooked, raw },
            span,
            ty.clone(),
        );
        self.leave();
        Ok((pushed?, ty))
    }

    /// The raw text of the template part `part` (the head, a middle, the
    /// tail, or a template without substitutions), in the port form: its
    /// source text without its delimiters (the pin's
    /// `getTemplateLiteralRawText`, which the parser keeps for every part
    /// but a template without substitutions, whose text is read here the
    /// same way: past the backquote, and before the closing one unless the
    /// template is unterminated, the parser's error).
    fn raw_text_of(&self, part: Node) -> String {
        let ast = self.ast;
        if part.kind(ast) != SyntaxKind::NoSubstitutionTemplateLiteral {
            return part.raw_text(ast).to_string();
        }
        let text =
            crate::frontend::diagnosticwriter::FileLike::Source(self.root_of(part)).text(ast);
        let closing = if part.template_flags(ast).contains(TokenFlags::UNTERMINATED) {
            0
        } else {
            1
        };
        let start = usize::try_from(self.token_start(part))
            .ok()
            .and_then(|start| start.checked_add(1));
        let end = usize::try_from(part.end(ast))
            .ok()
            .and_then(|end| end.checked_sub(closing));
        start
            .zip(end)
            .and_then(|(start, end)| text.get(start..end))
            .unwrap_or_default()
            .to_string()
    }

    /// Whether `t` is the type of a tagged template's strings
    /// (`TemplateStringsArray`, the internal file's), which the contract
    /// has no type for (CD-016): only a type the checker infers from a
    /// template object holds it (a generic tag's type argument, the result
    /// of a tag that returns its strings), as user code cannot name it
    /// (STC0027).
    pub(super) fn is_template_strings_type(&mut self, t: TypeId) -> bool {
        self.checker.get_global_template_strings_array_type() == t
    }
}

/// `text` with each line terminator sequence `\r\n` and each `\r` as `\n`,
/// as a template's raw value has them (TRV).
fn normalized_line_terminators(text: &str) -> String {
    if !text.contains('\r') {
        return text.to_string();
    }
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
mod tests {
    use super::normalized_line_terminators;

    #[test]
    fn a_raw_value_has_its_line_terminators_as_line_feeds() {
        assert_eq!(normalized_line_terminators("a\r\nb\rc\nd"), "a\nb\nc\nd");
        assert_eq!(normalized_line_terminators("\r\r\n"), "\n\n");
        assert_eq!(normalized_line_terminators("plain"), "plain");
    }
}
