//! The expressions of the subset (D-154): literals, references, operators
//! on numbers, strings and booleans, and the calls of the script's own
//! functions and function values (`Call`, `CallClosure`).
//!
//! Every expression has the type the checker recorded for it
//! (`checker::typed_facts`, D-156), lowered: a literal's is its literal
//! type, as the pin gives it. A read the checker narrowed (its recorded
//! type is not its declared one) is outside the subset (D-157).

use submilli_tsc_contract::typed_ast::TypedExprKind;
use submilli_tsc_contract::{BinOp, ExprId, MangledName, Type, UnOp};

use super::script::{Binding, Lowerer, Step, Stop};
use crate::prelude::{LiteralValue, Node, SyntaxKind, TypeData, TypeId};
use crate::scanner_util::token_to_string;
use crate::sources::literal_text;

impl Lowerer<'_, '_> {
    /// The expression `node` with its type.
    pub(super) fn lower_expression(&mut self, node: Node) -> Step<(ExprId, Type)> {
        // The contract has no parenthesized expression: the expression
        // inside is the node, with its own span and type (the pin's type of
        // the parentheses).
        let node = skip_parentheses(self.ast, node);
        self.enter(node)?;
        let lowered = self.lower_expression_kind(node);
        self.leave();
        lowered
    }

    fn lower_expression_kind(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let ast = self.ast;
        let span = self.span(node)?;
        let (kind, ty) = match node.kind(ast) {
            SyntaxKind::NumericLiteral => {
                let value = self.number_value(node)?;
                (TypedExprKind::Number(value), self.recorded_type(node)?)
            }
            SyntaxKind::StringLiteral => {
                let value = literal_text(node.text(ast));
                (TypedExprKind::String(value), self.recorded_type(node)?)
            }
            SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword => {
                let value = node.kind(ast) == SyntaxKind::TrueKeyword;
                (TypedExprKind::Boolean(value), self.recorded_type(node)?)
            }
            SyntaxKind::Identifier => self.lower_reference(node)?,
            SyntaxKind::PrefixUnaryExpression => self.lower_prefix_unary(node)?,
            SyntaxKind::BinaryExpression => self.lower_binary(node)?,
            SyntaxKind::CallExpression => self.lower_call(node)?,
            _ => return Err(self.refuse_kind(node)),
        };
        let id = self.push_expr(kind, span, ty.clone())?;
        Ok((id, ty))
    }

    /// The refusal of the read `reference`, which the checker narrowed to
    /// `narrowed` from its declared type `declared` (when it recorded one).
    fn refuse_narrowing_of(
        &mut self,
        reference: Node,
        narrowed: TypeId,
        declared: Option<TypeId>,
    ) -> Stop {
        let name = crate::sources::text_of(reference.text(self.ast));
        let note = match declared {
            Some(declared) => format!(
                "the type checker narrows `{name}` to `{}` here; it is declared `{}`",
                self.checker.type_to_string(narrowed),
                self.checker.type_to_string(declared)
            ),
            None => format!("the type checker recorded no declared type for `{name}` here"),
        };
        self.refuse_with_note(reference, &format!("the narrowing of `{name}`"), note)
    }

    /// What the identifier `node` names, when the subset can read it there:
    /// a binding it knows, which the checker did not narrow at this read
    /// (the type it recorded is the symbol's declared type; INT-006 lowers
    /// a narrowed read, D-157).
    pub(super) fn reference(&mut self, node: Node) -> Step<Binding> {
        let facts = self.checker.typed_facts().expression(node).copied();
        let Some(symbol) = facts.and_then(|facts| facts.symbol) else {
            return Err(self.refuse_kind(node));
        };
        if self.is_refused(symbol) {
            // Its declaration's error is the root.
            return Err(Stop::Refused);
        }
        let Some(binding) = self.binding(symbol).cloned() else {
            // A name of the global scope (INT-014), or a declaration the
            // subset has no binding for.
            let name = crate::sources::text_of(node.text(self.ast));
            return Err(self.refuse(node, &format!("the reference to `{name}`")));
        };
        if let Binding::Local(declared) | Binding::Global(_, declared) = &binding {
            // Fails closed: a read of a variable with no declared type
            // recorded is refused too (a defence: the check of every
            // variable read records it).
            if let Some(facts) = facts
                && facts.declared != Some(facts.ty)
            {
                return Err(self.refuse_narrowing_of(node, facts.ty, facts.declared));
            }
            // The read copies its binding's type.
            let span = self.span(node)?;
            self.charge_copy(declared, span)?;
        }
        Ok(binding)
    }

    /// A read of a local, a global or a function.
    fn lower_reference(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let binding = self.reference(node)?;
        let ident = self.ident(node)?;
        Ok(match binding {
            Binding::Local(ty) => (
                TypedExprKind::LocalRef {
                    ident,
                    boxed: false,
                },
                ty,
            ),
            Binding::Global(mangled, ty) => (
                TypedExprKind::GlobalRef {
                    mangled,
                    name: ident,
                },
                ty,
            ),
            Binding::Function(mangled) => {
                let ty = self.recorded_type(node)?;
                (
                    TypedExprKind::FunctionRef {
                        mangled,
                        name: ident,
                    },
                    ty,
                )
            }
        })
    }

    /// `-`, `+`, `~` on a number and `!` on a boolean.
    fn lower_prefix_unary(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let op = match node.operator(ast) {
            SyntaxKind::MinusToken => UnOp::Neg,
            SyntaxKind::PlusToken => UnOp::Pos,
            SyntaxKind::TildeToken => UnOp::BitNot,
            SyntaxKind::ExclamationToken => UnOp::Not,
            _ => return Err(self.refuse_kind(node)),
        };
        let operand_node = node.operand(ast);
        let (operand, operand_ty) = self.lower_expression(operand_node)?;
        let admitted = match op {
            UnOp::Not => is_boolean(&operand_ty),
            _ => operand_ty.widen_literal() == Type::Number,
        };
        if !admitted {
            let construct = format!(
                "the operator `{}` on `{}`",
                token_to_string(node.operator(ast)),
                self.recorded_text(operand_node)
            );
            return Err(self.refuse(node, &construct));
        }
        let ty = self.recorded_type(node)?;
        Ok((TypedExprKind::Unary { op, operand }, ty))
    }

    /// The operators of the subset on numbers, strings and booleans; `+` on
    /// numbers only (on strings it is INT-006's concatenation). `%` is
    /// outside it: the back end computes it otherwise than JavaScript (row
    /// `remainder-operator`).
    fn lower_binary(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let token = node.operator_token(ast).kind(ast);
        let Some((op, operands)) = binary_op(token) else {
            let construct = format!("the operator `{}`", token_to_string(token));
            return Err(self.refuse(node, &construct));
        };
        let (left, right) = (node.left(ast), node.right(ast));
        let (lhs, left_ty) = self.lower_expression(left)?;
        let (rhs, right_ty) = self.lower_expression(right)?;
        let (left_base, right_base) = (left_ty.widen_literal(), right_ty.widen_literal());
        let admitted = match operands {
            Operands::Numbers => left_base == Type::Number && right_base == Type::Number,
            Operands::Comparable => {
                left_base == right_base && matches!(left_base, Type::Number | Type::String)
            }
            Operands::Booleans => is_boolean(&left_ty) && is_boolean(&right_ty),
            // The pin checks that the two sides are comparable.
            Operands::Same => true,
        };
        if !admitted {
            let construct = format!(
                "the operator `{}` on `{}` and `{}`",
                token_to_string(token),
                self.recorded_text(left),
                self.recorded_text(right)
            );
            return Err(self.refuse(node, &construct));
        }
        let ty = self.recorded_type(node)?;
        Ok((TypedExprKind::Binary { op, lhs, rhs }, ty))
    }

    /// A call of a script's function (`Call`) or of a function value
    /// (`CallClosure`), with one argument per parameter.
    fn lower_call(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let callee = node.expression(ast);
        if node.question_dot_token(ast).is_some() {
            return Err(self.refuse(node, "an optional call"));
        }
        if callee.kind(ast) != SyntaxKind::Identifier {
            return Err(self.refuse(node, "a call of a callee that is not a name"));
        }
        // A defence: the pin rejects type arguments to a function of none
        // (TS2558), and a generic callee is refused first.
        if !node.type_arguments(ast).is_empty() {
            return Err(self.refuse_kind(node));
        }
        let binding = self.reference(callee)?;
        let callee_ty = match &binding {
            Binding::Local(ty) | Binding::Global(_, ty) => {
                // The callee's type is a copy of the binding's.
                let at = self.span(callee)?;
                self.charge_copy(ty, at)?;
                ty.clone()
            }
            Binding::Function(_) => self.recorded_type(callee)?,
        };
        // A defence beside the shape: a function type with an optional or
        // rest parameter is outside the subset, so no binding has one.
        let Type::Function {
            params,
            optional: 0,
            has_rest: false,
            ..
        } = callee_ty
        else {
            return Err(self.refuse_kind(node));
        };
        let arguments = node.arguments(ast);
        // A defence: the pin rejects a call of another arity (TS2554).
        if arguments.len() != params.len() {
            return Err(self.refuse_kind(node));
        }
        // A value's read is the callee of a `CallClosure`; a function is
        // named by the `Call`.
        let callee = match binding {
            Binding::Function(mangled) => Callee::Function(mangled),
            Binding::Local(callee_ty) => {
                let ident = self.ident(callee)?;
                Callee::Value(self.push_callee(
                    callee,
                    TypedExprKind::LocalRef {
                        ident,
                        boxed: false,
                    },
                    callee_ty,
                )?)
            }
            Binding::Global(mangled, callee_ty) => {
                let name = self.ident(callee)?;
                Callee::Value(self.push_callee(
                    callee,
                    TypedExprKind::GlobalRef { mangled, name },
                    callee_ty,
                )?)
            }
        };
        let mut args = Vec::with_capacity(params.len());
        for argument in arguments.iter() {
            args.push(self.lower_expression(argument)?.0);
        }
        let result_ty = self.recorded_type(node)?;
        let kind = match callee {
            Callee::Function(mangled) => TypedExprKind::Call {
                mangled,
                args,
                type_predicate: None,
            },
            Callee::Value(callee) => TypedExprKind::CallClosure { callee, args },
        };
        Ok((kind, result_ty))
    }

    /// The callee of a `CallClosure`: a level of the typed tree below the
    /// call.
    fn push_callee(&mut self, callee: Node, kind: TypedExprKind, ty: Type) -> Step<ExprId> {
        self.enter(callee)?;
        let pushed = self
            .span(callee)
            .and_then(|span| self.push_expr(kind, span, ty));
        self.leave();
        pushed
    }

    /// The checker's text of the type it recorded for `node` (in
    /// parentheses or not), for a refusal's phrase.
    fn recorded_text(&mut self, node: Node) -> String {
        let node = skip_parentheses(self.ast, node);
        match self.checker.typed_facts().expression(node).copied() {
            Some(facts) => self.checker.type_to_string(facts.ty),
            // A defence: every lowered operand has its record.
            None => "?".to_string(),
        }
    }

    /// The lowered type the checker recorded for `node`.
    fn recorded_type(&mut self, node: Node) -> Step<Type> {
        let Some(facts) = self.checker.typed_facts().expression(node).copied() else {
            return Err(self.refuse_kind(node));
        };
        self.lower_type_at(facts.ty, node)
    }

    /// The value of the numeric literal `node`, from the literal type the
    /// checker gave it.
    fn number_value(&mut self, node: Node) -> Step<f64> {
        let Some(facts) = self.checker.typed_facts().expression(node).copied() else {
            return Err(self.refuse_kind(node));
        };
        match &self.checker.ty(facts.ty).data {
            TypeData::Literal(literal) => match &literal.value {
                Some(LiteralValue::Number(number)) => Ok(number.0),
                _ => Err(self.refuse_kind(node)),
            },
            _ => Err(self.refuse_kind(node)),
        }
    }
}

/// What a call calls: a script's function by its mangled name, or the value
/// of the callee expression.
enum Callee {
    Function(MangledName),
    Value(ExprId),
}

/// The operands an operator of the subset takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operands {
    /// Arithmetic and bitwise operators: two numbers.
    Numbers,
    /// `<`, `>`, `<=`, `>=`: two numbers or two strings.
    Comparable,
    /// `&&`, `||`: two booleans.
    Booleans,
    /// `===`, `!==`: two values the pin compares.
    Same,
}

fn binary_op(token: SyntaxKind) -> Option<(BinOp, Operands)> {
    use Operands::{Booleans, Comparable, Numbers, Same};
    Some(match token {
        SyntaxKind::PlusToken => (BinOp::Add, Numbers),
        SyntaxKind::MinusToken => (BinOp::Sub, Numbers),
        SyntaxKind::AsteriskToken => (BinOp::Mul, Numbers),
        SyntaxKind::SlashToken => (BinOp::Div, Numbers),
        SyntaxKind::AsteriskAsteriskToken => (BinOp::Pow, Numbers),
        SyntaxKind::AmpersandToken => (BinOp::BitAnd, Numbers),
        SyntaxKind::BarToken => (BinOp::BitOr, Numbers),
        SyntaxKind::CaretToken => (BinOp::BitXor, Numbers),
        SyntaxKind::LessThanLessThanToken => (BinOp::Shl, Numbers),
        SyntaxKind::GreaterThanGreaterThanToken => (BinOp::Shr, Numbers),
        SyntaxKind::GreaterThanGreaterThanGreaterThanToken => (BinOp::UnsignedShr, Numbers),
        SyntaxKind::LessThanToken => (BinOp::Lt, Comparable),
        SyntaxKind::GreaterThanToken => (BinOp::Gt, Comparable),
        SyntaxKind::LessThanEqualsToken => (BinOp::Le, Comparable),
        SyntaxKind::GreaterThanEqualsToken => (BinOp::Ge, Comparable),
        SyntaxKind::EqualsEqualsEqualsToken => (BinOp::Eq, Same),
        SyntaxKind::ExclamationEqualsEqualsToken => (BinOp::NotEq, Same),
        SyntaxKind::AmpersandAmpersandToken => (BinOp::And, Booleans),
        SyntaxKind::BarBarToken => (BinOp::Or, Booleans),
        _ => return None,
    })
}

fn is_boolean(ty: &Type) -> bool {
    matches!(ty, Type::Boolean | Type::BooleanLiteral(_))
}

/// `node` without the parentheses around it.
fn skip_parentheses(ast: &crate::ast::Ast, mut node: Node) -> Node {
    while node.kind(ast) == SyntaxKind::ParenthesizedExpression {
        node = node.expression(ast);
    }
    node
}
