//! What the error of a key says, by its row, and how to write what it writes.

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

use super::writes::By;
use super::{Finding, Rules, Told};
use crate::ast::skip_parentheses;
use crate::diagnostic::{Diagnostic, Stc};
use crate::package_config::string_literal;
use crate::prelude::{Node, SymbolId, SyntaxKind, TypeFlags, TypeId};
use crate::quoting::{code, quoted_source, shortened};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::{Files, text_of};
use crate::type_parts::{recorded_type, union_members};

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
        let name = quoted_source(ast, root, finding.by.node());
        let member = match self.checker.is_known_symbol(finding.declared) {
            true => self.checker.symbol_to_string(finding.declared),
            false => text_of(ast.names.text(&finding.member.name)),
        };
        let member = shortened(&member);
        let expected = shortened(&self.checker.type_to_string(finding.expected));
        let value = shortened(&self.checker.type_to_string(finding.value));
        let (code_of, row) = match finding.told {
            Told::Open { .. } => (Stc::ComputedKeyOverMember, "computed-key-over-member"),
            Told::Listed(_) => (Stc::ComputedKeyOverMember, "computed-key-of-a-union"),
            Told::Record { .. } => (Stc::RecordOverMember, "record-spread-over-member"),
        };
        let over = code(&member);
        let (message, repair) = match finding.by {
            By::Record(record) => (
                format!(
                    "`{name}` may have a property {over}, which is copied over the one whose type stays `{expected}`: its index signature gives values of type `{value}`"
                ),
                self.repair_of_record(root, finding, record, (&member, &expected)),
            ),
            By::Name { name: key, .. } => (
                format!(
                    "`{name}` may be {over}, whose type stays `{expected}`, and the value it writes is of type `{value}`"
                ),
                self.repair(root, finding, key, &member),
            ),
        };
        let mut diagnostic = Diagnostic::stc(code_of, span, message)
            .with_rule(row)
            .with_note(repair);
        let declaration = self.checker.sym(finding.declared).value_declaration;
        if !declaration.is_nil() {
            let file = crate::ast::get_source_file_of_node(ast, declaration);
            if files.is_source(file) {
                let start = get_token_pos_of_node(ast, declaration, file, false);
                diagnostic = diagnostic.with_related(
                    files.span(file, start, declaration.end(ast))?,
                    format!("{over} is declared here"),
                );
            }
        }
        Ok(diagnostic)
    }

    /// How to write what the computed name `name` of `finding` writes over
    /// `member`.
    fn repair(&mut self, root: Node, finding: &Finding, name: Node, member: &str) -> String {
        let ast = self.ast;
        let key = skip_parentheses(ast, name.expression(ast));
        let key = match key.kind(ast) {
            SyntaxKind::Identifier => quoted_source(ast, root, key),
            _ => "key".to_string(),
        };
        let named = match finding.told {
            // (A test by a name's text has no overlap with an enum's type.)
            Told::Listed(Some(literal)) => shortened(&self.literal_as_written(literal)),
            Told::Open { is_a_number: true } => member.to_string(),
            // (`member` is shortened already.)
            _ => string_literal(member),
        };
        let test =
            format!("test the key (`if ({key} === {named})`) and write that member by its name");
        let Some((of, says)) = self.type_spread_by(finding) else {
            return format!(
                "give the object a type that takes every value in it (`const o: Record<string, unknown> = {{ … }}`), or {test}"
            );
        };
        let tie = match finding.told {
            Told::Listed(_) => "give the value the type of the member that the key names",
            _ => "give the key the type of the members' names and the value its member's",
        };
        format!("{tie} (`<K extends keyof {of}>({key}: K, value: {of}[K])`{says}), or {test}")
    }

    /// The literal type `literal` of a key as an expression.
    fn literal_as_written(&mut self, literal: TypeId) -> String {
        let (flags, symbol) = {
            let ty = self.checker.ty(literal);
            (ty.flags, ty.symbol)
        };
        if !symbol.is_nil() && flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL) {
            return self.checker.symbol_to_string(symbol);
        }
        let of = match !symbol.is_nil() && flags.intersects(TypeFlags::ENUM_LITERAL) {
            true => self.checker.get_parent_of_symbol(symbol),
            false => SymbolId::NIL,
        };
        if of.is_nil() {
            return self.checker.type_to_string(literal);
        }
        // (An enum of one member has that one's type, whose text is the enum's.)
        let of = self.checker.get_declared_type_of_symbol(of);
        let text = self.checker.type_to_string(of);
        let member = text_of(self.ast.names.text(&self.checker.sym(symbol).name));
        match is_a_name(&member) {
            true => format!("{text}.{member}"),
            false => format!("{text}[{}]", string_literal(&member)),
        }
    }

    /// How to copy the properties of `record` over `member`, of the type
    /// `expected`.
    fn repair_of_record(
        &mut self,
        root: Node,
        finding: &Finding,
        record: Node,
        (member, expected): (&str, &str),
    ) -> String {
        let ast = self.ast;
        let source = finding.member.at;
        let Some((of, says)) = self.type_spread_by(finding) else {
            return format!(
                "spread a value whose type has {} as `{expected}` (`{{ {}?: {expected} }}`), write the member after the spread, or give the object a type that takes every value in it (`const o: Record<string, unknown> = {{ … }}`)",
                code(member),
                property_name(member)
            );
        };
        let typed = format!("spread a value of the members' own types (`Partial<{of}>`{says})");
        if !matches!(finding.told, Told::Record { may_be_first: true }) {
            return typed;
        }
        let [first, last] = [record, source.expression(ast)].map(|node| {
            let node = skip_parentheses(ast, node);
            (node.kind(ast) == SyntaxKind::Identifier).then(|| quoted_source(ast, root, node))
        });
        let order = match (first, last) {
            (Some(first), Some(last)) => format!(" (`{{ ...{first}, ...{last} }}`)"),
            _ => String::new(),
        };
        format!("{typed}, or spread the record first{order}, so that the members stay")
    }

    /// The name of the type of what the spread that gave the member of `finding`
    /// copies, and the words that say what it stands for where it has none;
    /// `None` of a member that the literal writes itself.
    fn type_spread_by(&mut self, finding: &Finding) -> Option<(String, &'static str)> {
        let ast = self.ast;
        let source = finding.member.at;
        if source.kind(ast) != SyntaxKind::SpreadAssignment {
            return None;
        }
        let ty = recorded_type(self.checker, source.expression(ast))
            .map(|ty| self.checker.get_non_nullable_type(ty));
        // (No type of a union's members has the type that each has, and a
        // `Partial` of it is of none of them.)
        if ty.is_some_and(|ty| union_members(self.checker, ty).len() > 1) {
            let says = ", `S` the one type of its union that a test leaves of the value it spreads";
            return Some(("S".to_string(), says));
        }
        let of = ty
            .map(|ty| self.checker.type_to_string(ty))
            .filter(|text| is_a_name(text));
        Some(match of {
            Some(of) => (of, ""),
            None => ("S".to_string(), ", `S` the type of the value it spreads"),
        })
    }
}

/// The name `name` as a type writes it.
fn property_name(name: &str) -> String {
    match is_a_name(name) {
        true => name.to_string(),
        false => string_literal(name),
    }
}

/// Whether the type's text `text` is a name alone.
fn is_a_name(text: &str) -> bool {
    text.starts_with(|letter: char| !letter.is_ascii_digit())
        && text
            .chars()
            .all(|letter| letter.is_alphanumeric() || letter == '_' || letter == '$')
}
