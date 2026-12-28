//! Whether the `catch` of a `try` in a guard's body is ever run (PRF-110,
//! D-1271; PRF-133, D-1360): it is not where nothing in the `try` throws, by
//! its form, so that what it returns is returned of no value. Followed are
//! tests by operators, the global functions and the methods of an array or a
//! string that throw nothing of the values they are given, and the program's
//! own functions of these alone.
//!
//! What may throw: a member read, which may run a getter that an object has
//! in the place of any member a type names; a variable read before its
//! declaration; a cast, which the run checks; and a function that calls
//! itself, which may run out of stack.
//!
//! What it does not own: what else the body returns (`predicate_rules`).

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

use super::Rules;
use crate::ast::{
    get_containing_function, get_function_flags, is_block, is_node_descendant_of,
    is_optional_chain, skip_parentheses,
};
use crate::prelude::{Node, SymbolId, SyntaxKind, TypeFlags};

/// The functions that a call is followed through, one within another.
const CALLS: usize = 8;

/// The methods of the global `Array` and `Number` that throw nothing, whatever
/// they are given.
const QUIET_STATICS: [&str; 5] = ["isArray", "isFinite", "isInteger", "isNaN", "isSafeInteger"];
/// The methods of an array that throw nothing but what the function they are
/// given does.
const QUIET_METHODS: [&str; 2] = ["every", "some"];

/// The nodes of a `try` that are left to ask about.
type Left = Vec<Node>;

impl Rules<'_, '_, '_> {
    /// Whether `statement` is in the `catch` of a `try` whose block throws
    /// nothing, so that it never runs.
    pub(super) fn is_past_no_throw(&mut self, statement: Node, function: Node) -> bool {
        let ast = self.ast;
        let mut at = statement;
        while at.is_some() && at != function {
            let parent = at.parent(ast);
            if at.kind(ast) == SyntaxKind::CatchClause
                && self.throws_nothing(parent.try_block(ast), &mut vec![function])
            {
                return true;
            }
            at = parent;
        }
        false
    }

    /// Whether nothing in `run`, a block or the body of an arrow function,
    /// throws. `within` are the functions that are being run.
    fn throws_nothing(&mut self, run: Node, within: &mut Vec<Node>) -> bool {
        if !self.pay_walk(run) {
            return false;
        }
        let mut left = vec![run];
        while let Some(node) = left.pop() {
            let is_quiet = if is_block(self.ast, node) {
                left.extend(node.statements(self.ast).iter());
                true
            } else {
                self.is_quiet_statement(node, &mut left)
                    || self.is_quiet_expression(node, &mut left, within)
            };
            if !is_quiet {
                return false;
            }
        }
        true
    }

    /// Whether the statement `node` throws nothing where what it adds to `left`
    /// does not.
    fn is_quiet_statement(&mut self, node: Node, left: &mut Left) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ReturnStatement => {
                left.extend(Some(node.expression(ast)).filter(|value| value.is_some()));
                true
            }
            SyntaxKind::ExpressionStatement => {
                left.push(node.expression(ast));
                true
            }
            SyntaxKind::IfStatement => {
                left.extend([node.expression(ast), node.then_statement(ast)]);
                left.extend(Some(node.else_statement(ast)).filter(|other| other.is_some()));
                true
            }
            SyntaxKind::VariableStatement => {
                left.push(node.declaration_list(ast));
                true
            }
            SyntaxKind::VariableDeclarationList => {
                for declaration in node.declarations(ast).nodes(ast).iter() {
                    if declaration.name(ast).kind(ast) != SyntaxKind::Identifier {
                        return false;
                    }
                    let value = declaration.initializer(ast);
                    left.extend(Some(value).filter(|value| value.is_some()));
                }
                true
            }
            SyntaxKind::ForOfStatement => {
                let of = node.expression(ast);
                left.extend([node.initializer(ast), of, node.statement(ast)]);
                node.await_modifier(ast).is_nil()
                    && node.initializer(ast).kind(ast) == SyntaxKind::VariableDeclarationList
                    && self.is_array_value(of)
            }
            SyntaxKind::BreakStatement
            | SyntaxKind::ContinueStatement
            | SyntaxKind::EmptyStatement => true,
            _ => false,
        }
    }

    /// Whether the expression `node` throws nothing where what it adds to
    /// `left` does not.
    fn is_quiet_expression(&mut self, node: Node, left: &mut Left, within: &mut Vec<Node>) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ThisKeyword
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral => true,
            SyntaxKind::ParenthesizedExpression | SyntaxKind::TypeOfExpression => {
                left.push(node.expression(ast));
                true
            }
            SyntaxKind::PrefixUnaryExpression => {
                left.push(node.operand(ast));
                node.operator(ast) == SyntaxKind::ExclamationToken
            }
            SyntaxKind::ConditionalExpression => {
                left.extend([
                    node.condition(ast),
                    node.when_true(ast),
                    node.when_false(ast),
                ]);
                true
            }
            SyntaxKind::BinaryExpression => {
                let (one, other) = (node.left(ast), node.right(ast));
                left.extend([one, other]);
                match node.operator_token(ast).kind(ast) {
                    SyntaxKind::EqualsEqualsEqualsToken
                    | SyntaxKind::ExclamationEqualsEqualsToken
                    | SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken => true,
                    SyntaxKind::EqualsToken => {
                        skip_parentheses(ast, one).kind(ast) == SyntaxKind::Identifier
                    }
                    // (Of numbers alone: another value is made one.)
                    SyntaxKind::LessThanToken
                    | SyntaxKind::LessThanEqualsToken
                    | SyntaxKind::GreaterThanToken
                    | SyntaxKind::GreaterThanEqualsToken => {
                        self.is_number_value(one) && self.is_number_value(other)
                    }
                    _ => false,
                }
            }
            SyntaxKind::Identifier => self.is_read_quietly(node),
            // (The length, which no getter gives, of what is one surely.)
            SyntaxKind::PropertyAccessExpression => {
                left.push(node.expression(ast));
                node.name(ast).text(ast) == "length"
                    && !is_optional_chain(ast, node)
                    && (self.is_array_value(node.expression(ast))
                        || self.is_string_value(node.expression(ast)))
            }
            SyntaxKind::CallExpression => self.is_quiet_call(node, left, within),
            _ => false,
        }
    }

    /// Whether the read of the name `node` meets its value: a variable is one
    /// before its declaration ran, and throws.
    fn is_read_quietly(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let symbol = self.checker.get_resolved_symbol(node);
        if symbol == self.checker.undefined_symbol {
            return true;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        if symbol == SymbolId::NIL || declaration.is_nil() {
            return false;
        }
        match declaration.kind(ast) {
            SyntaxKind::Parameter => !is_node_descendant_of(ast, node, declaration),
            SyntaxKind::VariableDeclaration => self.is_past_declaration(node, declaration),
            _ => false,
        }
    }

    /// Whether `node` is run only once the variable `declaration` declares has
    /// its value: it is written past it in one block, or in a function that is
    /// itself a value made past it.
    fn is_past_declaration(&self, node: Node, declaration: Node) -> bool {
        let ast = self.ast;
        let statement = declaration.parent(ast).parent(ast);
        // (Of a `case`, the others see the name too.)
        let is_in_case = statement.kind(ast) == SyntaxKind::VariableStatement
            && matches!(
                statement.parent(ast).kind(ast),
                SyntaxKind::CaseClause | SyntaxKind::DefaultClause
            );
        let holder = get_containing_function(ast, declaration);
        let mut at = node;
        loop {
            let function = get_containing_function(ast, at);
            if function == holder {
                return !is_in_case && at.pos(ast) >= declaration.end(ast);
            }
            if function.is_nil()
                || !matches!(
                    function.kind(ast),
                    SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
                )
            {
                return false;
            }
            at = function;
        }
    }

    /// Whether the call `node` throws nothing where what it adds to `left` does
    /// not.
    fn is_quiet_call(&mut self, node: Node, left: &mut Left, within: &mut Vec<Node>) -> bool {
        let ast = self.ast;
        if is_optional_chain(ast, node) {
            return false;
        }
        let callee = skip_parentheses(ast, node.expression(ast));
        let arguments: Vec<Node> = node.arguments(ast).iter().collect();
        if callee.kind(ast) == SyntaxKind::Identifier {
            left.extend(arguments);
            if self.is_global(callee) {
                return callee.text(ast) == "Boolean";
            }
            return self.is_quiet_function(callee, within);
        }
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return false;
        }
        let method = callee.name(ast).text(ast);
        let of = skip_parentheses(ast, callee.expression(ast));
        if self.is_global(of) {
            left.extend(arguments);
            return QUIET_STATICS.contains(&method);
        }
        left.push(of);
        let [callback] = arguments.as_slice() else {
            return false;
        };
        QUIET_METHODS.contains(&method)
            && self.is_array_value(of)
            && self.is_builtin_member(callee)
            && self.is_quiet_function(skip_parentheses(ast, *callback), within)
    }

    /// Whether the function that `callee`, a name or a function written there,
    /// holds throws nothing whatever it is called with.
    fn is_quiet_function(&mut self, callee: Node, within: &mut Vec<Node>) -> bool {
        let ast = self.ast;
        let function = match callee.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => callee,
            SyntaxKind::Identifier => match self.functions_called(callee).as_deref() {
                Some(&[function]) => {
                    if function.kind(ast) != SyntaxKind::FunctionDeclaration
                        && !self.is_read_quietly(callee)
                    {
                        return false;
                    }
                    function
                }
                _ => return false,
            },
            _ => return false,
        };
        let has_plain_parameters = function.parameters(ast).iter().all(|parameter| {
            parameter.name(ast).kind(ast) == SyntaxKind::Identifier
                && parameter.initializer(ast).is_nil()
        });
        if !has_plain_parameters
            || !get_function_flags(ast, function).is_empty()
            || within.contains(&function)
            || within.len() > CALLS
        {
            return false;
        }
        if self.writers.quiet.contains(&function) {
            return true;
        }
        within.push(function);
        let is_quiet = self.throws_nothing(function.body(ast), within);
        within.pop();
        // (That it throws nothing is so whoever calls it; what may throw ends
        // the question.)
        if is_quiet {
            self.writers.quiet.insert(function);
        }
        is_quiet
    }

    /// Whether every value of the expression `node` is of one of the types
    /// `is_one` tells, by the type the check gave it.
    fn is_all(
        &mut self,
        node: Node,
        is_one: impl Fn(&mut Self, crate::prelude::TypeId) -> bool,
    ) -> bool {
        let Some(ty) = self.type_of(node) else {
            return false;
        };
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .all(|part| is_one(self, part))
    }

    fn is_array_value(&mut self, node: Node) -> bool {
        self.is_all(node, |rules, part| {
            rules.checker.is_array_or_tuple_type(part)
        })
    }

    fn is_number_value(&mut self, node: Node) -> bool {
        self.is_all(node, |rules, part| {
            let flags = rules.checker.ty(part).flags;
            flags.intersects(TypeFlags::NUMBER_LIKE)
        })
    }

    fn is_string_value(&mut self, node: Node) -> bool {
        self.is_all(node, |rules, part| {
            let flags = rules.checker.ty(part).flags;
            flags.intersects(TypeFlags::STRING_LIKE)
        })
    }
}
