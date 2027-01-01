//! What the error of a computed name says, and how to write what it writes.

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

use submilli_front_end::Span;
use submilli_front_end::compiler_error::CompilerFailure;

use super::{Finding, Rules};
use crate::ast::skip_parentheses;
use crate::diagnostic::{Diagnostic, Stc};
use crate::package_config::string_literal;
use crate::prelude::{Node, SyntaxKind};
use crate::quoting::{code, quoted_source, shortened};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, text_of};
use crate::type_parts::recorded_type;

impl Rules<'_, '_, '_> {
    /// The error of `finding`, at `span` of the source `root`.
    pub(super) fn diagnostic(
        &mut self,
        files: &Files<'_>,
        root: Node,
        span: Span,
        finding: &Finding,
    ) -> Result<Diagnostic, CompilerFailure> {
        let ast = self.ast;
        self.checker.begin_query();
        let name = quoted_source(ast, root, finding.name);
        let member = match self.checker.is_known_symbol(finding.declared) {
            true => self.checker.symbol_to_string(finding.declared),
            false => text_of(ast.names.text(&finding.member.name)),
        };
        let member = shortened(&member);
        let expected = shortened(&self.checker.type_to_string(finding.expected));
        let value = shortened(&self.checker.type_to_string(finding.value));
        let mut diagnostic = Diagnostic::stc(
            Stc::ComputedKeyOverMember,
            span,
            format!(
                "`{name}` may be {}, whose type stays `{expected}`, and the value it writes is of type `{value}`",
                code(&member)
            ),
        )
        .with_note(self.repair(root, finding, &member));
        let declaration = self.checker.sym(finding.declared).value_declaration;
        if !declaration.is_nil() {
            let file = crate::ast::get_source_file_of_node(ast, declaration);
            if files.is_source(file) {
                let start = get_token_pos_of_node(ast, declaration, file, false);
                diagnostic = diagnostic.with_related(
                    files.span(file, start, declaration.end(ast))?,
                    format!("{} is declared here", code(&member)),
                );
            }
        }
        Ok(diagnostic)
    }

    /// How to write what `finding` writes over `member`.
    fn repair(&mut self, root: Node, finding: &Finding, member: &str) -> String {
        let ast = self.ast;
        let key = skip_parentheses(ast, finding.name.expression(ast));
        let key = match key.kind(ast) {
            SyntaxKind::Identifier => quoted_source(ast, root, key),
            _ => "key".to_string(),
        };
        let named = match finding.is_a_number {
            true => member.to_string(),
            false => string_literal(member),
        };
        let test =
            format!("test the key (`if ({key} === {named})`) and write that member by its name");
        let source = finding.member.at;
        if source.kind(ast) != SyntaxKind::SpreadAssignment {
            return format!(
                "give the object a type that takes every value in it (`const o: Record<string, unknown> = {{ … }}`), or {test}"
            );
        }
        let of = recorded_type(self.checker, source.expression(ast))
            .map(|ty| self.checker.type_to_string(ty))
            .filter(|text| is_a_name(text));
        let (of, says) = match &of {
            Some(of) => (of.as_str(), ""),
            None => ("S", ", `S` the type of the value it spreads"),
        };
        format!(
            "give the key the type of the members' names and the value its member's (`<K extends keyof {of}>({key}: K, value: {of}[K])`{says}), or {test}"
        )
    }
}

/// Whether the type's text `text` is a name alone.
fn is_a_name(text: &str) -> bool {
    !text.starts_with(|letter: char| letter.is_ascii_digit())
        && text
            .chars()
            .all(|letter| letter.is_alphanumeric() || letter == '_' || letter == '$')
}
