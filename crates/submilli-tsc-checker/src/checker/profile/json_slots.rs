//! The annotated variables a direct `JSON.parse` call initializes in
//! `submilli` mode (row `typed-json-slot`, the operator's O-114, D-1089;
//! PRF-009). The runtime's `parse` gives `unknown` (row
//! `product-intrinsics`), which TypeScript assigns to no annotated type,
//! where its library's `any` goes to every one. An annotated `const` or
//! `let` whose initializer is the call itself holds the call's value tested
//! against its type when the program runs, as `JSON.parse(text) as T` is:
//! the pin's assignability check is left out here, and the lowering writes
//! the checked cast at the same answer (`lowering/script.rs`,
//! `lowering/patterns.rs`). The slots are those of the runtime's front end
//! (its `lower_json_initializers`): no assignment, argument, `return` or
//! default, and no value held as `unknown` first.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use crate::prelude::*;

impl Checker<'_> {
    /// Row `typed-json-slot` (O-114): whether the variable declaration
    /// `declaration` is an annotated `const` or `let` initialized by a call
    /// of the prelude's `JSON.parse` itself (in parentheses or not, `parse`
    /// by its name or a literal key), in `submilli` mode. Asked once the
    /// initializer is checked.
    pub fn hook_json_slot(&mut self, declaration: Node) -> bool {
        if self.compiler_options.submilli_scope().is_none() {
            return false;
        }
        let ast = self.ast;
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_nil()
            || declaration.initializer(ast).is_nil()
        {
            return false;
        }
        let list = declaration.parent(ast);
        if list.kind(ast) != SyntaxKind::VariableDeclarationList {
            return false;
        }
        let kind = self.get_combined_node_flags_cached(declaration) & NodeFlags::BLOCK_SCOPED;
        if kind != NodeFlags::CONST && kind != NodeFlags::LET {
            return false;
        }
        let call = skip_parentheses(ast, declaration.initializer(ast));
        if call.kind(ast) != SyntaxKind::CallExpression || call.question_dot_token(ast).is_some() {
            return false;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        let named = match callee.kind(ast) {
            SyntaxKind::PropertyAccessExpression => {
                let name = callee.name(ast);
                name.kind(ast) == SyntaxKind::Identifier && name.text(ast) == "parse"
            }
            SyntaxKind::ElementAccessExpression => {
                let key = skip_parentheses(ast, callee.argument_expression(ast));
                is_string_literal_like(ast, key) && key.text(ast) == "parse"
            }
            _ => false,
        };
        if !named || callee.question_dot_token(ast).is_some() {
            return false;
        }
        let receiver = skip_parentheses(ast, callee.expression(ast));
        if receiver.kind(ast) != SyntaxKind::Identifier || receiver.text(ast) != "JSON" {
            return false;
        }
        let symbol = self.get_resolved_symbol(receiver);
        let declared = self.sym(symbol).value_declaration;
        self.is_prelude_declaration(declared)
    }
}
