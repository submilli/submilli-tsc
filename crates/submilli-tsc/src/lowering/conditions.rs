//! The operators that decide a value's truth or its kind (INT-006,
//! D-227): `? :`, `??`, `typeof x` compared with a tag, and `x!`. (`!`,
//! `&&`, `||`, `===` and `!==` are plain operators on values of any type,
//! `expressions`; the conditions of `if` and `while` are `statements`'.)
//!
//! A value's truth is JavaScript's (`ToBoolean`), which the back end
//! decides by the value's type, and each operator's type is the one the
//! checker recorded. What narrows a name inside an operand is nothing of
//! these nodes: each narrowed read carries its own narrowing
//! (`narrowing`).

use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind, TypeofTagKind};
use submilli_front_end::{ExprId, Span, Type, UnOp};

use super::dispatch::Temporary;
use super::expressions::skip_parentheses;
use super::held_generics::{HeldGenerics, held_generics};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SymbolFlags, SyntaxKind, TypeFacts, TypeFlags, TypeId};
use crate::sources::literal_text;

/// `typeof x` compared with a string literal: `typeof x === "number"`,
/// either side first.
#[derive(Clone, Copy)]
pub(super) struct TypeofComparison {
    /// The operand of `typeof`.
    pub(super) operand: Node,
    /// The literal.
    tag: Node,
    /// Whether the comparison is `!==`.
    negated: bool,
}

/// What a comparison of `typeof x` with a string decides.
enum Tag {
    /// One of the tags a value has.
    Kind(TypeofTagKind),
    /// `"symbol"`, which TypeScript admits and no value of the runtime
    /// has.
    Symbol,
}

/// The role of the temporary that holds the operand of `typeof` as a
/// value, `#typeof_<n>` (the validator tells it by it).
pub(super) const TYPEOF_TEMPORARY: &str = "typeof";

/// The tags a value's `typeof` chain tests, in order, each with its text;
/// a value none passes is `"object"`. (`"symbol"` no value of the runtime
/// has.)
const TYPEOF_TAGS: [(TypeofTagKind, &str); 6] = [
    (TypeofTagKind::Undefined, "undefined"),
    (TypeofTagKind::BigInt, "bigint"),
    (TypeofTagKind::Number, "number"),
    (TypeofTagKind::String, "string"),
    (TypeofTagKind::Boolean, "boolean"),
    (TypeofTagKind::Function, "function"),
];

/// Whether an expression of the kind `kind` makes the value it gives, whose
/// truth and nullishness are the same whatever its operands hold: a literal,
/// a function, a `new`, a `typeof`. (Not an operator: `!x` is typed `false`
/// where TypeScript narrows `x` to an object, which `x` may no longer hold.)
pub(super) fn makes_its_value(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::RegularExpressionLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ClassExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::VoidExpression
    )
}

fn tag_of(text: &str) -> Option<Tag> {
    Some(Tag::Kind(match text {
        "undefined" => TypeofTagKind::Undefined,
        "bigint" => TypeofTagKind::BigInt,
        "number" => TypeofTagKind::Number,
        "string" => TypeofTagKind::String,
        "boolean" => TypeofTagKind::Boolean,
        "object" => TypeofTagKind::Object,
        "function" => TypeofTagKind::Function,
        "symbol" => return Some(Tag::Symbol),
        _ => return None,
    }))
}

impl Lowerer<'_, '_> {
    /// `condition ? a : b`: a `Ternary`, of the type the checker gave it.
    /// Each of the three is lowered, so a construct refused in one hides
    /// none in another.
    pub(super) fn lower_conditional(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let (condition, when_true, when_false) = (
            node.condition(ast),
            node.when_true(ast),
            node.when_false(ast),
        );
        let cond = self.sibling_unit(condition, |lowerer| lowerer.lower_expression(condition))?;
        let then_ = self.sibling_unit(when_true, |lowerer| lowerer.lower_expression(when_true))?;
        let else_ =
            self.sibling_unit(when_false, |lowerer| lowerer.lower_expression(when_false))?;
        let (Some((cond, _)), Some(then_), Some(else_)) = (cond, then_, else_) else {
            return Err(super::script::Stop::Refused);
        };
        let ty = self.recorded_type(node)?;
        let (then_, else_) = (then_.0, else_.0);
        self.missing_facts.decided_casts.insert(node);
        if self.is_truth_of_any(node, &ty, [(when_true, then_), (when_false, else_)])? {
            return Ok((TypedExprKind::Ternary { cond, then_, else_ }, Type::Unknown));
        }
        let ty = self.held_parts_type((node, node), ty, &[then_, else_], "a conditional")?;
        Ok((TypedExprKind::Ternary { cond, then_, else_ }, ty))
    }

    /// Whether the operator `node` of the type `ty`, of which no more than the
    /// truth is used, may give a value TypeScript has no type of there: it is
    /// typed `never`, holds one that TypeScript rules out by a `!`, or has an
    /// operand that is such an operator. It is an `unknown` then, which takes each
    /// of `operands`, a missing one as `undefined`.
    fn is_truth_of_any(
        &mut self,
        node: Node,
        ty: &Type,
        operands: [(Node, ExprId); 2],
    ) -> Step<bool> {
        if !super::stale_reads::is_tested(self.ast, node) {
            return Ok(false);
        }
        let mut is_any = *ty == Type::Never || self.ruled_out_type(node).is_some();
        for (operand, value) in operands {
            let operand = super::stale_reads::comma_result(self.ast, operand);
            is_any |= super::stale_reads::is_value_operator(self.ast, operand)
                && self.expression_type(value)? == Type::Unknown;
        }
        if is_any {
            let values = operands.map(|(_, value)| value);
            self.missing_facts.tested_parts.extend(values);
        }
        Ok(is_any)
    }

    /// The type of the expression `node`, a conditional or a `??`, that
    /// holds its parts `parts` (the branches, the operands) as they are:
    /// the checker's type of it, `recorded`; or, where that one holds a
    /// generic function type of a part as a plain one (TypeScript's union
    /// of the parts reduces a generic function to a plain one it is a
    /// subtype of, `c ? g : h` and `m ?? h` of a generic `g`, I-247), the
    /// contextual type the parts were each taken at and the value flows
    /// to (`slot_type` of `context`: the expression itself, or a `??=`'s
    /// right operand, whose contextual type is its target's), where it
    /// holds them (the union `typeof g | typeof h`). A defence, `what`
    /// naming the expression: a part is lowered at the contextual type, so
    /// one of them holds it.
    pub(super) fn held_parts_type(
        &mut self,
        (node, context): (Node, Node),
        recorded: Type,
        parts: &[ExprId],
        what: &str,
    ) -> Step<Type> {
        let mut held = Vec::with_capacity(parts.len());
        for part in parts {
            held.push(self.expression_type(*part)?);
        }
        // Only a part whose type holds a generic function type can be held
        // otherwise than the checker's type says.
        let generic =
            |ty: &Type| submilli_front_end::type_size::any_node(ty, &Type::is_generic_function);
        let is_any = held.iter().any(generic);
        // (A generic right operand of `&&=` instantiated at the target's
        // plain type, which TypeScript's type of the operator still holds
        // generic: the parts' own types.)
        let is_one = |ty: &Type| match ty.peel() {
            Type::Union(members) => members.iter().any(Type::is_generic_function),
            ty => ty.is_generic_function(),
        };
        let is_held_otherwise = if is_any {
            is_one(&recorded)
        } else {
            generic(&recorded)
        };
        if is_held_otherwise && !held.iter().any(is_one) {
            return Ok(Type::union(held));
        }
        if !is_any {
            return Ok(recorded);
        }
        let holds = |slot: &Type| {
            held.iter()
                .all(|part| held_generics(part, slot) == HeldGenerics::Converted)
        };
        if holds(&recorded) {
            return Ok(recorded);
        }
        // Only where no reference the checker narrows by the value takes
        // it: a variable, a property or a `??=` target the value is
        // assigned to reads as the checker's reduced type, a plain function
        // type a generic function would run at with no type arguments
        // (INT-050's review, round 4). Fail-safe (D-339): at any other flow,
        // refused (INT-047, which converts such a value).
        let contextual = crate::generic_conversions::slot_type(self.checker, self.ast, context);
        if self.flows_to_declared_slot(node, false)
            && let Some(contextual) = contextual
            && let Ok(Some(slot)) = self.lower_type(contextual)
            && holds(&slot)
        {
            return Ok(slot);
        }
        let construct = format!("{what} of the type `{recorded}`");
        Err(self.refuse(node, &construct))
    }

    /// Whether the value of the expression `node` flows only to a slot no
    /// reference narrows by it, held at that declared slot: an argument of
    /// a call or a `new`, a value returned from a function whose return
    /// type is written (a `return`, an arrow's expression body; an inferred
    /// one is the checker's reduced type), or an element of an array literal
    /// that so flows itself, through parentheses and the branches of a
    /// conditional. Of an array literal (`array`), also the initializer of
    /// a variable of a written type and the value of an `=` a statement
    /// discards: a reference
    /// narrows by an array to the declared member the checker relates it
    /// to, which `literals` holds it at. Anywhere else (an object literal's
    /// property, which keeps the checker's field type; a variable or a
    /// property a function value is assigned to, which reads as the reduced
    /// plain type) it is not (INT-050's review, rounds 4 to 6, D-344).
    pub(super) fn flows_to_declared_slot(&mut self, node: Node, array: bool) -> bool {
        let ast = self.ast;
        let mut at = node;
        let mut array = array;
        loop {
            let parent = at.parent(ast);
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression => at = parent,
                SyntaxKind::ConditionalExpression if parent.condition(ast) != at => at = parent,
                // (The literal is held at its own contextual member.)
                SyntaxKind::ArrayLiteralExpression => {
                    at = parent;
                    array = true;
                }
                // An argument of a callee of one signature: a union's
                // (the call's union signature, which no member's own
                // parameter is) is not (review round 8).
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    return parent.arguments(ast).iter().any(|argument| argument == at)
                        && !self.reaches_union_member_slot(at);
                }
                SyntaxKind::ReturnStatement => {
                    let function = crate::ast::get_containing_function(ast, parent);
                    return function.is_some() && function.type_(ast).is_some();
                }
                // An arrow's expression body, of a written return type.
                SyntaxKind::ArrowFunction => {
                    return parent.body(ast) == at && parent.type_(ast).is_some();
                }
                SyntaxKind::VariableDeclaration => {
                    return array && parent.initializer(ast) == at && parent.type_(ast).is_some();
                }
                // An `=` whose value is discarded: the assignment is itself
                // an expression of its right operand's checker type, which a
                // read of it would take (review round 7).
                SyntaxKind::BinaryExpression => {
                    let mut holder = parent.parent(ast);
                    while holder.kind(ast) == SyntaxKind::ParenthesizedExpression {
                        holder = holder.parent(ast);
                    }
                    // (Of a variable: a property of a union's receiver
                    // takes the union of its members' fields, review round
                    // 8.)
                    return array
                        && parent.right(ast) == at
                        && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                        && holder.kind(ast) == SyntaxKind::ExpressionStatement
                        && skip_parentheses(ast, parent.left(ast)).kind(ast)
                            == SyntaxKind::Identifier;
                }
                _ => return false,
            }
        }
    }

    /// The left operand of `a && b`, `a || b` or `a ?? b`, when the
    /// expression is that operand alone to TypeScript: the pin gives such
    /// an expression its left operand's type, and adds the right one's
    /// only where the left may be truthy (`&&`), falsy (`||`) or nullish
    /// (`??`) (`checkBinaryLikeExpression`, by `hasTypeFacts` of the left
    /// operand's type, asked here of the type the check recorded for it;
    /// in `submilli` mode the checker answers by row
    /// `object-type-truthiness`, so an object type a primitive may be
    /// assigned to may be falsy, D-888, D-893).
    /// The right operand is then no part of the expression's type, and
    /// the contract's nodes hold both operands in the node's type
    /// (`NullishCoalesce`: "`union(strip_null(lhs.ty), rhs.ty)`"), so the
    /// expression is lowered as its left operand, the node there is
    /// with its own span: what the expression evaluates to wherever its
    /// types hold. They surely hold alone of a value the operand itself makes
    /// ([`makes_its_value`]), of a declared class or function, and, for a
    /// `??`, of an `x!`: any other may come from a read narrowed
    /// to a type it no longer has (rows `narrowing-across-calls` and
    /// `path-narrowing-across-calls`, D-1021), in the operand or stored,
    /// passed or returned before it, or from a read that found no value (row
    /// `missing-value`, D-228, D-243). Such an operand keeps its right one,
    /// whatever its type says, and the operator is what JavaScript gives.
    pub(super) fn sole_left_operand(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression {
            return None;
        }
        // (Not a logical assignment, whose left operand is a reference.)
        let may_take_right = match node.operator_token(ast).kind(ast) {
            SyntaxKind::AmpersandAmpersandToken => TypeFacts::TRUTHY,
            SyntaxKind::BarBarToken => TypeFacts::FALSY,
            SyntaxKind::QuestionQuestionToken => TypeFacts::EQ_UNDEFINED_OR_NULL,
            _ => return None,
        };
        let left = node.left(ast);
        let left_ty = self.expression_facts(left).map(|facts| facts.ty)?;
        // A left operand of `never` has no facts, and may hold any value
        // at run time (a `never[]` a `number[]` parameter filled): both
        // operands are kept, as JavaScript evaluates them (D-665).
        if self.checker.ty(left_ty).flags.intersects(TypeFlags::NEVER)
            || self.checker.has_type_facts(left_ty, may_take_right)
        {
            return None;
        }
        let mut value = skip_parentheses(ast, left);
        // (An assignment's value is the one it stores.)
        while value.kind(ast) == SyntaxKind::BinaryExpression
            && value.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        {
            value = skip_parentheses(ast, value.right(ast));
        }
        let certain = match value.kind(ast) {
            // The name of a class or a function, which nothing assigns.
            SyntaxKind::Identifier => {
                let symbol = self.symbol_at(value);
                self.checker.is_class_symbol(symbol)
                    || self
                        .checker
                        .sym(symbol)
                        .flags
                        .intersects(SymbolFlags::FUNCTION)
            }
            // `x!` is checked at run time (row `non-null`).
            SyntaxKind::NonNullExpression => may_take_right == TypeFacts::EQ_UNDEFINED_OR_NULL,
            kind => makes_its_value(kind),
        };
        certain.then_some(left)
    }

    /// Whether the read `node` (in parentheses or not) may find no value:
    /// an element or a property read through an index signature, which
    /// the checker resolved to no property (TypeScript's criterion, where
    /// `noUncheckedIndexedAccess` adds `undefined` to a read,
    /// `getPropertyTypeForIndexType`): an element of an array, a string,
    /// a tuple at a key that names no element, or a key of a `Record`.
    pub(super) fn may_find_no_value(&self, node: Node) -> bool {
        let node = super::expressions::skip_parentheses(self.ast, node);
        matches!(
            node.kind(self.ast),
            SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression
        ) && self
            .expression_facts(node)
            .is_some_and(|facts| facts.symbol.is_none())
    }

    /// `a ?? b`: a `NullishCoalesce`, of the type the checker gave it.
    pub(super) fn lower_nullish_coalesce(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let (left, right) = (node.left(ast), node.right(ast));
        let lhs = self.sibling_unit(left, |lowerer| lowerer.lower_fallback_left(node))?;
        let rhs = self.sibling_unit(right, |lowerer| {
            lowerer.reach(|lowerer| lowerer.lower_expression(right))
        })?;
        let (Some((lhs, _)), Some((rhs, reached))) = (lhs, rhs) else {
            return Err(super::script::Stop::Refused);
        };
        let ty = self.recorded_type(node)?;
        let (rhs, ty) = self.value_operands(node, lhs, rhs, reached, ty, "the operator `??`")?;
        Ok((TypedExprKind::NullishCoalesce { lhs, rhs }, ty))
    }

    /// The right operand `rhs` of the `??`, `||` or `&&` `node` (`construct`)
    /// beside its left one `lhs`, lowered `reached` levels below the operator,
    /// as the operator takes it, with the operator's type, `ty` to TypeScript:
    /// an `unknown` where TypeScript leaves the right one out and no more than
    /// the operator's truth is used, whatever gives it.
    pub(super) fn value_operands(
        &mut self,
        node: Node,
        lhs: ExprId,
        (rhs, rhs_ty): (ExprId, Type),
        reached: u32,
        ty: Type,
        construct: &str,
    ) -> Step<(ExprId, Type)> {
        let (left, right) = (node.left(self.ast), node.right(self.ast));
        self.missing_facts.decided_casts.insert(node);
        // (Of a local each reads: whether that holds a missing read.)
        self.foresee_casts(left);
        self.foresee_casts(right);
        if self.is_left_out(right)
            && super::stale_reads::is_tested(self.ast, node)
            && !self.may_hold_missing_read(left)
        {
            self.missing_facts.tested_parts.extend([lhs, rhs]);
            return Ok((rhs, Type::Unknown));
        }
        if self.is_truth_of_any(node, &ty, [(left, lhs), (right, rhs)])? {
            return Ok((rhs, Type::Unknown));
        }
        let taken = self.left_out_operand(node, (rhs, rhs_ty), reached)?;
        let ty = self.held_parts_type((node, node), ty, &[lhs, taken], construct)?;
        Ok((taken, ty))
    }

    /// The right operand of the `??`, `||` or `&&` `node`, lowered as `rhs`
    /// at the current level, `reached` levels deep. Where TypeScript leaves
    /// it out of the operator's type, by the left one's, it may be of no
    /// type of the operator's (`text ?? 5`, a `string`), and the operator
    /// takes it only where the left operand does not have its type:
    /// - of a read that may find no value, it is held as it is: the
    ///   operator takes it by the value (row `missing-value`,
    ///   `missing_reads`), and an `undefined` it may be as the read's
    ///   missing value ([`Self::missing_operand`], I-1556);
    /// - of any other, whose value came past TypeScript's types, it goes as the
    ///   `never` it is to TypeScript (`ruled_out`'s `value_of_any_type`), and
    ///   so does the operator's value on from it. Of the type `false` or
    ///   `true` it is as it is where it is any boolean: a `!x` typed `false` by
    ///   the narrowing of a stale `x` is a `true`, and `!b.v && other()` is
    ///   what `other()` gives.
    pub(super) fn left_out_operand(
        &mut self,
        node: Node,
        (rhs, rhs_ty): (ExprId, Type),
        reached: u32,
    ) -> Step<ExprId> {
        let (left, right) = (node.left(self.ast), node.right(self.ast));
        if self.is_left_out(right) && rhs_ty.names_undefined() && self.may_hold_missing_read(left) {
            return self.missing_operand(node, (rhs, rhs_ty), reached);
        }
        if !self.is_left_out(right)
            || self.may_hold_missing_read(left)
            || self.is_typed_one_boolean(left) && self.may_give_no_value(right)
        {
            return Ok(rhs);
        }
        if self.recorded_type(node)? == rhs_ty {
            return Ok(rhs);
        }
        self.sink(right, reached, 2)?;
        // (The span of the operator token: the operator and its right operand each
        // have the type TypeScript gives them at their own.)
        self.value_of_any_type(node.operator_token(self.ast), rhs)
    }

    /// The right operand `rhs` of the `??` or `||` `node`, `reached` levels
    /// deep, which may be the `undefined` that TypeScript leaves out of the
    /// operator's type, where the left one may be a read that finds no value:
    /// held as a chain's missing value is (`chains`' `missing_value`), so that
    /// a use decides it as that read's.
    fn missing_operand(
        &mut self,
        node: Node,
        (rhs, rhs_ty): (ExprId, Type),
        reached: u32,
    ) -> Step<ExprId> {
        let (left, right) = (node.left(self.ast), node.right(self.ast));
        let ty = match super::structures::without_undefined(rhs_ty.peel().clone()) {
            Type::Undefined | Type::Void | Type::Never => self.recorded_type(node)?,
            present => present,
        };
        if ty.holds_undefined() {
            return Ok(rhs);
        }
        self.sink(right, reached, 2)?;
        let span = self.span(left)?;
        let name_span = self.span(node.operator_token(self.ast))?;
        self.missing_value(node, (span, name_span), &ty, |_| Ok(rhs))
    }

    /// Whether the expression `value` is an operand TypeScript leaves out of
    /// its operator's type ([`Self::is_left_out`]), or gives a part of the
    /// value of one: through the operators whose value is an operand's, as a
    /// member of an object or an array literal, and as an array such a
    /// literal spreads. (An assertion's type is a slot of its own.) A walk
    /// up the expression.
    pub(super) fn is_part_of_left_out(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let mut value = value;
        loop {
            let mut parent = value.parent(ast);
            while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
                value = parent;
                parent = value.parent(ast);
            }
            if self.is_left_out_by(value, Self::typescript_type) {
                return true;
            }
            let holds = match parent.kind(ast) {
                SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::SpreadElement => true,
                SyntaxKind::PropertyAssignment => parent.initializer(ast) == value,
                SyntaxKind::ConditionalExpression => parent.condition(ast) != value,
                SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                    SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken => true,
                    SyntaxKind::CommaToken => parent.right(ast) == value,
                    _ => false,
                },
                _ => false,
            };
            if !holds {
                return false;
            }
            value = parent;
        }
    }

    /// Whether the expression `value` (in parentheses or not) is the right
    /// operand of a `??`, `||` or `&&` that TypeScript leaves out of the
    /// operator's type, by the left one's, and whose own type the
    /// operator's does not take, as the two are lowered. (A boolean TypeScript
    /// rules out in a `true` or a `false` of the operator's is no other type.)
    pub(super) fn is_left_out(&mut self, value: Node) -> bool {
        self.is_left_out_by(value, Self::lowered_at)
    }

    /// [`Self::is_left_out`] by the types `type_of` gives.
    pub(super) fn is_left_out_by(
        &mut self,
        value: Node,
        type_of: impl Fn(&Self, Node) -> Option<TypeId>,
    ) -> bool {
        let ast = self.ast;
        let (value, operator) = self.holder(value);
        if operator.kind(ast) != SyntaxKind::BinaryExpression
            || operator.right(ast) != value
            || !matches!(
                operator.operator_token(ast).kind(ast),
                SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
            )
        {
            return false;
        }
        let (Some(own), Some(result)) = (
            type_of(self, skip_parentheses(ast, value)),
            type_of(self, operator),
        ) else {
            return false;
        };
        self.checker.begin_query();
        !self.checker.is_type_assignable_to(own, result)
            && !(self.ruled_out_type(value).is_some() && self.is_of_the_other_boolean(own, result))
    }

    /// `x!`: a `NonNullAssert`, which the runtime checks (the operator's
    /// O-42, row `non-null`), of the type the checker gave it.
    pub(super) fn lower_non_null(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let operand = node.expression(self.ast);
        // (Of a class's name, `Day!.from(s)`, which is never nullish: the
        // class's own receiver, `host_statics`.)
        let named = super::classes::skip_parentheses_and_assertions(self.ast, operand);
        if let Some(receiver) = self.host_static_receiver(named) {
            return self.lower_host_constructor(named, receiver);
        }
        let (value, _) = self.lower_expression(operand)?;
        let ty = self.recorded_type(node)?;
        Ok((TypedExprKind::NonNullAssert { value }, ty))
    }

    /// The binary expression `node` as a comparison of `typeof x` with a
    /// string literal by `===` or `!==` (or `==`, `!=`), when it is one.
    pub(super) fn typeof_comparison(&self, node: Node) -> Option<TypeofComparison> {
        let ast = self.ast;
        let negated = match node.operator_token(ast).kind(ast) {
            // (`==` and `!=` compare like `===` and `!==`, row
            // `loose-eq-as-strict`.)
            SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::EqualsEqualsToken => false,
            SyntaxKind::ExclamationEqualsEqualsToken | SyntaxKind::ExclamationEqualsToken => true,
            _ => return None,
        };
        let left = skip_parentheses(ast, node.left(ast));
        let right = skip_parentheses(ast, node.right(ast));
        let is_tag = |node: Node| {
            matches!(
                node.kind(ast),
                SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
            )
        };
        let (typeof_node, tag) = if left.kind(ast) == SyntaxKind::TypeOfExpression && is_tag(right)
        {
            (left, right)
        } else if right.kind(ast) == SyntaxKind::TypeOfExpression && is_tag(left) {
            (right, left)
        } else {
            return None;
        };
        Some(TypeofComparison {
            operand: typeof_node.expression(ast),
            tag,
            negated,
        })
    }

    /// `typeof x === "<tag>"`: a `TypeofTag` of the operand, under a `!`
    /// for `!==`. A tag no value of the runtime has (`"symbol"`) is
    /// `false` after the operand, which JavaScript evaluates either way.
    /// (A string that is no result of `typeof` is the pin's error,
    /// TS2367: a defence.)
    pub(super) fn lower_typeof_comparison(
        &mut self,
        node: Node,
        comparison: TypeofComparison,
    ) -> Step<(TypedExprKind, Type)> {
        let Some(tag) = tag_of(&literal_text(comparison.tag.text(self.ast))) else {
            return Err(self.refuse_kind(node));
        };
        let ty = self.recorded_type(node)?;
        if !comparison.negated {
            return Ok((self.lower_typeof_test(node, comparison.operand, tag)?, ty));
        }
        // The test is a level below its negation.
        self.enter(node)?;
        let test = self.lower_typeof_test(node, comparison.operand, tag);
        let operand = test.and_then(|test| {
            let span = self.span(node)?;
            self.push_expr(test, span, Type::Boolean)
        });
        self.leave();
        Ok((
            TypedExprKind::Unary {
                op: UnOp::Not,
                operand: operand?,
            },
            ty,
        ))
    }

    /// `typeof x` as a value (INT-020): the operand held in a temporary
    /// (`#typeof_<n>`), then a chain of its `typeof` tests, each giving its
    /// tag, and `"object"` for a value none passes (`null` among them):
    /// `Sequence { const #typeof_n = x; } typeof #typeof_n === "undefined"
    /// ? "undefined" : … : "object"`, as upstream's `infer_typeof_value`
    /// builds it, of the checker's type of it (the union of the tags). Its
    /// statement and the chain's first test are a level below it, the
    /// operand two; each test is a level below the one before.
    pub(super) fn lower_typeof_value(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        let ty = self.recorded_type(node)?;
        self.enter(node)?;
        let held =
            self.lower_expression(node.expression(self.ast))
                .and_then(|(value, value_ty)| {
                    let name = self.temporary(TYPEOF_TEMPORARY, span);
                    let stmt = self.push_stmt(
                        TypedStmtKind::Const {
                            name: name.clone(),
                            ty: value_ty.clone(),
                            value,
                            doc: None,
                        },
                        span,
                    )?;
                    Ok((stmt, Temporary { name, ty: value_ty }))
                });
        self.leave();
        let (stmt, temporary) = held?;
        let result = self.typeof_chain(node, span, &temporary, &ty, &TYPEOF_TAGS)?;
        Ok((
            TypedExprKind::Sequence {
                stmts: vec![stmt],
                result,
            },
            ty,
        ))
    }

    /// `x instanceof Object` (`node`), of the prelude's `Object` itself
    /// (INT-071, D-731, I-593): JavaScript tests the value's prototype
    /// chain for `Object.prototype`, which every object and function of
    /// the runtime reaches and no primitive value does. The value held in
    /// a temporary (`#typeof_<n>`), then `typeof #typeof_n === "object" ?
    /// #typeof_n !== null : typeof #typeof_n === "function"`, a
    /// `boolean`. Its statement and the `Ternary` are a level below it,
    /// the value two; each test is a level below the `Ternary`, its read
    /// one more.
    pub(super) fn lower_instance_of_object(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        self.enter(node)?;
        let held = self
            .lower_expression(node.left(self.ast))
            .and_then(|(value, value_ty)| {
                let name = self.temporary(TYPEOF_TEMPORARY, span);
                let stmt = self.push_stmt(
                    TypedStmtKind::Const {
                        name: name.clone(),
                        ty: value_ty.clone(),
                        value,
                        doc: None,
                    },
                    span,
                )?;
                Ok((stmt, Temporary { name, ty: value_ty }))
            });
        let result = held.and_then(|(stmt, temporary)| {
            let cond = self.held_typeof_test(node, span, &temporary, TypeofTagKind::Object)?;
            let then_ = self.below(node, 1, |lowerer| {
                let (lhs, rhs) = lowerer.below(node, 1, |lowerer| {
                    let lhs = lowerer.read_temporary(span, &temporary)?;
                    Ok((
                        lhs,
                        lowerer.push_expr(TypedExprKind::Null, span, Type::Null)?,
                    ))
                })?;
                lowerer.push_expr(
                    TypedExprKind::Binary {
                        op: submilli_front_end::BinOp::NotEq,
                        lhs,
                        rhs,
                    },
                    span,
                    Type::Boolean,
                )
            })?;
            let else_ = self.held_typeof_test(node, span, &temporary, TypeofTagKind::Function)?;
            let result = self.push_expr(
                TypedExprKind::Ternary { cond, then_, else_ },
                span,
                Type::Boolean,
            )?;
            Ok((stmt, result))
        });
        self.leave();
        let (stmt, result) = result?;
        Ok((
            TypedExprKind::Sequence {
                stmts: vec![stmt],
                result,
            },
            Type::Boolean,
        ))
    }

    /// The chain of [`Self::lower_typeof_value`] over `tags`, a level
    /// below the current one, of the type `ty`. The recursion is one call
    /// a tag, of which there are six.
    fn typeof_chain(
        &mut self,
        node: Node,
        span: Span,
        held: &Temporary,
        ty: &Type,
        tags: &[(TypeofTagKind, &str)],
    ) -> Step<ExprId> {
        self.enter(node)?;
        let built = match tags.split_first() {
            None => self.typeof_label(node, span, "object"),
            Some((first, rest)) => self.typeof_branch(node, span, held, ty, *first, rest),
        };
        self.leave();
        built
    }

    /// The `Ternary` of [`Self::typeof_chain`] at the current level: the
    /// test of `tag`, its `label`, and the chain over `rest`.
    fn typeof_branch(
        &mut self,
        node: Node,
        span: Span,
        held: &Temporary,
        ty: &Type,
        (tag, label): (TypeofTagKind, &str),
        rest: &[(TypeofTagKind, &str)],
    ) -> Step<ExprId> {
        let cond = self.held_typeof_test(node, span, held, tag)?;
        let then_ = self.typeof_label(node, span, label)?;
        let else_ = self.typeof_chain(node, span, held, ty, rest)?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            ty.clone(),
        )
    }

    /// `typeof <held> === "<tag>"`, a level below the current one, the
    /// read of the temporary one below it.
    fn held_typeof_test(
        &mut self,
        node: Node,
        span: Span,
        held: &Temporary,
        tag: TypeofTagKind,
    ) -> Step<ExprId> {
        self.enter(node)?;
        let value = self.enter(node).and_then(|()| {
            let read = self.read_temporary(span, held);
            self.leave();
            read
        });
        let test = value.and_then(|value| {
            self.push_expr(TypedExprKind::TypeofTag { value, tag }, span, Type::Boolean)
        });
        self.leave();
        test
    }

    /// The tag `label` of a `typeof` value's chain, a level below the
    /// current one, of its literal type.
    fn typeof_label(&mut self, node: Node, span: Span, label: &str) -> Step<ExprId> {
        self.enter(node)?;
        let pushed = self.push_expr(
            TypedExprKind::String(label.to_string()),
            span,
            Type::StringLiteral(label.to_string()),
        );
        self.leave();
        pushed
    }

    /// The test of the comparison `node` that `operand`'s `typeof` is
    /// `tag`: its operand is a level below it.
    fn lower_typeof_test(&mut self, node: Node, operand: Node, tag: Tag) -> Step<TypedExprKind> {
        let (value, _) = self.lower_expression(operand)?;
        match tag {
            Tag::Kind(tag) => Ok(TypedExprKind::TypeofTag { value, tag }),
            Tag::Symbol => {
                // The comparison's own value, at the operand's level,
                // which the operand's lowering counted.
                let span = self.span(node)?;
                let result = self.push_expr(
                    TypedExprKind::Boolean(false),
                    span,
                    Type::BooleanLiteral(false),
                )?;
                Ok(TypedExprKind::EffectThen {
                    effect: value,
                    result,
                })
            }
        }
    }
}
