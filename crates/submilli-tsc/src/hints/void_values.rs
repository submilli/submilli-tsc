//! The note of a value whose type keeps `void` past a test (PRF-052, row
//! `void-member-narrowing`, O-254): a function that returns a value may
//! stand for one of the result `void`, so a test for `undefined` or by
//! truth, or for an object (row `void-object-test`, O-586), takes no `void` out
//! of a type, and a use that needs the other member is an error of the pin's code (an unknown member, an assignment,
//! an operand). The note names the row and its repair, a declared result
//! that states `undefined` for `void`.
//!
//! It is given at an error of a value whose type is a union with `void`,
//! and of one typed `void` alone where that is no call's own result, whose
//! declaration says what it is.

use super::rank::count;
use super::{Family, Hinter};
use crate::ast::skip_parentheses;
use crate::diagnostic::Help;
use crate::prelude::{Diagnostic, Node, SyntaxKind, TypeFlags, TypeId};

/// The codes of a use of a value of the wrong type that no family hints:
/// TS2349 (not callable), TS2356 (the operand of `++`), TS2362 and TS2363
/// (an arithmetic operand), TS2365 (an operator's operands), TS2407 (the
/// object of a `for…in`), TS2488 (not iterable), TS2538 (an index).
const USE_CODES: [i32; 8] = [2349, 2356, 2362, 2363, 2365, 2407, 2488, 2538];

/// The code of an argument of the wrong type.
const ARGUMENT_CODE: i32 = 2345;

/// The longest type the repair writes.
const SHOWN: usize = 80;

/// Whether an error of `code` may be of a value that keeps `void`.
pub(super) fn may_be_of_void(code: i32) -> bool {
    USE_CODES.contains(&code)
        || matches!(
            Family::of(code),
            Some(Family::Member | Family::Call | Family::Assign | Family::Nullable)
        )
}

impl Hinter<'_, '_, '_, '_> {
    /// The note of the error `diagnostic` at `node`, where the value it is of
    /// keeps `void`.
    pub(super) fn void_note(&mut self, diagnostic: &Diagnostic, node: Node) -> Option<Help> {
        if !may_be_of_void(diagnostic.code) {
            return None;
        }
        let ast = self.ast;
        self.checker.begin_query();
        let parent = node.parent(ast);
        let ty = match Family::of(diagnostic.code) {
            Some(Family::Member) if self.pattern_value(node).is_some() => {
                let value = self.pattern_value(node)?;
                self.kept_void(value)
            }
            Some(Family::Member) => {
                let access = if parent.kind(ast) == SyntaxKind::PropertyAccessExpression {
                    parent
                } else {
                    node
                };
                if !matches!(
                    access.kind(ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                ) {
                    return None;
                }
                let object = access.expression(ast);
                self.kept_void(object).or_else(|| self.spread_void(object))
            }
            // (An argument's type; the other calls' errors are of a count.)
            Some(Family::Call | Family::Assign) => {
                if matches!(Family::of(diagnostic.code), Some(Family::Call))
                    && diagnostic.code != ARGUMENT_CODE
                {
                    return None;
                }
                // (The object of an `in`, which is checked against `object`.)
                if parent.kind(ast) == SyntaxKind::BinaryExpression
                    && parent.operator_token(ast).kind(ast) == SyntaxKind::InKeyword
                    && parent.right(ast) == node
                {
                    self.kept_void(node)
                } else {
                    let checked = self.checked_against(node)?;
                    if self.may_hold_void(checked.target) {
                        return None;
                    }
                    self.kept_void(checked.value)
                }
            }
            _ if node.kind(ast) == SyntaxKind::BinaryExpression => self
                .kept_void(node.left(ast))
                .or_else(|| self.kept_void(node.right(ast))),
            _ => self.kept_void(node),
        }?;
        let void = self.checker.void_type;
        let undefined = self.checker.undefined_type;
        let others = self.checker.remove_type(ty, void);
        let others = self.checker.remove_type(others, undefined);
        // (`f() ?? "none"`: a `string`.)
        let others = self.checker.get_base_type_of_literal_type(others);
        let named = if self.checker.ty(others).flags.intersects(TypeFlags::NEVER) {
            String::new()
        } else {
            // (Printed as one: a function's type is in parentheses there.)
            let repaired = self.checker.get_union_type(&[others, undefined]);
            self.checker.type_to_string_exported(repaired)
        };
        self.work.spend(count(named.len()));
        let repair = if named.is_empty() || named.len() > SHOWN {
            "with `undefined` in place of `void`".to_owned()
        } else {
            format!("as `{named}`, not with `void`")
        };
        Some(Help::Note {
            text: format!(
                "a value typed `void` may be any value, as a function that returns one may stand for a function of the result `void`: no test for `undefined`, by truth or for an object takes `void` out of a type (rows `void-member-narrowing` and `void-object-test`); declare the function's result {repair}"
            ),
        })
    }

    /// The value that the pattern of the element `node` names takes apart,
    /// where it is a variable's own initializer.
    fn pattern_value(&self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let element = if node.kind(ast) == SyntaxKind::BindingElement {
            node
        } else {
            node.parent(ast)
        };
        if element.kind(ast) != SyntaxKind::BindingElement {
            return None;
        }
        let declaration = element.parent(ast).parent(ast);
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration {
            return None;
        }
        let value = declaration.initializer(ast);
        value.is_some().then_some(value)
    }

    /// That of the first value an object literal spreads that keeps `void`
    /// (I-1260), where `node` is the literal or names the `const` that holds
    /// it: the literal's type lists none of the value's members.
    fn spread_void(&mut self, node: Node) -> Option<TypeId> {
        let ast = self.ast;
        let mut literal = skip_parentheses(ast, node);
        if literal.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.checker.get_resolved_symbol(literal);
            if symbol.is_nil() {
                return None;
            }
            let declaration = self.checker.sym(symbol).value_declaration;
            if declaration.is_nil()
                || declaration.kind(ast) != SyntaxKind::VariableDeclaration
                || !self.checker.is_var_const_like(declaration)
                || declaration.initializer(ast).is_nil()
            {
                return None;
            }
            literal = skip_parentheses(ast, declaration.initializer(ast));
        }
        if literal.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return None;
        }
        let properties = literal.properties(ast);
        if !self.work.charge_each(properties.len(), 1) {
            return None;
        }
        properties
            .iter()
            .filter(|property| property.kind(ast) == SyntaxKind::SpreadAssignment)
            .find_map(|spread| self.kept_void(spread.expression(ast)))
    }

    /// The type the check recorded of the value of `node`, where it is a
    /// union with `void`, or `void` and the value is no call's own result.
    fn kept_void(&mut self, node: Node) -> Option<TypeId> {
        let ty = self
            .checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty)
            .filter(|ty| !ty.is_nil())?;
        let flags = self.checker.ty(ty).flags;
        let keeps = if flags.intersects(TypeFlags::UNION) {
            self.may_hold_void(ty)
        } else {
            flags.intersects(TypeFlags::VOID)
                && skip_parentheses(self.ast, node).kind(self.ast) != SyntaxKind::CallExpression
        };
        keeps.then_some(ty)
    }

    /// Whether `void` is `ty` or a member of it.
    fn may_hold_void(&self, ty: TypeId) -> bool {
        self.checker.maybe_type_of_kind(ty, TypeFlags::VOID)
    }
}
