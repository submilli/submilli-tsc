//! The edits of the relation rows' errors (`rows`): a copy, a type where the
//! value or the variable is declared, a cast.

use submilli_front_end::compiler_error::CompilerFailure;

use super::notes::{
    ARRAY_INVARIANCE, EMPTY_OBJECT_TYPE, INDEX_VARIANCE, NOMINAL_ENUMS, NOMINAL_METHOD_INTERFACES,
    OPTIONAL_MEMBER_WIDTH, ROUTED_PRIMITIVE_VIEW, WRITABLE_MEMBER_INVARIANCE,
};
use super::{COMPARED, past_parameters};
use crate::ast::skip_parentheses;
use crate::diagnostic::Help;
use crate::hints::Hinter;
use crate::hints::assign::Checked;
use crate::prelude::{Node, SymbolFlags, SyntaxKind, TypeFlags, TypeId};

/// A place a declaration takes a type: after the parameters of a function
/// or a variable's name.
struct Annotation {
    at: i32,
    root: Node,
    name: Option<String>,
    declaration: Node,
}

impl Hinter<'_, '_, '_, '_> {
    /// The type of the value in place of the one written at the variable
    /// `node` names, which has type parameters the value lacks.
    pub(super) fn place_annotation(
        &mut self,
        node: Node,
        checked: &Checked,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let declaration = node.parent(ast);
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_nil()
        {
            return Ok(None);
        }
        let Some(own) = self.type_written(checked.source, declaration) else {
            return Ok(None);
        };
        Ok(self
            .span_of(declaration.type_(ast))?
            .map(|span| Help::Rewrite {
                span,
                replacement: own,
                label: "declare the variable with the function's own type".to_string(),
            }))
    }

    /// The return type `expected` written at the function literal that
    /// `value` is or names, where it writes none.
    pub(super) fn result_annotation(
        &mut self,
        value: Node,
        expected: TypeId,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let Some(function) = self.function_literal(value) else {
            return Ok(None);
        };
        if function.type_(ast).is_some() {
            return Ok(None);
        }
        let Some(expected) = self.type_written(expected, function) else {
            return Ok(None);
        };
        let root = crate::ast::get_source_file_of_node(ast, function);
        let Some(at) = past_parameters(ast, root, function) else {
            return Ok(None);
        };
        self.insertion(
            root,
            at,
            format!(": {expected}"),
            "declare the function's return type".to_string(),
        )
    }

    /// The rewrite that inserts `text` at the offset `at` of the file
    /// `root`.
    pub(super) fn insertion(
        &self,
        root: Node,
        at: i32,
        text: String,
        label: String,
    ) -> Result<Option<Help>, CompilerFailure> {
        let span = self.files.span(root, at, at)?;
        Ok(
            (span.file != submilli_front_end::FileId::COMPILER).then_some(Help::Rewrite {
                span,
                replacement: text,
                label,
            }),
        )
    }

    /// The edit of the value of an error of the row `row`.
    pub(super) fn value_edit(
        &mut self,
        row: &str,
        checked: &Checked,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let value = skip_parentheses(ast, checked.value);
        let target = self.checker.get_non_nullable_type(checked.target);
        match row {
            ARRAY_INVARIANCE => {
                let arrays = [checked.source, target].map(|ty| self.checker.is_array_type(ty));
                if arrays != [true, true] || !is_held(ast, value) {
                    return Ok(None);
                }
                let [own, expected] = [checked.source, target]
                    .map(|ty| self.checker.get_type_arguments(ty).first().copied());
                let (Some(own), Some(expected)) = (own, expected) else {
                    return Ok(None);
                };
                // (A copy of an empty array is one that TypeScript types so too, which the row
                // relates to the places that hold the first.)
                let written = self.checker.get_type_of_expression(value);
                if !self.relates(own, expected) || self.checker.is_empty_array_literal_type(written)
                {
                    return Ok(None);
                }
                self.copied(value, "[...", "]")
            }
            WRITABLE_MEMBER_INVARIANCE
            | OPTIONAL_MEMBER_WIDTH
            | INDEX_VARIANCE
            | NOMINAL_METHOD_INTERFACES
            | ROUTED_PRIMITIVE_VIEW => {
                if let Some(annotation) = self.untyped_literal(value)
                    && let Some(expected) = self.type_written(target, annotation.declaration)
                    // (An error reported for a type around the value's
                    // place, which the place has already.)
                    && self.type_shown(checked.source).as_ref() != Some(&expected)
                {
                    let named = annotation.name.unwrap_or_default();
                    return self.insertion(
                        annotation.root,
                        annotation.at,
                        format!(": {expected}"),
                        format!(
                            "declare {named_code} with the type where it is made",
                            named_code = crate::quoting::code(&named)
                        ),
                    );
                }
                if row == NOMINAL_METHOD_INTERFACES
                    || row == ROUTED_PRIMITIVE_VIEW
                    || !is_held(ast, value)
                    || !self.copy_relates(checked.source, target)
                {
                    return Ok(None);
                }
                let absent = self.absent_members(checked.source, target);
                if row == OPTIONAL_MEMBER_WIDTH && absent.is_none() {
                    return Ok(None);
                }
                let after = format!("{} }}", absent.unwrap_or_default());
                self.copied(value, "{ ...", &after)
            }
            NOMINAL_ENUMS => {
                if !self
                    .checker
                    .ty(target)
                    .flags
                    .intersects(TypeFlags::ENUM_LIKE)
                {
                    return Ok(None);
                }
                let Some(expected) = self.type_written(target, value) else {
                    return Ok(None);
                };
                let (before, after) = if is_held(ast, value)
                    || matches!(
                        value.kind(ast),
                        SyntaxKind::NumericLiteral
                            | SyntaxKind::CallExpression
                            | SyntaxKind::ParenthesizedExpression
                    ) {
                    ("", format!(" as {expected}"))
                } else {
                    ("(", format!(") as {expected}"))
                };
                self.wrapped(value, before, &after, "cast the number to the enum")
            }
            EMPTY_OBJECT_TYPE => {
                let Some(written) = self
                    .declaration_of(value)
                    .filter(|declaration| {
                        matches!(
                            declaration.kind(ast),
                            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                        )
                    })
                    .map(|declaration| declaration.type_(ast))
                    .filter(|written| {
                        written.is_some()
                            && written.kind(ast) == SyntaxKind::TypeLiteral
                            && written.members(ast).is_empty()
                    })
                else {
                    return Ok(None);
                };
                Ok(self.span_of(written)?.map(|span| Help::Rewrite {
                    span,
                    replacement: "object".to_string(),
                    label: "declare the value an object".to_string(),
                }))
            }
            _ => Ok(None),
        }
    }

    /// `value` between `before` and `after`, a copy of it.
    fn copied(
        &mut self,
        value: Node,
        before: &str,
        after: &str,
    ) -> Result<Option<Help>, CompilerFailure> {
        self.wrapped(
            value,
            before,
            after,
            "pass a copy, which is held here alone",
        )
    }

    /// The rewrite of `value` between `before` and `after`.
    fn wrapped(
        &mut self,
        value: Node,
        before: &str,
        after: &str,
        label: &str,
    ) -> Result<Option<Help>, CompilerFailure> {
        let root = crate::ast::get_source_file_of_node(self.ast, value);
        let Some(source) = self.short_source(root, value) else {
            return Ok(None);
        };
        let (open, close) = match value.parent(self.ast).kind(self.ast) {
            // (An arrow's body that starts with `{` is a block.)
            SyntaxKind::ArrowFunction if before.starts_with('{') => ("(".to_string(), ")"),
            SyntaxKind::ShorthandPropertyAssignment => (format!("{source}: "), ""),
            _ => (String::new(), ""),
        };
        Ok(self.span_of(value)?.map(|span| Help::Rewrite {
            span,
            replacement: format!("{open}{before}{source}{after}{close}"),
            label: label.to_string(),
        }))
    }

    /// Whether a copy `{ ...value }` of a value of the type `source` is
    /// taken at `target`: each of its members by its type.
    fn copy_relates(&mut self, source: TypeId, target: TypeId) -> bool {
        let is_plain = |hinter: &Self, ty: TypeId| {
            // (A copy is no instance; a generic class's is a reference to it.)
            let ty = hinter.checker.ty(ty);
            ty.flags.intersects(TypeFlags::OBJECT)
                && (ty.symbol.is_nil()
                    || !hinter
                        .checker
                        .sym(ty.symbol)
                        .flags
                        .intersects(SymbolFlags::CLASS))
        };
        if !is_plain(self, source) || !is_plain(self, target) {
            return false;
        }
        let properties = self.checker.get_properties_of_type(target).to_vec();
        if properties.len() > COMPARED {
            return false;
        }
        for property in properties {
            let name = self.checker.sym(property).name.clone();
            let own = self.checker.get_property_of_type(source, &name);
            if own.is_nil() {
                continue;
            }
            let own = self.checker.get_type_of_symbol(own);
            let expected = self.checker.get_type_of_symbol(property);
            if !self.relates(own, expected) {
                return false;
            }
        }
        true
    }

    /// The optional members of `target` that `source` does not list, each
    /// written `undefined` after a copy of the value, which may hold them;
    /// `None` where there is none or where they are many.
    fn absent_members(&mut self, source: TypeId, target: TypeId) -> Option<String> {
        let mut written = String::new();
        let mut absent: usize = 0;
        for property in self.checker.get_properties_of_type(target).to_vec() {
            let name = self.checker.sym(property).name.clone();
            if self.checker.get_property_of_type(source, &name).is_some() {
                continue;
            }
            absent = absent.saturating_add(1);
            // (Quoted already where it is no identifier.)
            let shown = self.checker.symbol_to_string(property);
            let shown = if shown.starts_with(['"', '[']) {
                shown
            } else {
                crate::hints::shown_name(&shown)
            };
            written.push_str(&format!(", {shown}: undefined"));
        }
        (1..=4).contains(&absent).then_some(written)
    }

    /// Where the variable that `value` names takes a type: one that writes
    /// none and that an object literal starts.
    fn untyped_literal(&mut self, value: Node) -> Option<Annotation> {
        let ast = self.ast;
        let declaration = self.declaration_of(value)?;
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_some()
            || declaration.initializer(ast).is_nil()
            || skip_parentheses(ast, declaration.initializer(ast)).kind(ast)
                != SyntaxKind::ObjectLiteralExpression
        {
            return None;
        }
        let name = declaration.name(ast);
        let root = crate::ast::get_source_file_of_node(ast, declaration);
        Some(Annotation {
            at: name.end(ast),
            root,
            name: self.short_source(root, name),
            declaration,
        })
    }
}

/// Whether `value` is a name or a member of one, whose value is held there.
fn is_held(ast: &crate::ast::Ast, value: Node) -> bool {
    matches!(
        value.kind(ast),
        SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::ThisKeyword
    )
}
