//! The hints of the pin's errors about where a body's control goes
//! (DIA-004), which the runtime has as rules of its own: a `switch` clause
//! that falls through (TS7029), a function or a getter that ends with no
//! value (TS2355, TS2366, TS7030, TS2378), a `return` outside a function
//! (TS1108), a property read before its initializer ran (TS2729).

use super::{Hinter, is_ended};
use crate::ast::skip_parentheses;
use crate::diagnostic::Help;
use crate::prelude::{Node, SyntaxKind};
use submilli_front_end::compiler_error::CompilerFailure;

/// The codes of this family.
pub(super) const CODES: [i32; 7] = [7029, 2355, 2366, 7030, 2378, 1108, 2729];

impl Hinter<'_, '_, '_, '_> {
    /// The hints of the error of `code` at `node` of the file `root`.
    pub(super) fn flow(
        &mut self,
        code: i32,
        root: Node,
        node: Node,
    ) -> Result<Vec<Help>, CompilerFailure> {
        let text = match code {
            7029 => return self.fallthrough(root, node),
            // (A getter has TS2378 beside it, and no type `void`.)
            2355 if node.parent(self.ast).kind(self.ast) == SyntaxKind::GetAccessor => {
                "add a `return` with the value the getter reads"
            }
            2355 => {
                "no path of the function returns a value: add a `return` with one, or declare the return type `void`"
            }
            2366 => {
                "a path reaches the end of the body with no `return`: return a value there, or `throw` where the path cannot be reached"
            }
            7030 => {
                "end every path with a `return`: where there is no value, write `return undefined;`"
            }
            2378 => "add a `return` with the value the getter reads",
            1108 => "wrap the body in a function: `function name(): R { return …; }`",
            _ => return Ok(self.used_before_initialization(node)),
        };
        Ok(vec![Help::Note {
            text: text.to_string(),
        }])
    }

    /// TS7029: a `break` at the clause's end.
    fn fallthrough(&mut self, root: Node, node: Node) -> Result<Vec<Help>, CompilerFailure> {
        let ast = self.ast;
        let mut clause = node;
        // (The pin reports the code at a clause alone.)
        while clause.is_some()
            && !matches!(
                clause.kind(ast),
                SyntaxKind::CaseClause | SyntaxKind::DefaultClause
            )
        {
            if !self.work.charge(1) {
                return Ok(Vec::new());
            }
            clause = clause.parent(ast);
        }
        if clause.is_nil() {
            return Ok(Vec::new());
        }
        let mut helps = vec![Help::Note {
            text: "add `break;` at the end of the case body, or `return …;` if the body returns from the enclosing function".to_string(),
        }];
        if let Some(last) = clause.statements(ast).iter().last() {
            let end = last.end(ast);
            let replacement = if is_ended(ast, root, end) {
                " break;"
            } else {
                "; break;"
            };
            helps.push(Help::Rewrite {
                span: self.files.span(root, end, end)?,
                replacement: replacement.to_string(),
                label: "end the case body".to_string(),
            });
        }
        Ok(helps)
    }

    /// TS2729: why the property has no value yet, and where to read it.
    fn used_before_initialization(&mut self, node: Node) -> Vec<Help> {
        let ast = self.ast;
        let access = node.parent(ast);
        let of_this = access.is_some()
            && access.kind(ast) == SyntaxKind::PropertyAccessExpression
            && skip_parentheses(ast, access.expression(ast)).kind(ast) == SyntaxKind::ThisKeyword;
        let texts = if of_this {
            let name = crate::sources::text_of(node.text(ast));
            [
                format!(
                    "field initializers run in declaration order, before the constructor assigns parameter properties, so `this.{name}` is still `undefined` here"
                ),
                "read it in the constructor instead, or declare the field it depends on first"
                    .to_string(),
            ]
        } else {
            [
                "initializers run in declaration order, so the property is still `undefined` here"
                    .to_string(),
                "declare the property it depends on first".to_string(),
            ]
        };
        texts.map(|text| Help::Note { text }).into()
    }
}
