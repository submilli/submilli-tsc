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
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind, TypeFacts};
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
        let cond = super::statements::sibling(self.lower_expression(node.condition(ast)))?;
        let then_ = super::statements::sibling(self.lower_expression(node.when_true(ast)))?;
        let else_ = super::statements::sibling(self.lower_expression(node.when_false(ast)))?;
        let (Some((cond, _)), Some((then_, _)), Some((else_, _))) = (cond, then_, else_) else {
            return Err(super::script::Stop::Refused);
        };
        let ty = self.recorded_type(node)?;
        Ok((TypedExprKind::Ternary { cond, then_, else_ }, ty))
    }

    /// The left operand of `a && b`, `a || b` or `a ?? b`, when the
    /// expression is that operand alone to TypeScript: the pin gives such
    /// an expression its left operand's type, and adds the right one's
    /// only where the left may be truthy (`&&`), falsy (`||`) or nullish
    /// (`??`) (`checkBinaryLikeExpression`, by `hasTypeFacts` of the left
    /// operand's type, asked here of the type the check recorded for it).
    /// The right operand is then no part of the expression's type, and
    /// the contract's nodes hold both operands in the node's type
    /// (`NullishCoalesce`: "`union(strip_null(lhs.ty), rhs.ty)`"), so the
    /// expression is lowered as its left operand, the node there is
    /// with its own span: what the expression evaluates to wherever its
    /// types hold. A `??` or `||` whose left operand is a read that may
    /// find no value keeps its right operand whatever the read's type says
    /// (row `missing-value`, D-228, D-243; [`Self::may_find_no_value`]).
    pub(super) fn sole_left_operand(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression {
            return None;
        }
        // A logical assignment is typed as its operator (INT-020), and
        // writes nothing where its right operand is not taken.
        let may_take_right = match node.operator_token(ast).kind(ast) {
            SyntaxKind::AmpersandAmpersandToken | SyntaxKind::AmpersandAmpersandEqualsToken => {
                TypeFacts::TRUTHY
            }
            SyntaxKind::BarBarToken | SyntaxKind::BarBarEqualsToken => TypeFacts::FALSY,
            SyntaxKind::QuestionQuestionToken | SyntaxKind::QuestionQuestionEqualsToken => {
                TypeFacts::EQ_UNDEFINED_OR_NULL
            }
            _ => return None,
        };
        let left = node.left(ast);
        // A missing value is nullish and falsy: a `??` or `||` takes its
        // right operand then (row `missing-value`).
        if (may_take_right == TypeFacts::EQ_UNDEFINED_OR_NULL || may_take_right == TypeFacts::FALSY)
            && self.may_find_no_value(left)
        {
            return None;
        }
        let left_ty = self
            .checker
            .typed_facts()
            .expression(left)
            .map(|facts| facts.ty)?;
        (!self.checker.has_type_facts(left_ty, may_take_right)).then_some(left)
    }

    /// Whether the read `node` (in parentheses or not) may find no value:
    /// an element or a property read through an index signature, which
    /// the checker resolved to no property (TypeScript's criterion, where
    /// `noUncheckedIndexedAccess` adds `undefined` to a read,
    /// `getPropertyTypeForIndexType`): an element of an array, a string,
    /// a tuple at a key that names no element, or a key of a `Record`.
    fn may_find_no_value(&self, node: Node) -> bool {
        let node = super::expressions::skip_parentheses(self.ast, node);
        matches!(
            node.kind(self.ast),
            SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression
        ) && self
            .checker
            .typed_facts()
            .expression(node)
            .is_some_and(|facts| facts.symbol.is_none())
    }

    /// `a ?? b`: a `NullishCoalesce`, of the type the checker gave it.
    pub(super) fn lower_nullish_coalesce(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let lhs = super::statements::sibling(self.lower_expression(node.left(ast)))?;
        let rhs = super::statements::sibling(self.lower_expression(node.right(ast)))?;
        let (Some((lhs, _)), Some((rhs, _))) = (lhs, rhs) else {
            return Err(super::script::Stop::Refused);
        };
        let ty = self.recorded_type(node)?;
        Ok((TypedExprKind::NullishCoalesce { lhs, rhs }, ty))
    }

    /// `x!`: a `NonNullAssert`, which the runtime checks (the operator's
    /// O-42, row `non-null`), of the type the checker gave it.
    pub(super) fn lower_non_null(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let (value, _) = self.lower_expression(node.expression(self.ast))?;
        let ty = self.recorded_type(node)?;
        Ok((TypedExprKind::NonNullAssert { value }, ty))
    }

    /// The binary expression `node` as a comparison of `typeof x` with a
    /// string literal by `===` or `!==`, when it is one.
    pub(super) fn typeof_comparison(&self, node: Node) -> Option<TypeofComparison> {
        let ast = self.ast;
        let negated = match node.operator_token(ast).kind(ast) {
            SyntaxKind::EqualsEqualsEqualsToken => false,
            SyntaxKind::ExclamationEqualsEqualsToken => true,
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
