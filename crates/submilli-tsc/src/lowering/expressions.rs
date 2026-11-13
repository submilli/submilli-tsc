//! The expressions of the subset (D-154): literals, references, operators
//! on numbers, strings and booleans, and the calls of the script's own
//! functions and function values (`Call`, `CallClosure`). What a name or a
//! member of the global scope is, and a call of one, are `members`' and
//! `calls`' (INT-014).
//!
//! Every expression has the type the checker recorded for it
//! (`checker::typed_facts`, D-156), lowered: a literal's is its literal
//! type, as the pin gives it. A read the checker narrowed (its recorded
//! type is not its declared one) is outside the subset (D-157).

use submilli_tsc_contract::typed_ast::TypedExprKind;
use submilli_tsc_contract::{BinOp, ExprId, Ident, MangledName, Type, UnOp};

use super::script::{Binding, Lowerer, Step, Stop};
use crate::prelude::{LiteralValue, Node, SymbolId, SyntaxKind, TypeData, TypeId};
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
            SyntaxKind::NullKeyword => (TypedExprKind::Null, self.recorded_type(node)?),
            SyntaxKind::Identifier if self.is_undefined(node) => {
                (TypedExprKind::Undefined, self.recorded_type(node)?)
            }
            SyntaxKind::Identifier => self.lower_reference(node)?,
            SyntaxKind::PrefixUnaryExpression => self.lower_prefix_unary(node)?,
            SyntaxKind::BinaryExpression => self.lower_binary(node)?,
            SyntaxKind::CallExpression => self.lower_call(node)?,
            SyntaxKind::PropertyAccessExpression => self.lower_property_access(node)?,
            _ => return Err(self.refuse_kind(node)),
        };
        let id = self.push_expr(kind, span, ty.clone())?;
        Ok((id, ty))
    }

    /// Whether the identifier `node` is the global `undefined`, the
    /// checker's own symbol, which no declaration stands behind: the
    /// value, as `null` is.
    fn is_undefined(&self, node: Node) -> bool {
        self.checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)
            .is_some_and(|symbol| symbol == self.checker.undefined_symbol)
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
                self.type_text(narrowed),
                self.type_text(declared)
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
        if matches!(binding, Binding::Local(_) | Binding::Global(..)) {
            // Fails closed: a read of a variable with no declared type
            // recorded is refused too (a defence: the check of every
            // variable read records it).
            // A place declared `NoInfer<T>` holds a `T`: the mark is no
            // narrowing.
            if let Some(facts) = facts
                && facts.declared.map(|declared| self.unmarked(declared)) != Some(facts.ty)
            {
                return Err(self.refuse_narrowing_of(node, facts.ty, facts.declared));
            }
        }
        Ok(binding)
    }

    /// A read of a local, a global or a function of the script, or of a
    /// value of the global scope.
    fn lower_reference(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        if let Some(symbol) = self.unbound_symbol(node) {
            // An enum's object (`Object.keys(E)`) has no value in the
            // contract (EXT-001 proposes its form, D-214).
            if self
                .checker
                .sym(symbol)
                .flags
                .intersects(crate::prelude::SymbolFlags::ENUM)
            {
                let name = crate::sources::text_of(node.text(self.ast));
                return Err(self.refuse(node, &format!("the enum `{name}` as a value")));
            }
            return self.lower_global_reference(node, symbol);
        }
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

    /// The symbol the identifier `node` resolved to, when the script
    /// neither binds it nor refused its declaration: a name of the global
    /// scope, or of a declaration the subset has no binding for.
    fn unbound_symbol(&self, node: Node) -> Option<SymbolId> {
        let symbol = self
            .checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.symbol)?;
        (!self.is_refused(symbol) && self.binding(symbol).is_none()).then_some(symbol)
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
        let operand_ty = self.read_type(operand_node, operand_ty)?;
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

    /// The type TypeScript reads the operand `node` as, whose expression
    /// has the type `ty` in the tree, for an operator's or a condition's
    /// check: a value that its declaration keeps as a reference to an
    /// alias ([`Self::value_type`]) has the alias's type, an alias's label
    /// is the type it names, and an enum is the primitive its members are
    /// (TypeScript's `number` for a numeric enum, `string` for a string
    /// one). An operator is TypeScript's on what the operand is, not on
    /// how the tree spells it or the back end keeps it.
    pub(super) fn read_type(&mut self, node: Node, ty: Type) -> Step<Type> {
        let ty = match ty {
            Type::AliasRef { .. } => self.recorded_type(node)?,
            other => other,
        };
        Ok(operand_reading(&ty))
    }

    /// The operators of the subset on numbers, strings and booleans; `+` on
    /// numbers only (on strings it is INT-006's concatenation). `%` is the
    /// runtime's remainder, which differs from JavaScript's at edge values
    /// (row `remainder-operator`, a §12 `runtime` row, D-172).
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
        let left_ty = self.read_type(left, left_ty)?;
        let right_ty = self.read_type(right, right_ty)?;
        let (left_base, right_base) = (left_ty.widen_literal(), right_ty.widen_literal());
        let admitted = match operands {
            Operands::Numbers => left_base == Type::Number && right_base == Type::Number,
            Operands::Comparable => {
                left_base == right_base && matches!(left_base, Type::Number | Type::String)
            }
            Operands::Booleans => is_boolean(&left_ty) && is_boolean(&right_ty),
            // The pin checks that the two sides are comparable. A value of
            // the global scope's types or of a type parameter is compared
            // as INT-006 lowers it.
            Operands::Same => is_first_subset(&left_ty) && is_first_subset(&right_ty),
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

    /// A call: of a script's function (`Call`, or `GenericCall` for a
    /// generic one) or of a function value (`CallClosure`), with one
    /// argument per parameter; or of a name or member of the global scope
    /// (`calls`).
    fn lower_call(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let callee = node.expression(ast);
        if node.question_dot_token(ast).is_some() {
            return Err(self.refuse(node, "an optional call"));
        }
        match callee.kind(ast) {
            SyntaxKind::Identifier => {}
            SyntaxKind::PropertyAccessExpression => return self.lower_member_call(node, callee),
            _ => return self.lower_value_call(node, callee),
        }
        if let Some(symbol) = self.unbound_symbol(callee) {
            return self.lower_named_call(node, callee, symbol);
        }
        let generic = self
            .checker
            .typed_facts()
            .expression(callee)
            .and_then(|facts| facts.symbol)
            .and_then(|symbol| self.generic_function(symbol));
        if let Some(signature) = generic {
            return match self.reference(callee)? {
                Binding::Function(mangled) => self.lower_generic_call(node, mangled, &signature),
                // A defence: a generic function's binding is a function.
                _ => Err(self.refuse_kind(node)),
            };
        }
        // A binding that holds a value of an interface with a call
        // signature (`const S = String`) is called through the interface's
        // method `@call`, as the value itself is (`calls`). A value of a
        // function type is one by the type TypeScript reads it as (an
        // alias's label is the function type it names).
        let held = self
            .checker
            .typed_facts()
            .expression(callee)
            .and_then(|facts| facts.symbol)
            .and_then(|symbol| match self.binding(symbol) {
                Some(Binding::Local(ty) | Binding::Global(_, ty)) => Some(ty.clone()),
                Some(Binding::Function(_)) | None => None,
            });
        if let Some(ty) = held
            && !matches!(self.read_type(callee, ty)?, Type::Function { .. })
        {
            return self.lower_value_call(node, callee);
        }
        // The callee first: a function whose declaration was refused is
        // that error's, and its call no second one (I-113).
        let binding = self.reference(callee)?;
        // A defence: the pin rejects type arguments to a function of none
        // (TS2558), and a generic callee is lowered above.
        if !node.type_arguments(ast).is_empty() {
            return Err(self.refuse_kind(node));
        }
        let callee_ty = match &binding {
            Binding::Local(ty) | Binding::Global(_, ty) => ty.clone(),
            Binding::Function(_) => self.recorded_type(callee)?,
        };
        // A call of a function value whose type has an optional or a rest
        // parameter binds its arguments as a call into the global scope
        // does (omitted ones, the rest's array): INT-006's. The callee's
        // type is the one TypeScript reads it as (an alias's label is the
        // function type it names).
        let Type::Function {
            params,
            optional: 0,
            has_rest: false,
            ..
        } = self.read_type(callee, callee_ty)?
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
                Callee::Value(self.push_read(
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
                Callee::Value(self.push_read(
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

    /// A read of a name the walk builds for `node` rather than lowers (the
    /// callee of a `CallClosure`, the target a compound assignment reads):
    /// a level of the typed tree below its parent.
    fn push_read(&mut self, node: Node, kind: TypedExprKind, ty: Type) -> Step<ExprId> {
        self.enter(node)?;
        let pushed = self
            .span(node)
            .and_then(|span| self.push_expr(kind, span, ty));
        self.leave();
        pushed
    }

    /// The target of an assignment, `node`: a local or a global the subset
    /// binds, at a read the checker did not narrow, and its name.
    pub(super) fn assignment_target(&mut self, node: Node) -> Step<(Assigned, Ident)> {
        // A defence: `reference` refuses any other target with the same error.
        if node.kind(self.ast) != SyntaxKind::Identifier {
            return Err(self.refuse_kind(node));
        }
        let assigned = match self.reference(node)? {
            Binding::Local(ty) => Assigned::Local(ty),
            Binding::Global(mangled, ty) => Assigned::Global(mangled, ty),
            // A defence: an assignment to a function is the pin's error
            // (TS2630).
            Binding::Function(_) => return Err(self.refuse_kind(node)),
        };
        Ok((assigned, self.ident(node)?))
    }

    /// The compound assignment `node` (`x %= y`, the operator `op` on
    /// numbers) in the contract's shape: an assignment of `x op y`, whose
    /// left operand reads the target (upstream's `infer_compound_assign`
    /// builds the same). Its target, the target's name and the value.
    pub(super) fn lower_compound_assignment(
        &mut self,
        node: Node,
        op: BinOp,
    ) -> Step<(Assigned, Ident, ExprId)> {
        // The value is a level of the tree, as the binary it is.
        self.enter(node)?;
        let lowered = self.lower_compound_value(node, op);
        self.leave();
        lowered
    }

    fn lower_compound_value(&mut self, node: Node, op: BinOp) -> Step<(Assigned, Ident, ExprId)> {
        let target = node.left(self.ast);
        let (assigned, ident) = self.assignment_target(target)?;
        let (read, read_ty) = match &assigned {
            Assigned::Local(ty) => (
                TypedExprKind::LocalRef {
                    ident: ident.clone(),
                    boxed: false,
                },
                ty.clone(),
            ),
            Assigned::Global(mangled, ty) => (
                TypedExprKind::GlobalRef {
                    mangled: mangled.clone(),
                    name: ident.clone(),
                },
                ty.clone(),
            ),
        };
        let lhs = self.push_read(target, read, read_ty.clone())?;
        let right = node.right(self.ast);
        let (rhs, right_ty) = self.lower_expression(right)?;
        let right_ty = self.read_type(right, right_ty)?;
        let target_ty = self.read_type(target, read_ty)?;
        // A defence: the pin rejects `%=` of operands other than numbers
        // and bigints (TS2362, TS2363), and a bigint's type is refused at
        // its declaration.
        if target_ty.widen_literal() != Type::Number || right_ty.widen_literal() != Type::Number {
            let construct = format!(
                "the operator `{}` on `{}` and `{}`",
                token_to_string(node.operator_token(self.ast).kind(self.ast)),
                self.recorded_text(target),
                self.recorded_text(right)
            );
            return Err(self.refuse(node, &construct));
        }
        let ty = self.recorded_type(node)?;
        let span = self.span(node)?;
        let value = self.push_expr(TypedExprKind::Binary { op, lhs, rhs }, span, ty)?;
        Ok((assigned, ident, value))
    }

    /// The checker's text of the type it recorded for `node` (in
    /// parentheses or not), for a refusal's phrase.
    pub(super) fn recorded_text(&mut self, node: Node) -> String {
        let node = skip_parentheses(self.ast, node);
        match self.checker.typed_facts().expression(node).copied() {
            Some(facts) => self.type_text(facts.ty),
            // A defence: every lowered operand has its record.
            None => "?".to_string(),
        }
    }

    /// The lowered type the checker recorded for `node`.
    pub(super) fn recorded_type(&mut self, node: Node) -> Step<Type> {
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
        SyntaxKind::PercentToken => (BinOp::Rem, Numbers),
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

/// What an assignment writes: a local, or a global of its mangled name,
/// with the binding's declared type.
pub(super) enum Assigned {
    Local(Type),
    Global(MangledName, Type),
}

/// `ty` as an operator reads it ([`Lowerer::read_type`]): without the
/// aliases' labels, an enum as its members' primitive, each member of a
/// union so. Iterative over the labels; a union's members are no unions.
fn operand_reading(ty: &Type) -> Type {
    match ty.peel() {
        Type::NumberEnum { .. } => Type::Number,
        Type::StringEnum { .. } => Type::String,
        Type::Union(members) => Type::union(
            members
                .iter()
                .map(|member| match member.peel() {
                    Type::NumberEnum { .. } => Type::Number,
                    Type::StringEnum { .. } => Type::String,
                    other => other.clone(),
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

fn is_boolean(ty: &Type) -> bool {
    matches!(ty, Type::Boolean | Type::BooleanLiteral(_))
}

/// Whether `ty` is a type of the first lowering (D-154): a number, a
/// string, a boolean, one of their literals, `void` or a function. The
/// types INT-014 adds (`unknown`, a type parameter, an interface of the
/// global scope) are values the operators and conditions do not take yet.
pub(super) fn is_first_subset(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Number
            | Type::NumberLiteral(_)
            | Type::String
            | Type::StringLiteral(_)
            | Type::Boolean
            | Type::BooleanLiteral(_)
            | Type::Void
            | Type::Function { .. }
    )
}

/// `node` without the parentheses around it.
pub(super) fn skip_parentheses(ast: &crate::ast::Ast, mut node: Node) -> Node {
    while node.kind(ast) == SyntaxKind::ParenthesizedExpression {
        node = node.expression(ast);
    }
    node
}
