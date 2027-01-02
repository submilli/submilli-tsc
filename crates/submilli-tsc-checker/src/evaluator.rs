//! Port of Go package `evaluator` (`internal/evaluator/evaluator.go`).
//! Constant evaluation of enum member initializers and template literal types.

use crate::jsnum::{Number, PseudoBigInt};
use crate::prelude::*;
use std::borrow::Cow;

// PORT: Go `evaluator.Result` is named `EvaluatorResult` here. A type named
// `Result` would be glob-exported through the prelude and shadow
// `std::result::Result` in every port file.
// PORT: Go `Value any` is `Option<LiteralValue>`. `None` is Go `nil`. The
// evaluator produces the same dynamic values as `LiteralType.value` (string,
// jsnum.Number, jsnum.PseudoBigInt, bool), and the checker stores these
// values in literal types, so both share `LiteralValue` from `checker/types/model.rs`.
// Go: evaluator/evaluator.go:11 Result
#[derive(Clone, Default)]
pub struct EvaluatorResult {
    pub value: Option<LiteralValue>,
    pub is_syntactically_string: bool,
    pub resolved_other_files: bool,
    pub has_external_references: bool,
}

// Go: evaluator/evaluator.go:18 NewResult
pub fn new_result(
    value: Option<LiteralValue>,
    is_syntactically_string: bool,
    resolved_other_files: bool,
    has_external_references: bool,
) -> EvaluatorResult {
    EvaluatorResult {
        value,
        is_syntactically_string,
        resolved_other_files,
        has_external_references,
    }
}

// PORT: Go `Evaluator func(expr, location) Result` is a stored closure. The
// only Go caller (the checker) passes `c.evaluateEntity`, so the closure gets
// the checker as its first argument. Call it as
// `let ev = self.evaluate.clone(); ev(self, expr, location)`.
// Go: evaluator/evaluator.go:22 Evaluator
pub type Evaluator = Rc<dyn Fn(&mut Checker, Node, Node) -> EvaluatorResult>;

// Go: evaluator/evaluator.go:24 NewEvaluator
pub fn new_evaluator(
    evaluate_entity: Evaluator,
    outer_expressions_to_skip: OuterExpressionKinds,
) -> Evaluator {
    // PORT: Go builds a self-referencing closure. Here the recursion goes
    // through `evaluate_expression`, which receives the same captured state.
    Rc::new(move |checker: &mut Checker, expr: Node, location: Node| {
        evaluate_expression(
            checker.ast,
            checker,
            &evaluate_entity,
            outer_expressions_to_skip,
            expr,
            location,
        )
    })
}

// PORT: body of the Go `evaluate` closure created in NewEvaluator.
// Go: evaluator/evaluator.go:26 NewEvaluator.evaluate
fn evaluate_expression(
    ast: &Ast,
    checker: &mut Checker,
    evaluate_entity: &Evaluator,
    outer_expressions_to_skip: OuterExpressionKinds,
    expr: Node,
    location: Node,
) -> EvaluatorResult {
    let mut is_syntactically_string = false;
    let mut resolved_other_files = false;
    let mut has_external_references = false;
    // (A constant variable is evaluated again at each use of it, and each text that
    // is made of others may be as long as all of them.)
    if checker.out_of_work() {
        return new_result(None, false, false, false);
    }
    // It's unclear when/whether we should consider skipping other kinds of outer expressions.
    // Type assertions intentionally break evaluation when evaluating literal types, such as:
    //     type T = `one ${"two" as any} three`; // string
    // But it's less clear whether such an assertion should break enum member evaluation:
    //     enum E {
    //       A = "one" as any
    //     }
    // SatisfiesExpressions and non-null assertions seem to have even less reason to break
    // emitting enum members as literals. However, these expressions also break Babel's
    // evaluation (but not esbuild's), and the isolatedModules errors we give depend on
    // our evaluation results, so we're currently being conservative so as to issue errors
    // on code that might break Babel.
    let expr = skip_outer_expressions(
        ast,
        expr,
        outer_expressions_to_skip | OuterExpressionKinds::OEK_PARENTHESES,
    );
    let mut evaluate = |checker: &mut Checker, e: Node, l: Node| {
        evaluate_expression(
            ast,
            checker,
            evaluate_entity,
            outer_expressions_to_skip,
            e,
            l,
        )
    };
    match expr.kind(ast) {
        SyntaxKind::PrefixUnaryExpression => {
            let result = evaluate(checker, expr.operand(ast), location);
            resolved_other_files = result.resolved_other_files;
            has_external_references = result.has_external_references;
            if let Some(LiteralValue::Number(value)) = result.value {
                match expr.operator(ast) {
                    SyntaxKind::PlusToken => {
                        return new_result(
                            Some(LiteralValue::Number(value)),
                            is_syntactically_string,
                            resolved_other_files,
                            has_external_references,
                        );
                    }
                    SyntaxKind::MinusToken => {
                        return new_result(
                            Some(LiteralValue::Number(-value)),
                            is_syntactically_string,
                            resolved_other_files,
                            has_external_references,
                        );
                    }
                    SyntaxKind::TildeToken => {
                        return new_result(
                            Some(LiteralValue::Number(value.bitwise_not())),
                            is_syntactically_string,
                            resolved_other_files,
                            has_external_references,
                        );
                    }
                    _ => {}
                }
            }
        }
        SyntaxKind::BinaryExpression => {
            let mut left = evaluate(checker, expr.left(ast), location);
            let mut right = evaluate(checker, expr.right(ast), location);
            let operator = expr.operator_token(ast).kind(ast);
            is_syntactically_string = (left.is_syntactically_string
                || right.is_syntactically_string)
                && expr.operator_token(ast).kind(ast) == SyntaxKind::PlusToken;
            resolved_other_files = left.resolved_other_files || right.resolved_other_files;
            has_external_references = left.has_external_references || right.has_external_references;
            let (left_num, left_is_num) = match &left.value {
                Some(LiteralValue::Number(n)) => (*n, true),
                _ => (Number::default(), false),
            };
            let (right_num, right_is_num) = match &right.value {
                Some(LiteralValue::Number(n)) => (*n, true),
                _ => (Number::default(), false),
            };
            if left_is_num && right_is_num {
                let value = match operator {
                    SyntaxKind::BarToken => Some(left_num.bitwise_or(right_num)),
                    SyntaxKind::AmpersandToken => Some(left_num.bitwise_and(right_num)),
                    SyntaxKind::GreaterThanGreaterThanToken => {
                        Some(left_num.signed_right_shift(right_num))
                    }
                    SyntaxKind::GreaterThanGreaterThanGreaterThanToken => {
                        Some(left_num.unsigned_right_shift(right_num))
                    }
                    SyntaxKind::LessThanLessThanToken => Some(left_num.left_shift(right_num)),
                    SyntaxKind::CaretToken => Some(left_num.bitwise_xor(right_num)),
                    SyntaxKind::AsteriskToken => Some(left_num * right_num),
                    SyntaxKind::SlashToken => Some(left_num / right_num),
                    SyntaxKind::PlusToken => Some(left_num + right_num),
                    SyntaxKind::MinusToken => Some(left_num - right_num),
                    SyntaxKind::PercentToken => Some(left_num.remainder(right_num)),
                    SyntaxKind::AsteriskAsteriskToken => Some(left_num.exponentiate(right_num)),
                    _ => None,
                };
                if let Some(value) = value {
                    return new_result(
                        Some(LiteralValue::Number(value)),
                        is_syntactically_string,
                        resolved_other_files,
                        has_external_references,
                    );
                }
            }
            checker.free_value(left.value.as_ref());
            checker.free_value(right.value.as_ref());
            let (mut left_str, left_is_str) = match left.value.take() {
                Some(LiteralValue::String(s)) => (s, true),
                _ => (String::new(), false),
            };
            let (mut right_str, right_is_str) = match right.value.take() {
                Some(LiteralValue::String(s)) => (s, true),
                _ => (String::new(), false),
            };
            if (left_is_str || left_is_num)
                && (right_is_str || right_is_num)
                && operator == SyntaxKind::PlusToken
            {
                if left_is_num {
                    left_str = left_num.to_string();
                }
                if right_is_num {
                    right_str = right_num.to_string();
                }
                // (The operands are held until the joined text is made.)
                let length = left_str.len().saturating_add(right_str.len());
                checker.spend_memory(length.saturating_mul(2));
                if checker.out_of_work() {
                    return new_result(None, is_syntactically_string, false, false);
                }
                checker.free_memory(length);
                // PORT: Go joins the bytes; `value_form_owned` gives the port
                // form of the joined Go string (see
                // `scanner_util::UNIT_MARKER`).
                // (Of the joined length: the value is kept.)
                let mut joined = String::with_capacity(length);
                joined.push_str(&left_str);
                joined.push_str(&right_str);
                return new_result(
                    Some(LiteralValue::String(value_form_owned(joined))),
                    is_syntactically_string,
                    resolved_other_files,
                    has_external_references,
                );
            }
        }
        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
            let text = expr.text(ast);
            checker.spend_memory(text.len());
            return new_result(
                Some(LiteralValue::String(text.to_string())),
                true, /*isSyntacticallyString*/
                false,
                false,
            );
        }
        SyntaxKind::TemplateExpression => {
            return evaluate_template_expression(ast, checker, expr, location, &mut evaluate);
        }
        SyntaxKind::NumericLiteral => {
            return new_result(
                Some(LiteralValue::Number(crate::jsnum::from_string(
                    expr.text(ast),
                ))),
                false,
                false,
                false,
            );
        }
        SyntaxKind::Identifier => {
            return (evaluate_entity.as_ref())(checker, expr, location);
        }
        SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression => {
            if is_entity_name_expression(ast, expr.expression(ast)) {
                return (evaluate_entity.as_ref())(checker, expr, location);
            }
        }
        _ => {}
    }
    new_result(
        None,
        is_syntactically_string,
        resolved_other_files,
        has_external_references,
    )
}

// Go: evaluator/evaluator.go:124 evaluateTemplateExpression
fn evaluate_template_expression(
    ast: &Ast,
    checker: &mut Checker,
    expr: Node,
    location: Node,
    evaluate: &mut dyn FnMut(&mut Checker, Node, Node) -> EvaluatorResult,
) -> EvaluatorResult {
    let mut sb = String::new();
    let head = expr.head(ast).text(ast);
    checker.spend_memory(head.len());
    sb.push_str(head);
    let mut resolved_other_files = false;
    let mut has_external_references = false;
    for span in expr.template_spans(ast).nodes(ast).iter() {
        let span_result = evaluate(checker, span.expression(ast), location);
        let Some(value) = &span_result.value else {
            return new_result(None, true, /*isSyntacticallyString*/ false, false);
        };
        let literal = span.literal(ast).text(ast);
        let text = match value {
            LiteralValue::String(text) => Cow::Borrowed(text.as_str()),
            _ => Cow::Owned(any_to_string(value)),
        };
        checker.spend_memory(text.len().saturating_add(literal.len()));
        if checker.out_of_work() {
            return new_result(None, true, /*isSyntacticallyString*/ false, false);
        }
        sb.push_str(&text);
        sb.push_str(literal);
        checker.free_value(Some(value));
        resolved_other_files = resolved_other_files || span_result.resolved_other_files;
        has_external_references = has_external_references || span_result.has_external_references;
    }
    sb.shrink_to_fit();
    // PORT: see the `+` case in `evaluate`.
    new_result(
        Some(LiteralValue::String(value_form_owned(sb))),
        true,
        resolved_other_files,
        has_external_references,
    )
}

// PORT: Go takes `any`; a nil value panics in Go ("Unhandled case"). Callers
// with an `Option<LiteralValue>` unwrap first, which panics the same way.
// Go: evaluator/evaluator.go:142 AnyToString
pub fn any_to_string(v: &LiteralValue) -> String {
    match v {
        LiteralValue::String(v) => v.clone(),
        LiteralValue::Number(v) => v.to_string(),
        LiteralValue::Bool(v) => if *v { "true" } else { "false" }.to_string(),
        LiteralValue::PseudoBigInt(v) => v.to_string(),
    }
}

// Go: evaluator/evaluator.go:156 IsTruthy
pub fn is_truthy(v: &LiteralValue) -> bool {
    match v {
        LiteralValue::String(v) => !v.is_empty(),
        LiteralValue::Number(v) => v.0 != 0.0 && !v.is_nan(),
        LiteralValue::Bool(v) => *v,
        LiteralValue::PseudoBigInt(v) => *v != PseudoBigInt::default(),
    }
}
