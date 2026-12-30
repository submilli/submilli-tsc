//! The rules of operators after the check (D-231; PRF-003, D-887), which
//! only add their errors in `submilli` mode, each with its repair:
//!
//! - **`==` against a nullish value** (row `eq-null`, the operator's O-11;
//!   STC0066): `==` and `!=` compare like `===` and `!==` in this language
//!   (row `loose-eq-as-strict`), so an `==` with an operand whose type is
//!   all `null` and `undefined` (`x == null`, `x != undefined`, a value of
//!   type `null`) does not also match the other nullish value, as
//!   TypeScript's `==` does (the operand is the checker's `nullish_values`,
//!   shared with `checker::profile::hook_loose_eq_as_strict`: a type all of
//!   whose members are nullish by their flags);
//! - **a relational comparison of two kinds** (row `relational-same-type`,
//!   O-13; STC0067): `<`, `>`, `<=` and `>=` compare two numbers, two
//!   bigints or two strings: both operands assignable to `number`, both to
//!   `bigint` or both to `string` (TypeScript's relation, which reads a
//!   literal, an enum and a type parameter by their values). TypeScript
//!   takes a `number` with a `bigint`, and any two types it compares (two
//!   booleans, two objects, `string | number`), which JavaScript converts;
//! - **unary `-` or `+` of another kind** (row `unary-numeric`, O-14;
//!   STC0068): unary `-` takes a value assignable to `number | bigint`,
//!   unary `+` one assignable to `number | string` (the runtime's rule:
//!   `+s` is the explicit conversion of a string). TypeScript takes any
//!   value but a symbol (and, for `+`, one that may be a bigint, TS2736);
//!   `~` stays
//!   TypeScript's, as the runtime takes any value there too;
//! - **an update that writes what the target cannot hold** (rows
//!   `update-write-soundness`, O-09, of a target whose declared type holds a
//!   literal type, D10's literal-typed storage, and `generic-update-write`,
//!   O-188, of every other: a type parameter's, an indexed access's, a branded
//!   number's, a template literal's and a `never`; STC0069): `++`, `--` and the
//!   compound assignment of an arithmetic or bitwise operator or of `+` whose
//!   result (the checker's type of the expression) is not assignable to the
//!   target's declared type. TypeScript checks no update's result, and a
//!   compound assignment's of a name against the base type of its narrowed
//!   type: `let x: 1 | 2 = 1; x++` and `x += 1` type check, and `x` holds
//!   `2`, then `3`;
//! - **an operator TypeScript types without a kind its operand may have**
//!   (rows `generic-update-kind`, O-144, STC0070, and
//!   `generic-arithmetic-kind`, O-175, STC0071): an update, a unary `-` or
//!   `~`, an arithmetic or bitwise operator other than `+`, or its compound
//!   assignment, whose result TypeScript types `number` while an operand
//!   may hold a bigint by its base constraint, or `bigint` while it may
//!   hold a number (`getUnaryResultType` and `checkBinaryLikeExpression`
//!   ask `maybeTypeOfKind` of a type parameter itself, which holds no
//!   kind): `++x` of a `T extends number | bigint` is a `number` to
//!   TypeScript and a bigint for `f(1n)` in JavaScript.
//!
//! Each error is at the operator's expression. An expression has one
//! finding, the most specific: STC0068 over STC0071 (a unary operator),
//! and STC0070 or STC0071 over STC0069 (an update or a compound
//! assignment). The lowering's refusals of the generic rows' operators
//! (`refuse_generic_arithmetic`, `refuse_step_of`) are covered by these
//! errors, which lie at the refused expression.
//!
//! What they do not own: an operand the checker types `any` or with its
//! error type (row `any-ban`'s, or another error's); an expression the pin
//! reports an error within (an operand of no number type, TS2362; an
//! update of a `const`, TS2588), whose error is the root; a file the
//! checker does not check; `==` and `!=` that are no `eq-null` comparison,
//! which the lowering writes as `===` and `!==` (row `loose-eq-as-strict`).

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

use std::collections::BTreeMap;

use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, skip_outer_expressions, skip_parentheses};
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{
    Checker, Node, OuterExpressionKinds, SymbolFlags, SyntaxKind, TypeFlags, TypeId,
};
use crate::program::{CheckerPool, Program};
use crate::scanner_util::{get_text_of_node, get_token_pos_of_node};
use crate::sources::{Files, text_of};
use crate::span_sets::Inners;

/// The longest operand text a repair quotes; a longer one is `x`.
const MAX_QUOTED: usize = 40;

/// The longest operand, with its leading trivia, whose text is read for a
/// repair: a longer one is not copied (each finding's copy is bounded).
const MAX_SCANNED: i32 = 256;

/// The errors of the rows over the caller's sources, in the caller's
/// order and by position in each; none where the pin reports an error
/// (`pin_errors`) within the operator's expression.
///
/// # Errors
///
/// An internal failure when a finding's range is outside its file.
pub(crate) fn check(
    program: &Program,
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    pin_errors: &Inners,
) -> Result<Vec<Diagnostic>, CompilerFailure> {
    let ast = program.ast();
    let checker = pool.checker();
    // (Once for the rule: each question below is a relation or a kind of
    // the checker's, of types the check made.)
    checker.begin_query();
    let mut diagnostics = Vec::new();
    for root in files.roots() {
        // A file the checker does not check has no type to ask (a
        // `// @ts-nocheck` file is checked in `submilli` mode, row
        // `suppression-directives`).
        if crate::program::skip_type_checking(program, root, false) {
            continue;
        }
        let mut found: Vec<(i32, i32, Finding)> = Vec::new();
        // The token start of each finding's node by its full start: nodes
        // of one start (a left-nested chain) share their leading trivia,
        // scanned once.
        let mut starts: BTreeMap<i32, i32> = BTreeMap::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            let Some(finding) = finding(ast, checker, node) else {
                continue;
            };
            let start = *starts
                .entry(node.pos(ast))
                .or_insert_with(|| get_token_pos_of_node(ast, node, root, false));
            let end = node.end(ast);
            if pin_errors.any_within(files.span(root, start, end)?) {
                continue;
            }
            found.push((start, end, finding));
        }
        found.sort_unstable_by_key(|(start, end, _)| (*start, *end));
        for (start, end, finding) in found {
            let mut diagnostic =
                Diagnostic::stc(finding.code, files.span(root, start, end)?, finding.message)
                    .with_note(finding.repair);
            if let Some(row) = finding.row {
                diagnostic = diagnostic.with_rule(row);
            }
            diagnostics.push(diagnostic);
        }
    }
    Ok(diagnostics)
}

/// A finding: its code, its row where several share the code, its message and
/// its repair.
struct Finding {
    code: Stc,
    row: Option<&'static str>,
    message: String,
    repair: String,
}

/// The finding of the operator expression `node`, if any.
fn finding(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<Finding> {
    match node.kind(ast) {
        SyntaxKind::BinaryExpression => binary(ast, checker, node),
        SyntaxKind::PrefixUnaryExpression => match node.operator(ast) {
            SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken => update(ast, checker, node),
            operator @ (SyntaxKind::MinusToken | SyntaxKind::PlusToken) => {
                unary_operand(ast, checker, node, operator)
                    .or_else(|| unary_kind(ast, checker, node, operator))
            }
            operator @ SyntaxKind::TildeToken => unary_kind(ast, checker, node, operator),
            _ => None,
        },
        SyntaxKind::PostfixUnaryExpression => update(ast, checker, node),
        _ => None,
    }
}

/// The finding of the binary expression `node`.
fn binary(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<Finding> {
    let operator = node.operator_token(ast).kind(ast);
    match operator {
        SyntaxKind::EqualsEqualsToken | SyntaxKind::ExclamationEqualsToken => {
            eq_null(ast, checker, node, operator)
        }
        SyntaxKind::LessThanToken
        | SyntaxKind::GreaterThanToken
        | SyntaxKind::LessThanEqualsToken
        | SyntaxKind::GreaterThanEqualsToken => relational(ast, checker, node, operator),
        _ if is_arithmetic(operator) => binary_kind(ast, checker, node, operator),
        _ if is_arithmetic_assignment(operator) => binary_kind(ast, checker, node, operator)
            .or_else(|| write(ast, checker, node, operator)),
        SyntaxKind::PlusEqualsToken => write(ast, checker, node, operator),
        _ => None,
    }
}

/// An arithmetic or bitwise operator other than `+`, whose result
/// TypeScript types by the operands' kinds (`checkBinaryLikeExpression`).
fn is_arithmetic(operator: SyntaxKind) -> bool {
    matches!(
        operator,
        SyntaxKind::MinusToken
            | SyntaxKind::AsteriskToken
            | SyntaxKind::SlashToken
            | SyntaxKind::PercentToken
            | SyntaxKind::AsteriskAsteriskToken
            | SyntaxKind::AmpersandToken
            | SyntaxKind::BarToken
            | SyntaxKind::CaretToken
            | SyntaxKind::LessThanLessThanToken
            | SyntaxKind::GreaterThanGreaterThanToken
            | SyntaxKind::GreaterThanGreaterThanGreaterThanToken
    )
}

/// The compound assignment of an operator [`is_arithmetic`] takes.
fn is_arithmetic_assignment(operator: SyntaxKind) -> bool {
    matches!(
        operator,
        SyntaxKind::MinusEqualsToken
            | SyntaxKind::AsteriskEqualsToken
            | SyntaxKind::SlashEqualsToken
            | SyntaxKind::PercentEqualsToken
            | SyntaxKind::AsteriskAsteriskEqualsToken
            | SyntaxKind::AmpersandEqualsToken
            | SyntaxKind::BarEqualsToken
            | SyntaxKind::CaretEqualsToken
            | SyntaxKind::LessThanLessThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken
    )
}

/// The type the checker recorded for the expression `node` (through its
/// parentheses), unless it is none or holds `any` (an `any` or the error
/// type, whose root is another diagnostic).
fn typed(ast: &Ast, checker: &Checker<'_>, node: Node) -> Option<TypeId> {
    let ty = checker
        .typed_facts()
        .expression(skip_parentheses(ast, node))?
        .ty;
    (!ty.is_nil() && !checker.ty(ty).flags.intersects(TypeFlags::ANY)).then_some(ty)
}

/// The type of `ty` printed, for a message.
fn printed(checker: &mut Checker<'_>, ty: TypeId) -> String {
    checker.type_to_string(ty)
}

/// The text of the operand `node`, for a repair: as written where it is
/// short and of one line, else `x`.
fn quoted(ast: &Ast, node: Node) -> String {
    let scanned = node
        .end(ast)
        .checked_sub(node.pos(ast))
        .is_some_and(|length| length <= MAX_SCANNED);
    if scanned {
        let text = text_of(&get_text_of_node(ast, node));
        if text.len() <= MAX_QUOTED && !text.contains(['\n', '\r']) {
            return text;
        }
    }
    "x".to_string()
}

/// Which nullish values a type is all of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Nullish {
    Null,
    Undefined,
    Both,
}

impl Nullish {
    /// The nullish values `ty` is all of (a union's members each `null` or
    /// `undefined`), if it is: the checker's criterion, which its
    /// narrowing hook shares (`Checker::nullish_values`).
    fn of(checker: &Checker<'_>, ty: TypeId) -> Option<Self> {
        let values = checker.nullish_values(ty)?;
        match (values.null, values.undefined) {
            (true, true) => Some(Nullish::Both),
            (true, false) => Some(Nullish::Null),
            (false, true) => Some(Nullish::Undefined),
            (false, false) => None,
        }
    }

    const fn text(self) -> &'static str {
        match self {
            Nullish::Null => "null",
            Nullish::Undefined => "undefined",
            Nullish::Both => "null | undefined",
        }
    }
}

/// Row `eq-null`: `node`, an `==` or `!=` (`operator`), with an operand
/// all nullish.
fn eq_null(ast: &Ast, checker: &Checker<'_>, node: Node, operator: SyntaxKind) -> Option<Finding> {
    let (left, right) = (node.left(ast), node.right(ast));
    let left_nullish = Nullish::of(checker, typed(ast, checker, left)?);
    let right_nullish = Nullish::of(checker, typed(ast, checker, right)?);
    // The nullish operand, and the other, which a repair tests (the left
    // one where both are nullish, but the one a program did not write as
    // `null` or `undefined`).
    let (nullish, other) = match (left_nullish, right_nullish) {
        (Some(nullish), Some(_))
            if is_written_nullish(ast, left) && !is_written_nullish(ast, right) =>
        {
            (nullish, right)
        }
        (_, Some(nullish)) => (nullish, left),
        (Some(nullish), None) => (nullish, right),
        (None, None) => return None,
    };
    let negated = operator == SyntaxKind::ExclamationEqualsToken;
    let (written, strict) = if negated {
        ("!=", "!==")
    } else {
        ("==", "===")
    };
    let message = match nullish {
        Nullish::Both => format!(
            "'{written}' against a value of type 'null | undefined' compares like '{strict}' in this language profile, so 'null' and 'undefined' do not match each other."
        ),
        Nullish::Null | Nullish::Undefined => {
            let other_value = if nullish == Nullish::Null {
                "undefined"
            } else {
                "null"
            };
            format!(
                "'{written}' against '{}' compares like '{strict}' in this language profile, so it does not also match '{other_value}'.",
                nullish.text()
            )
        }
    };
    // An operand that is no reference (a call, an assignment) would run
    // twice in the two tests: the repair binds it to a `const` first.
    let (x, bind) = if is_reference(ast, other) {
        (quoted(ast, other), "")
    } else {
        (
            "v".to_string(),
            "bind the operand to a `const v` first, then ",
        )
    };
    let repair = if negated {
        format!(
            "{bind}test for neither value with `({x} !== null && {x} !== undefined)`, or for one with `{x} !== null` or `{x} !== undefined`"
        )
    } else {
        format!(
            "{bind}test for either value with `({x} === null || {x} === undefined)`, or for one with `{x} === null` or `{x} === undefined`"
        )
    };
    Some(Finding {
        code: Stc::LooseNullishEquality,
        row: None,
        message,
        repair,
    })
}

/// Whether `node` (through its parentheses) writes `null`, `undefined` or a
/// `void`.
fn is_written_nullish(ast: &Ast, node: Node) -> bool {
    let node = crate::ast::skip_parentheses(ast, node);
    match node.kind(ast) {
        SyntaxKind::NullKeyword | SyntaxKind::VoidExpression => true,
        SyntaxKind::Identifier => node.text(ast) == "undefined",
        _ => false,
    }
}

/// Whether `node` (through its parentheses) reads again without running
/// code of the program's: a literal (`null`, a number, a string), a name,
/// `this`, or a property or a literal-keyed element of one (a getter
/// aside, which the repair cannot see).
fn is_reference(ast: &Ast, node: Node) -> bool {
    let mut node = skip_parentheses(ast, node);
    loop {
        match node.kind(ast) {
            SyntaxKind::Identifier
            | SyntaxKind::ThisKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral => return true,
            SyntaxKind::PropertyAccessExpression => {
                node = skip_parentheses(ast, node.expression(ast));
            }
            SyntaxKind::ElementAccessExpression
                if matches!(
                    node.argument_expression(ast).kind(ast),
                    SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
                ) =>
            {
                node = skip_parentheses(ast, node.expression(ast));
            }
            _ => return false,
        }
    }
}

/// Which of the three kinds a relational comparison takes a type is
/// assignable to.
#[derive(Clone, Copy)]
struct Comparable {
    number: bool,
    bigint: bool,
    string: bool,
}

impl Comparable {
    fn of(checker: &mut Checker<'_>, ty: TypeId) -> Self {
        let (number, bigint, string) = (
            checker.number_type,
            checker.bigint_type,
            checker.string_type,
        );
        Comparable {
            number: checker.is_type_assignable_to(ty, number),
            bigint: checker.is_type_assignable_to(ty, bigint),
            string: checker.is_type_assignable_to(ty, string),
        }
    }

    /// Whether `self` and `other` share a kind.
    const fn shares(self, other: Self) -> bool {
        (self.number && other.number)
            || (self.bigint && other.bigint)
            || (self.string && other.string)
    }
}

/// Row `relational-same-type`: `node`, a relational comparison
/// (`operator`), of operands of no one kind.
fn relational(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    operator: SyntaxKind,
) -> Option<Finding> {
    let left = typed(ast, checker, node.left(ast))?;
    let right = typed(ast, checker, node.right(ast))?;
    if Comparable::of(checker, left).shares(Comparable::of(checker, right)) {
        return None;
    }
    let symbol = token_text(operator);
    Some(Finding {
        code: Stc::RelationalKinds,
        row: None,
        message: format!(
            "'{symbol}' compares two numbers, two bigints or two strings in this language profile, not '{}' and '{}'.",
            printed(checker, left),
            printed(checker, right)
        ),
        repair: "convert an operand to the other's kind first (`Number(x)`, `BigInt(n)`, `String(x)`), or compare a number or a string that each value holds".to_string(),
    })
}

/// Row `unary-numeric`: `node`, a unary `-` or `+` (`operator`), of an
/// operand of another kind.
fn unary_operand(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    operator: SyntaxKind,
) -> Option<Finding> {
    let operand = typed(ast, checker, node.operand(ast))?;
    let negation = operator == SyntaxKind::MinusToken;
    let target = if negation {
        checker.number_or_big_int_type
    } else {
        let (number, string) = (checker.number_type, checker.string_type);
        checker.get_union_type(&[number, string])
    };
    if checker.is_type_assignable_to(operand, target) {
        return None;
    }
    // `Number(value)` takes a string, a number, a bigint, a boolean or
    // `undefined` (the prelude's); of another value (an object, an array)
    // the repair reads a number from it.
    let (string, number, bigint, boolean, undefined) = (
        checker.string_type,
        checker.number_type,
        checker.bigint_type,
        checker.boolean_type,
        checker.undefined_type,
    );
    let takes = checker.get_union_type(&[string, number, bigint, boolean, undefined]);
    let convertible = checker.is_type_assignable_to(operand, takes);
    let ty = printed(checker, operand);
    let x = quoted(ast, node.operand(ast));
    let message = if negation {
        format!("Unary '-' takes a number or a bigint in this language profile, not '{ty}'.")
    } else {
        format!("Unary '+' takes a number or a string in this language profile, not '{ty}'.")
    };
    // (A test leaves `void` in a type, row `void-member-narrowing`.)
    let holds_void = checker.ty(operand).flags.intersects(TypeFlags::UNION)
        && checker.maybe_type_of_kind(operand, TypeFlags::VOID);
    let repair = match (convertible, negation) {
        _ if holds_void => "declare the function's result with `undefined` in place of `void`: a value typed `void` may be any value, and no test takes `void` out of a type (row `void-member-narrowing`)".to_string(),
        (true, true) => format!("convert the value to a number first: `-Number({x})`"),
        (true, false) => format!("convert the value with `Number({x})`"),
        (false, true) => {
            "read the number the value holds (a field, a `length`), and apply `-` to that"
                .to_string()
        }
        (false, false) => {
            "read the number the value holds (a field, a `length`), and apply `+` to that"
                .to_string()
        }
    };
    Some(Finding {
        code: Stc::UnaryKind,
        row: None,
        message,
        repair,
    })
}

/// The kinds of number a type holds.
#[derive(Clone, Copy, Default)]
struct Kinds {
    number: bool,
    bigint: bool,
}

impl Kinds {
    /// The kinds a value of `ty` may hold, by its base constraint where it
    /// is generic (`maybeTypeOfKindConsideringBaseConstraint`).
    fn possible(checker: &mut Checker<'_>, ty: TypeId) -> Self {
        Kinds {
            number: checker
                .maybe_type_of_kind_considering_base_constraint(ty, TypeFlags::NUMBER_LIKE),
            bigint: checker
                .maybe_type_of_kind_considering_base_constraint(ty, TypeFlags::BIG_INT_LIKE),
        }
    }

    /// The kinds TypeScript's type `ty` of a result states.
    fn stated(checker: &Checker<'_>, ty: TypeId) -> Self {
        Kinds {
            number: checker.maybe_type_of_kind(ty, TypeFlags::NUMBER_LIKE),
            bigint: checker.maybe_type_of_kind(ty, TypeFlags::BIG_INT_LIKE),
        }
    }

    const fn or(self, other: Self) -> Self {
        Kinds {
            number: self.number || other.number,
            bigint: self.bigint || other.bigint,
        }
    }

    /// The kind of `self` that `stated` leaves out, if any.
    const fn left_out(self, stated: Self) -> Option<&'static str> {
        if self.bigint && !stated.bigint {
            Some("bigint")
        } else if self.number && !stated.number {
            Some("number")
        } else {
            None
        }
    }
}

/// The repair of an operator whose operand may hold a kind TypeScript's
/// type leaves out.
const READ_AT_THE_PRIMITIVE: &str = "read the value at its primitive type first (`const v: number | bigint = x`, or `const v: bigint = x` of a bound of bigints), then test `typeof v === \"bigint\"`, which narrows `v` where it does not narrow a type parameter's value, and apply the operator to `v`";

/// Rows `generic-update-kind` (an update) and `generic-arithmetic-kind`:
/// the finding of the operator `node` (`operator`) of the operand types
/// `operands`, whose result TypeScript types without a kind they may hold.
fn kind_finding(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    operator: SyntaxKind,
    operands: &[TypeId],
) -> Option<Finding> {
    let result = typed(ast, checker, node)?;
    // A result of `never` is of no value (an operand the flow walk could
    // not type, the pin's silent `never`): no kind is left out of it.
    if checker.ty(result).flags.intersects(TypeFlags::NEVER) {
        return None;
    }
    let possible = operands.iter().fold(Kinds::default(), |kinds, &operand| {
        kinds.or(Kinds::possible(checker, operand))
    });
    let kind = possible.left_out(Kinds::stated(checker, result))?;
    let update = matches!(
        operator,
        SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
    );
    let operand_types = operands
        .iter()
        .map(|&operand| format!("'{}'", printed(checker, operand)))
        .collect::<Vec<_>>()
        .join(" and ");
    Some(Finding {
        code: if update {
            Stc::GenericUpdateKind
        } else {
            Stc::GenericArithmeticKind
        },
        row: None,
        message: format!(
            "TypeScript types '{}' of {operand_types} as '{}', though a value may be a {kind}; this is excluded from this language profile.",
            token_text(operator),
            printed(checker, result)
        ),
        repair: READ_AT_THE_PRIMITIVE.to_string(),
    })
}

/// Row `generic-arithmetic-kind` of a unary `-`, `+` or `~` (`operator`).
/// (`+` is always a number to TypeScript, and a bigint is TS2736 or
/// [`unary_operand`]'s: it is no case.)
fn unary_kind(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    operator: SyntaxKind,
) -> Option<Finding> {
    if operator == SyntaxKind::PlusToken {
        return None;
    }
    let operand = typed(ast, checker, node.operand(ast))?;
    kind_finding(ast, checker, node, operator, &[operand])
}

/// Row `generic-arithmetic-kind` of a binary arithmetic or bitwise
/// operator, or its compound assignment.
fn binary_kind(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    operator: SyntaxKind,
) -> Option<Finding> {
    let left = typed(ast, checker, node.left(ast))?;
    let right = typed(ast, checker, node.right(ast))?;
    kind_finding(ast, checker, node, operator, &[left, right])
}

/// An update `++` or `--` (a postfix expression's operator is always one
/// of them, a prefix one's is by [`finding`]): row `generic-update-kind`,
/// then rows `update-write-soundness` and `generic-update-write`.
fn update(ast: &Ast, checker: &mut Checker<'_>, node: Node) -> Option<Finding> {
    let operator = node.operator(ast);
    let operand = typed(ast, checker, node.operand(ast))?;
    kind_finding(ast, checker, node, operator, &[operand])
        .or_else(|| write(ast, checker, node, operator))
}

/// Rows `update-write-soundness` (a target whose declared type holds a literal
/// type, D10, or an enum, O-31) and `generic-update-write` (O-188: every
/// other, a type parameter's, `x++` of a `T extends number`; an indexed
/// access's; a branded number's; a template literal's; a `never`): the update
/// or compound assignment `node` (`operator`) whose result is not assignable
/// to the target's declared type.
fn write(
    ast: &Ast,
    checker: &mut Checker<'_>,
    node: Node,
    operator: SyntaxKind,
) -> Option<Finding> {
    let result = typed(ast, checker, node)?;
    let target = if node.kind(ast) == SyntaxKind::BinaryExpression {
        node.left(ast)
    } else {
        node.operand(ast)
    };
    let declared = declared_type(ast, checker, target)?;
    // (The profile's assignability: a `number` result at a numeric enum,
    // of literal members or not, is row `nominal-enums`'s, O-31, D-907.)
    if checker.is_type_assignable_in_profile(result, declared) {
        return None;
    }
    let literal = checker.maybe_type_of_kind(declared, TypeFlags::LITERAL | TypeFlags::ENUM);
    let row = if literal {
        "update-write-soundness"
    } else {
        "generic-update-write"
    };
    let result_text = printed(checker, result);
    Some(Finding {
        code: Stc::UpdateWrite,
        row: Some(row),
        message: format!(
            "The result of '{}', of type '{result_text}', is not assignable to the target's type '{}' in this language profile.",
            token_text(operator),
            printed(checker, declared)
        ),
        repair: format!(
            "declare the target with a type that holds the result (`{result_text}`), or compute the new value into a variable of its own"
        ),
    })
}

/// The declared type of the target `target` of an update or a compound
/// assignment, the storage it writes: what the check recorded as its
/// reference's type before narrowing (a
/// name's symbol's, a member's or an element's), or of a member read
/// through an accessor its setter's type; none where the check recorded
/// neither (a target the pin rejects).
fn declared_type(ast: &Ast, checker: &mut Checker<'_>, target: Node) -> Option<TypeId> {
    // The reference the write stores to, through parentheses and
    // assertions (`o.n!`, `y as 1 | 2`, `y satisfies 1 | 2`), as
    // TypeScript's `checkReferenceExpression` finds it.
    let reference = skip_outer_expressions(
        ast,
        target,
        OuterExpressionKinds::OEK_PARENTHESES
            | OuterExpressionKinds::OEK_TYPE_ASSERTIONS
            | OuterExpressionKinds::OEK_NON_NULL_ASSERTIONS
            | OuterExpressionKinds::OEK_SATISFIES,
    );
    let facts = checker.typed_facts().expression(reference)?;
    let (declared, symbol) = (facts.declared, facts.symbol);
    // (Of an `Object.assign`'s value, the member that a key may name.)
    if let Some(member) = checker.type_beside_a_text_at(reference) {
        return Some(member);
    }
    let ty = match symbol {
        // A setter's type is what the write is checked against, which a
        // getter's type need not be.
        Some(symbol)
            if checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::SET_ACCESSOR) =>
        {
            checker.get_write_type_of_symbol(symbol)
        }
        _ => match declared {
            Some(declared) => declared,
            None => checker.get_write_type_of_symbol(symbol?),
        },
    };
    (!ty.is_nil() && !checker.ty(ty).flags.intersects(TypeFlags::ANY)).then_some(ty)
}

/// The text of the operator token `operator`.
fn token_text(operator: SyntaxKind) -> &'static str {
    crate::scanner_util::token_to_string(operator)
}
