//! The repairs of a value that is no object where another type is expected
//! (DIA-005): of TS2322 and TS2345, whose message names the two types
//! alone. Each is by the types the check related:
//!
//! - a text where a number is expected, a number where a text is, a
//!   `bigint` beside either: the conversion (`Number(value)`), and of an
//!   array of them `value.map(Number)`; a literal is written as the other;
//! - a value that may be `undefined` or `null` and fits without: `!`, a
//!   fallback by `??`, or a test;
//! - `a && b` where `b` fits: `a ? b : …` (I-772);
//! - a function whose result fits: its call;
//! - `null` or `undefined` alone: the declared type with it; a text where a
//!   member of an enum is expected: the member of that value; the `void` of
//!   a call that gives nothing: a note;
//! - any text where one of a few is expected, `unknown`, and a type
//!   parameter, which the caller chooses: a note of what gives the value
//!   the type.

use submilli_front_end::compiler_error::CompilerFailure;

use super::Hinter;
use super::assign::Checked;
use crate::ast::{Ast, is_left_hand_side_expression, skip_parentheses};
use crate::diagnostic::Help;
use crate::prelude::{Node, SignatureKind, SyntaxKind, TypeData, TypeFlags, TypeId};

/// What `Number(text)` does.
pub(super) const TEXT_TO_NUMBER: &str =
    "convert the text to a number (`NaN` where it holds none, `0` where it is empty)";

/// The work of one relation of two types.
const RELATION: u64 = 512;

/// The most call signatures read of a function's type.
const SIGNATURES: usize = 8;

impl Hinter<'_, '_, '_, '_> {
    /// The repairs of the value of `checked`, of the file `root`, where its
    /// type is not the expected one.
    pub(super) fn conversions(
        &mut self,
        root: Node,
        checked: &Checked,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let mut helps = self.conversions_of(root, checked)?;
        // (`...xs` is no value to write an operator at, nor to call: what is wrong
        // is the type of its elements, of which the notes tell.)
        if checked.value.kind(self.ast) == SyntaxKind::SpreadElement {
            helps.retain_mut(|help| match help {
                Help::Note { text } => {
                    if let Some(alone) = text.strip_prefix("or ") {
                        *text = alone.to_string();
                    }
                    true
                }
                _ => false,
            });
        }
        Ok(helps)
    }

    /// The repairs of [`Self::conversions`], as of a value an operator is written at.
    fn conversions_of(
        &mut self,
        root: Node,
        checked: &Checked,
    ) -> Result<Vec<Help>, CompilerFailure> {
        if !self.work.charge(RELATION.saturating_mul(4)) {
            return Ok(Vec::new());
        }
        self.checker.begin_query();
        let Some(span) = self.span_of(checked.value)? else {
            return Ok(Vec::new());
        };
        let source_flags = self.checker.ty(checked.source).flags;
        let target_flags = self.checker.ty(checked.target).flags;
        // (Where the value fits, the error is of another place: an `async`
        // function's result, or a part of the value.)
        if source_flags.intersects(TypeFlags::ANY.union(TypeFlags::NEVER))
            || self.fits(checked.source, checked.target)
        {
            return Ok(Vec::new());
        }
        let note = |text: &str| {
            Ok(vec![Help::Note {
                text: text.to_string(),
            }])
        };
        if let Some(right) = and_operands(self.ast, checked.value).map(|(_, right)| right)
            && let Some(right) = self.recorded_type(right)
            && self.fits(right, checked.target)
        {
            let undefined = self.checker.undefined_type;
            let (fallback, is_named) = if self.fits(undefined, checked.target) {
                ("undefined", false)
            } else {
                self.fallback_for(checked.target)
            };
            let helps = self.conditional(root, checked.value, fallback, is_named)?;
            if !helps.is_empty() {
                return Ok(helps);
            }
        }
        if source_flags.intersects(TypeFlags::UNKNOWN) {
            return note(
                "narrow the value first: `if (typeof value === \"string\") { … }`, `Array.isArray(value)`, or `value as T` for a type the runtime checks",
            );
        }
        if source_flags.intersects(TypeFlags::VOID) {
            return note(
                "the call returns nothing: call a function that returns the value, or return it from this one (`return value;`) and declare its type",
            );
        }
        if source_flags.intersects(TypeFlags::NULL.union(TypeFlags::UNDEFINED)) {
            return self.of_nothing(checked);
        }
        if target_flags.intersects(TypeFlags::TYPE_PARAMETER) {
            return note(
                "the caller chooses this type: take the value as a parameter of it, or declare the place by the type the value has",
            );
        }
        let field = self.shorthand(checked.value);
        let rewrite = |replacement: String, label: &str| {
            Ok(vec![Help::Rewrite {
                span,
                replacement: format!("{field}{replacement}"),
                label: label.to_string(),
            }])
        };
        let source = self.short_source(root, checked.value);
        let literal = skip_parentheses(self.ast, checked.value);
        if let Some(member) = self.enum_member(literal, checked.target) {
            return rewrite(member, "name the member of the enum");
        }
        if let Some(written) = self.literal_as(literal, checked.target) {
            return rewrite(written, "write the value as the type expected");
        }
        // (`Number("abc")` is no number.)
        if !is_text_literal(self.ast, literal)
            && let Some((function, label)) = self.converter(checked.source, checked.target)
            && let Some(source) = &source
        {
            return rewrite(format!("{function}({source})"), label);
        }
        if let Some(helps) = self.of_nullish(checked, source.as_deref(), &field, span) {
            return Ok(helps);
        }
        if self.gives(checked.source, checked.target)
            && is_left_hand_side_expression(self.ast, checked.value)
            && let Some(source) = &source
        {
            return rewrite(format!("{source}()"), "call the function for its result");
        }
        if let (Some(from), Some(to)) = (self.element(checked.source), self.element(checked.target))
            && let Some((function, _)) = self.converter(from, to)
            && is_left_hand_side_expression(self.ast, checked.value)
            && let Some(source) = &source
        {
            return rewrite(format!("{source}.map({function})"), "convert each element");
        }
        if source_flags.intersects(TypeFlags::STRING)
            && target_flags.intersects(TypeFlags::UNION)
            && self.has_text(checked.target)
        {
            return note(
                "the value may be any text: declare it by the type expected where it is made, or test it for each of the texts first (`value === \"…\"`)",
            );
        }
        Ok(Vec::new())
    }

    /// The repairs of the value `a && b`, where `b` alone is of the type
    /// expected (I-772; rows `and-falsy-operand`, `object-type-truthiness`):
    /// `a ? b : …`, with what stands for no value.
    pub(super) fn conditional(
        &mut self,
        root: Node,
        value: Node,
        otherwise: &str,
        is_named: bool,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let Some((left, right)) = and_operands(self.ast, value) else {
            return Ok(Vec::new());
        };
        let and = skip_parentheses(self.ast, value);
        let mut helps = vec![Help::Note {
            text: "`a && b` is `a` itself where `a` is falsy (`0`, `NaN`, `\"\"`, `null`, `undefined`), so its type holds the type of `a` too: write `a ? b : …`, with a value of the type expected where there is no `b`".to_string(),
        }];
        if let (Some(left), Some(right), Some(span)) = (
            self.short_source(root, left),
            self.short_source(root, right),
            self.span_of(and)?,
        ) {
            helps.push(Help::Rewrite {
                span,
                replacement: format!("{left} ? {right} : {otherwise}"),
                label: if is_named {
                    format!(
                        "choose by the test (replace `{otherwise}` with the value where it fails)"
                    )
                } else {
                    "choose by the test".to_string()
                },
            });
        }
        Ok(helps)
    }

    /// The name and the `:` that an edit of `value` writes before it, where it
    /// is a field's name too (`{ id }`).
    fn shorthand(&self, value: Node) -> String {
        let ast = self.ast;
        let field = value.parent(ast);
        if field.is_some()
            && field.kind(ast) == SyntaxKind::ShorthandPropertyAssignment
            && field.name(ast) == value
        {
            format!("{}: ", crate::sources::text_of(value.text(ast)))
        } else {
            String::new()
        }
    }

    /// The repairs of a value that is `null` or `undefined`: the declared type
    /// with it, where the value is a declaration's.
    fn of_nothing(&mut self, checked: &Checked) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let is_null = self
            .checker
            .ty(checked.source)
            .flags
            .intersects(TypeFlags::NULL);
        let word = if is_null { "null" } else { "undefined" };
        let mut helps = vec![Help::Note {
            text: format!(
                "add `| {word}` to the declared type, and test each read (`value !== {word}`), or give a value of the type itself"
            ),
        }];
        // (`T | null` is no `T`, and `void` is in no union.)
        let widens = !self
            .checker
            .ty(checked.target)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER.union(TypeFlags::VOID));
        let declaration = checked.value.parent(ast);
        if widens
            && declaration.is_some()
            && matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration
                    | SyntaxKind::PropertyDeclaration
                    | SyntaxKind::Parameter
            )
        {
            let written = declaration.type_(ast);
            let root = crate::ast::get_source_file_of_node(ast, declaration);
            if written.is_some()
                && root.is_some()
                && !matches!(
                    written.kind(ast),
                    SyntaxKind::FunctionType
                        | SyntaxKind::ConstructorType
                        | SyntaxKind::ConditionalType
                )
            {
                let end = written.end(ast);
                helps.push(Help::Rewrite {
                    span: self.files.span(root, end, end)?,
                    replacement: format!(" | {word}"),
                    label: format!("declare it with `| {word}`"),
                });
            }
        }
        Ok(helps)
    }

    /// The member of the enum `target` whose value is the literal `node`.
    fn enum_member(&mut self, node: Node, target: TypeId) -> Option<String> {
        let ast = self.ast;
        if !matches!(
            node.kind(ast),
            SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::NumericLiteral
        ) || !self
            .checker
            .ty(target)
            .flags
            .intersects(TypeFlags::ENUM_LIKE)
        {
            return None;
        }
        let written = node.text(ast);
        let ty = self.checker.ty(target);
        let members = if ty.flags.intersects(TypeFlags::UNION) {
            ty.types().to_vec()
        } else {
            vec![target]
        };
        if !self.work.charge_each(members.len(), 8) {
            return None;
        }
        let member = members.into_iter().find(|&member| {
            let ty = self.checker.ty(member);
            ty.flags.intersects(TypeFlags::ENUM_LITERAL)
                && matches!(
                    &ty.data,
                    TypeData::Literal(literal) if literal.value_arg() == written
                )
        })?;
        super::repairs::scope::written_type(self.checker, &mut self.work, member, node)
    }

    /// The value that stands for none where `target` is expected, and whether
    /// it is a placeholder: `""` is none of a few texts, nor of an enum.
    fn fallback_for(&mut self, target: TypeId) -> (&'static str, bool) {
        let target = self.checker.get_non_nullable_type(target);
        let is_whole = self.checker.ty(target).flags.intersects(
            TypeFlags::STRING
                .union(TypeFlags::NUMBER)
                .union(TypeFlags::BOOLEAN),
        );
        if is_whole {
            self.fallback_of(target)
        } else {
            ("fallback", true)
        }
    }

    /// Whether a value of the type `source` is one of the type `target`.
    pub(super) fn fits(&mut self, source: TypeId, target: TypeId) -> bool {
        self.work.spend(RELATION);
        self.checker.is_type_assignable_to_exported(source, target)
    }

    /// The function that converts a value of the type `source` to the type
    /// `target`, and what it does.
    fn converter(
        &mut self,
        source: TypeId,
        target: TypeId,
    ) -> Option<(&'static str, &'static str)> {
        let flags = self.checker.ty(source).flags;
        let is_text = flags.intersects(TypeFlags::STRING_LIKE);
        let is_number = flags.intersects(TypeFlags::NUMBER_LIKE);
        let is_bigint = flags.intersects(TypeFlags::BIG_INT_LIKE);
        let is_boolean = flags.intersects(TypeFlags::BOOLEAN_LIKE);
        if !(is_text || is_number || is_bigint || is_boolean) {
            return None;
        }
        let (string, number, bigint) = (
            self.checker.string_type,
            self.checker.number_type,
            self.checker.bigint_type,
        );
        if (is_text || is_bigint) && self.fits(number, target) {
            Some((
                "Number",
                if is_text {
                    TEXT_TO_NUMBER
                } else {
                    "convert the `bigint` to a number"
                },
            ))
        } else if !is_text && self.fits(string, target) {
            Some(("String", "convert the value to a text"))
        } else if (is_text || is_number) && self.fits(bigint, target) {
            Some((
                "BigInt",
                "convert the value to a `bigint` (an error at run time where it is no whole number)",
            ))
        } else {
            None
        }
    }

    /// The literal `node` as one of the type `target`: `"5"` as `5`, `5` as
    /// `"5"`.
    fn literal_as(&mut self, node: Node, target: TypeId) -> Option<String> {
        let ast = self.ast;
        let (string, number) = (self.checker.string_type, self.checker.number_type);
        let text = node.text(ast);
        match node.kind(ast) {
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                let digits = text.strip_prefix('-').unwrap_or(text);
                let mut parts = digits.splitn(2, '.');
                let is_digits =
                    |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
                let whole = parts.next()?;
                let is_number = is_digits(whole)
                    && (whole == "0" || !whole.starts_with('0'))
                    && parts.next().is_none_or(is_digits);
                (is_number && text.len() <= 15 && self.fits(number, target))
                    .then(|| text.to_string())
            }
            SyntaxKind::NumericLiteral => {
                (text.len() <= 15 && self.fits(string, target)).then(|| format!("\"{text}\""))
            }
            _ => None,
        }
    }

    /// The repairs of a value that fits but for `undefined` or `null`.
    fn of_nullish(
        &mut self,
        checked: &Checked,
        source: Option<&str>,
        field: &str,
        span: submilli_front_end::Span,
    ) -> Option<Vec<Help>> {
        let parts = if self
            .checker
            .ty(checked.source)
            .flags
            .intersects(TypeFlags::UNION)
        {
            let ty = self.checker.ty(checked.source);
            ty.types().to_vec()
        } else {
            return None;
        };
        self.work.spend(super::count(parts.len()));
        let has = |checker: &crate::prelude::Checker<'_>, flag: TypeFlags| {
            parts
                .iter()
                .any(|&part| checker.ty(part).flags.intersects(flag))
        };
        let null = has(self.checker, TypeFlags::NULL);
        let undefined = has(self.checker, TypeFlags::UNDEFINED);
        let (word, test) = match (null, undefined) {
            (true, true) => (
                "`null` or `undefined`",
                "value !== null && value !== undefined",
            ),
            (true, false) => ("`null`", "value !== null"),
            (false, true) => ("`undefined`", "value !== undefined"),
            (false, false) => return None,
        };
        let there = self.checker.get_non_nullable_type(checked.source);
        if !self.fits(there, checked.target) {
            return None;
        }
        let mut helps = Vec::new();
        if let Some(source) = source {
            let operand = if is_left_hand_side_expression(self.ast, checked.value) {
                source.to_string()
            } else {
                format!("({source})")
            };
            helps.push(Help::Rewrite {
                span,
                replacement: format!("{field}{operand}!"),
                label: format!(
                    "assert it is not {word} (checked: a `TypeError` at run time where it is)"
                ),
            });
            let (fallback, placeholder) = self.fallback_for(checked.target);
            helps.push(Help::Rewrite {
                span,
                replacement: format!("{field}{operand} ?? {fallback}"),
                label: if placeholder {
                    format!("use a fallback where it is {word} (replace `fallback` with the value)")
                } else {
                    format!(
                        "use {fallback_code} where it is {word}",
                        fallback_code = crate::quoting::code(&fallback)
                    )
                },
            });
        }
        helps.push(Help::Note {
            text: format!(
                "or test it first: inside `if ({test}) {{ … }}` the check narrows it; where {word} is a value to pass on, add it to the declared type"
            ),
        });
        Some(helps)
    }

    /// Whether `source` is a function that, called with nothing, gives a
    /// value of the type `target`.
    fn gives(&mut self, source: TypeId, target: TypeId) -> bool {
        if !self.is_called_with_nothing(source) {
            return false;
        }
        let signatures = self
            .checker
            .get_signatures_of_type(source, SignatureKind::CALL);
        signatures.iter().take(SIGNATURES).any(|&signature| {
            self.checker.sig(signature).type_parameters.is_empty() && {
                let result = self
                    .checker
                    .get_return_type_of_signature_exported(signature);
                !self.checker.ty(result).flags.intersects(
                    TypeFlags::VOID
                        .union(TypeFlags::ANY)
                        .union(TypeFlags::NEVER),
                ) && self.fits(result, target)
            }
        })
    }

    fn element(&mut self, ty: TypeId) -> Option<TypeId> {
        self.checker
            .is_array_type(ty)
            .then(|| self.checker.get_element_type_of_array_type(ty))
    }

    /// Whether a member of the union `ty` is one text.
    fn has_text(&mut self, ty: TypeId) -> bool {
        let parts = self.checker.ty(ty).types();
        self.work.spend(super::count(parts.len()));
        parts.iter().any(|&part| {
            self.checker
                .ty(part)
                .flags
                .intersects(TypeFlags::STRING_LITERAL)
        })
    }
}

/// The operands of the `a && b` that `value` is, in parentheses or not.
fn and_operands(ast: &Ast, value: Node) -> Option<(Node, Node)> {
    let node = skip_parentheses(ast, value);
    (node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::AmpersandAmpersandToken)
        .then(|| (node.left(ast), node.right(ast)))
}

/// Whether `node` is a text written as one.
pub(super) fn is_text_literal(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
    )
}
