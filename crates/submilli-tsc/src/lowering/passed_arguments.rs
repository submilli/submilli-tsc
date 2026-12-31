//! The call of a function's value passes the arguments that are written, no
//! more (I-2037): `f("a")` of an `f: (a: string, b?: number) => number`.
//!
//! A function's value may count its arguments whatever its type says: a
//! function of a rest parameter (`(...xs) => xs.length`), or a built-in one
//! (`Number`, an array's `slice` held at an object type), passed where
//! TypeScript takes an optional parameter. JavaScript gives it no `undefined`
//! for an argument left out, where a call bound to the type's parameters
//! passes one. So, as for an overloaded value (`overload_sets`):
//!
//! - **A call that leaves arguments out** views the value as a function of
//!   the arguments it passes ([`Lowerer::at_passed_arguments`]).
//! - **A call with a spread** that may leave some out, as a run alone tells,
//!   is one of `Object`'s call signature on the value
//!   (`Lowerer::overload_object_call`, by
//!   [`Lowerer::spreads_an_unknown_count`]).
//!
//! A function that the program writes with no rest parameter, called by its
//! name or where it is written, reads an argument left out as `undefined`
//! either way, and is called at its own parameters. So is a method, which its
//! receiver's type names.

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

use submilli_front_end::typed_ast::{GlobalKind, TypedExprKind};
use submilli_front_end::{ExprId, Type};

use super::script::{Lowerer, Step, binding_kind};
use crate::ast::{Ast, skip_outer_expressions, skip_parentheses};
use crate::prelude::{Node, OuterExpressionKinds, SyntaxKind};

/// The expression `node` as it is with no parentheses and no assertion (`!`,
/// `as`, `satisfies`) around it, whose value it is.
fn unasserted(ast: &Ast, node: Node) -> Node {
    let kinds = OuterExpressionKinds::OEK_PARENTHESES | OuterExpressionKinds::OEK_ASSERTIONS;
    skip_outer_expressions(ast, node, kinds)
}

/// The callee of the call `node` as it is with no parentheses and no assertion
/// around it: `o.f` of `(o.f as F)(x)` and of `o.f!(x)`, whose `this` is `o`.
fn written_callee(ast: &Ast, node: Node) -> Node {
    unasserted(ast, node.expression(ast))
}

impl Lowerer<'_, '_> {
    /// The value `value` of the callee of the call `node`, of the function type
    /// `ty`, built at the current level and entered `reached` levels below it,
    /// viewed (a `Cast` with no check, a level above it) as a function of the
    /// arguments the call passes where it leaves some out: the function may
    /// have a rest parameter, or be a built-in one, that counts its arguments
    /// (`many` of `(...xs) => xs.length` called as an `(a: string, b?: number)
    /// => number`; an array's `slice` held at an object type), and JavaScript
    /// gives it no `undefined` for one left out. As it is for any other call,
    /// and for a function whose own declaration has no rest parameter
    /// ([`Self::counts_no_arguments`]), which reads one left out as
    /// `undefined` either way.
    pub(super) fn at_passed_arguments(
        &mut self,
        node: Node,
        (value, ty): (ExprId, Type),
        reached: u32,
    ) -> Step<(ExprId, Type)> {
        let Some(view) = self.function_at_fewer_arguments(node, &ty) else {
            return Ok((value, ty));
        };
        if self.counts_no_arguments(node) {
            return Ok((value, ty));
        }
        // (The call's span: the view is of the call, and the callee's own type
        // is the function's.)
        let span = self.span(node)?;
        self.sink(node, reached, 1)?;
        let cast = TypedExprKind::Cast {
            value,
            target_ty: view.clone(),
            check: None,
        };
        Ok((self.push_expr(cast, span, view.clone())?, view))
    }

    /// `function` with the parameters that the arguments of the call `node`
    /// are of alone, where the call leaves fixed parameters out (optional
    /// ones, or ones of `void`); `None` where it leaves none out, and of a
    /// spread, whose count is known at run time alone.
    fn function_at_fewer_arguments(&self, node: Node, function: &Type) -> Option<Type> {
        let arguments = self.call_arguments(node);
        let Type::Function {
            generics,
            params,
            optional,
            ret,
            has_rest,
            predicate,
        } = function.peel()
        else {
            return None;
        };
        let fixed = params.len().saturating_sub(usize::from(*has_rest));
        let left_out = fixed
            .checked_sub(arguments.len())
            .filter(|left| *left > 0)?;
        if arguments.iter().any(|argument| self.is_spread(argument)) {
            return None;
        }
        Some(Type::Function {
            generics: generics.clone(),
            params: params.iter().take(arguments.len()).cloned().collect(),
            optional: optional.saturating_sub(left_out),
            ret: ret.clone(),
            has_rest: false,
            predicate: predicate.clone(),
        })
    }

    /// Whether the call `node` of a function's value spreads its
    /// arguments where some may be left out, which a run of it tells alone
    /// (`f(...t)` of a `t: [string, number?]`). A callee that a value other than
    /// a list holds (`o.f`, and `o.f!` or `(o.f as F)`) may be a built-in method
    /// that reads it as `this`, which a call by `Object`'s call signature does
    /// not pass (I-350): I-3296.
    pub(super) fn spreads_an_unknown_count(&mut self, node: Node) -> Step<bool> {
        let ast = self.ast;
        let arguments = self.call_arguments(node);
        if !arguments.iter().any(|argument| self.is_spread(argument)) {
            return Ok(false);
        }
        let Some(resolved) = self.resolved_signature(node) else {
            return Ok(false);
        };
        let signature = self.lower_signature_type(resolved, node)?;
        let Some(Type::Function {
            generics,
            params,
            has_rest,
            ..
        }) = signature.as_ref().map(Type::peel)
        else {
            return Ok(false);
        };
        let fixed = params.len().saturating_sub(usize::from(*has_rest));
        // (A defence: a call's signature is the instance that it resolved to,
        // of no type parameters.)
        if !generics.is_empty()
            || !self.checker.sig(resolved).type_parameters.is_empty()
            || self.certain_arguments(&arguments) >= fixed
            || self.counts_no_arguments(node)
        {
            return Ok(false);
        }
        let callee = written_callee(ast, node);
        Ok(match callee.kind(ast) {
            SyntaxKind::PropertyAccessExpression => false,
            SyntaxKind::ElementAccessExpression => {
                let list = unasserted(ast, callee.expression(ast));
                self.expression_facts(list)
                    .map(|facts| facts.ty)
                    .is_some_and(|ty| self.checker.is_array_or_tuple_type(ty))
            }
            _ => true,
        })
    }

    /// Whether the callee of the call `node` is a function that the program
    /// writes with no rest parameter: a function expression or an arrow
    /// function, a `const` whose value is one, or a function declaration.
    fn counts_no_arguments(&self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::CallExpression {
            return false;
        }
        let callee = written_callee(ast, node);
        let function = if matches!(
            callee.kind(ast),
            SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction
        ) {
            callee
        } else {
            let symbol = self.expression_facts(callee).and_then(|facts| facts.symbol);
            let Some(symbol) = symbol.filter(|symbol| !symbol.is_nil()) else {
                return false;
            };
            let declaration = self.checker.sym(symbol).value_declaration;
            if declaration.is_nil() {
                return false;
            }
            match declaration.kind(ast) {
                SyntaxKind::FunctionDeclaration => declaration,
                SyntaxKind::VariableDeclaration
                    if declaration.name(ast).kind(ast) == SyntaxKind::Identifier
                        && binding_kind(ast, declaration.parent(ast))
                            == Some(GlobalKind::Const)
                        && declaration.initializer(ast).is_some() =>
                {
                    skip_parentheses(ast, declaration.initializer(ast))
                }
                _ => return false,
            }
        };
        matches!(
            function.kind(ast),
            SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
        ) && !function
            .parameters(ast)
            .iter()
            .any(|parameter| parameter.dot_dot_dot_token(ast).is_some())
    }
}
