//! Whether the `catch` of a `try` in a guard's body is ever run (PRF-110,
//! D-1271; PRF-133, D-1360): it is not where nothing in the `try` throws, by
//! its form, so that what it returns is returned of no value. Followed are
//! tests by operators, reads of members of what is surely an object, the global
//! functions and the methods of an array or a string that throw nothing of the
//! values they are given, and the program's own functions of these alone.
//!
//! What may throw: a member of a name that the program gives by a getter, which
//! an object may have in the place of any that a type names, and any member
//! where a package may have one (PRF-201, D-1476); a variable read before its
//! declaration; a cast, which the run checks; and a function that calls itself,
//! which may run out of stack.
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
    get_containing_function, get_function_flags, is_access_expression, is_block,
    is_node_descendant_of, is_optional_chain, skip_parentheses,
};
use crate::prelude::{Node, SymbolId, SyntaxKind, TypeFlags};

/// The functions that a call is followed through, one within another.
const CALLS: usize = 8;
/// The names, each given what the one before it is, of which it is asked whether
/// the value may be missing.
const NAMES: usize = 4;

/// The methods of the global `Array` and `Number` that throw nothing, whatever
/// they are given.
const QUIET_STATICS: [&str; 5] = ["isArray", "isFinite", "isInteger", "isNaN", "isSafeInteger"];
/// The methods of an array that throw nothing but what the function they are
/// given does.
const QUIET_METHODS: [&str; 7] = [
    "every",
    "filter",
    "find",
    "findIndex",
    "forEach",
    "map",
    "some",
];
/// Those of an array that compare its elements with what they are given, and
/// those of a string that make no other error than of an object given to them.
const QUIET_OF_ARRAY: [&str; 3] = ["includes", "indexOf", "lastIndexOf"];
const QUIET_OF_STRING: [&str; 15] = [
    "at",
    "charAt",
    "charCodeAt",
    "endsWith",
    "includes",
    "indexOf",
    "lastIndexOf",
    "slice",
    "startsWith",
    "substring",
    "toLowerCase",
    "toUpperCase",
    "trim",
    "trimEnd",
    "trimStart",
];

/// The nodes of a `try` that are left to ask about.
type Left = Vec<Node>;
/// The functions that are being run, each with whether what it is given is there
/// surely, as its parameters' types say.
type Within = Vec<(Node, bool)>;

impl Rules<'_, '_, '_> {
    /// Whether `statement` is in the `catch` of a `try` whose block throws
    /// nothing, so that it never runs.
    pub(super) fn is_past_no_throw(&mut self, statement: Node, function: Node) -> bool {
        let ast = self.ast;
        let mut at = statement;
        while at.is_some() && at != function {
            let parent = at.parent(ast);
            if at.kind(ast) == SyntaxKind::CatchClause {
                let known = self.writers.quiet_tries.get(&parent).copied();
                let is_quiet = known.unwrap_or_else(|| {
                    self.throws_nothing(parent.try_block(ast), &mut vec![(function, true)])
                });
                self.writers.quiet_tries.insert(parent, is_quiet);
                if is_quiet {
                    return true;
                }
            }
            at = parent;
        }
        false
    }

    /// Whether nothing in `run`, a block or the body of an arrow function,
    /// throws.
    fn throws_nothing(&mut self, run: Node, within: &mut Within) -> bool {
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
            SyntaxKind::ForStatement => {
                let parts = [
                    node.initializer(ast),
                    node.condition(ast),
                    node.incrementor(ast),
                    node.statement(ast),
                ];
                left.extend(parts.into_iter().filter(|part| part.is_some()));
                true
            }
            SyntaxKind::WhileStatement => {
                left.extend([node.expression(ast), node.statement(ast)]);
                true
            }
            SyntaxKind::BreakStatement
            | SyntaxKind::ContinueStatement
            | SyntaxKind::EmptyStatement => true,
            _ => false,
        }
    }

    /// Whether the expression `node` throws nothing where what it adds to
    /// `left` does not.
    fn is_quiet_expression(&mut self, node: Node, left: &mut Left, within: &mut Within) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ThisKeyword
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::RegularExpressionLiteral
            | SyntaxKind::NumericLiteral => true,
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeOfExpression => {
                left.push(node.expression(ast));
                true
            }
            SyntaxKind::TemplateExpression => {
                let spans = node.template_spans(ast).nodes(ast).iter();
                let mut texts = spans.map(|span| span.expression(ast));
                texts.all(|text| {
                    left.push(text);
                    self.is_primitive_value(text)
                })
            }
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                let operand = node.operand(ast);
                left.push(operand);
                node.kind(ast) == SyntaxKind::PrefixUnaryExpression
                    && node.operator(ast) == SyntaxKind::ExclamationToken
                    || skip_parentheses(ast, operand).kind(ast) == SyntaxKind::Identifier
                        && self.is_number_value(operand)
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
                    // (An object is made a primitive by its own code.)
                    SyntaxKind::EqualsEqualsToken | SyntaxKind::ExclamationEqualsToken => {
                        self.is_primitive_value(one) && self.is_primitive_value(other)
                            || self.is_nullish(one)
                            || self.is_nullish(other)
                    }
                    SyntaxKind::InKeyword => {
                        self.is_primitive_value(one)
                            && self.is_object_value(other)
                            && !self.may_be_missing(other, NAMES, within)
                    }
                    SyntaxKind::PlusToken => [one, other]
                        .into_iter()
                        .all(|side| self.is_number_value(side) || self.is_string_value(side)),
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
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let of = node.expression(ast);
                left.push(of);
                let is_named = node.kind(ast) == SyntaxKind::PropertyAccessExpression;
                // (No getter gives the length of what is one surely.)
                if is_named
                    && node.name(ast).text(ast) == "length"
                    && !is_optional_chain(ast, node)
                    && (self.is_array_value(of) || self.is_string_value(of))
                {
                    return !self.may_be_missing(of, 0, within);
                }
                if !is_named {
                    let key = node.argument_expression(ast);
                    left.push(key);
                    if !self.is_primitive_value(key) {
                        return false;
                    }
                }
                // (What an index reads may be missing, wherever it goes then.)
                self.is_of_declared_member(node)
                    && !self.may_run_getter(node)
                    && (node.question_dot_token(ast).is_some()
                        || !is_optional_chain(ast, node)
                            && self.is_surely_there(of)
                            && !self.may_be_missing(of, NAMES, within))
            }
            SyntaxKind::CallExpression => self.is_quiet_call(node, left, within),
            _ => false,
        }
    }

    /// Whether the value of `node` is neither `null` nor `undefined` where it is
    /// read, by its type: one that a test gave it holds for a name that nothing
    /// assigns; of a member, where nothing in the function writes one.
    fn is_surely_there(&mut self, node: Node) -> bool {
        const NOT_TOLD: TypeFlags = TypeFlags::NULLABLE
            .union(TypeFlags::VOID)
            .union(TypeFlags::ANY_OR_UNKNOWN)
            .union(TypeFlags::INSTANTIABLE);
        let ast = self.ast;
        let is_there = |rules: &mut Self, node: Node| {
            rules.is_all(node, |rules, part| {
                !rules.checker.ty(part).flags.intersects(NOT_TOLD)
            })
        };
        if !is_there(self, node) {
            return false;
        }
        let mut root = skip_parentheses(ast, node);
        let is_member = is_access_expression(ast, root);
        while is_access_expression(ast, root) {
            root = skip_parentheses(ast, root.expression(ast));
        }
        let is_kept = match root.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.checker.get_resolved_symbol(root);
                !self.checker.is_symbol_assigned(symbol)
            }
            SyntaxKind::ThisKeyword => true,
            // (What a call or a literal gives is not narrowed.)
            _ => return !is_member,
        };
        let function = get_containing_function(ast, node);
        is_kept && (!is_member || function.is_some() && self.acts_of(function).is_empty())
    }

    /// Whether the value of `node` may be `undefined` though its type says not:
    /// what an index reads that an array, a string or an index signature does not
    /// have, by a name given it too, through at most `names` of them, or by the
    /// parameter of a function that is called with it.
    fn may_be_missing(&mut self, node: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let mut names = names;
        let is_followed = names > 0;
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression => stack.push(node.expression(ast)),
                SyntaxKind::ConditionalExpression => {
                    stack.extend([node.when_true(ast), node.when_false(ast)]);
                }
                SyntaxKind::BinaryExpression => {
                    stack.extend([node.left(ast), node.right(ast)]);
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    if !self.is_of_declared_member(node) {
                        return true;
                    }
                }
                SyntaxKind::Identifier if is_followed => {
                    let symbol = self.checker.get_resolved_symbol(node);
                    let declaration = self.checker.sym(symbol).value_declaration;
                    if declaration.is_nil() {
                        return true;
                    }
                    let is_named = declaration.name(ast).kind(ast) == SyntaxKind::Identifier;
                    match declaration.kind(ast) {
                        SyntaxKind::Parameter if is_named => {
                            if within.contains(&(declaration.parent(ast), false)) {
                                return true;
                            }
                        }
                        SyntaxKind::VariableDeclaration if is_named => {
                            let value = declaration.initializer(ast);
                            if value.is_some() {
                                let Some(left) = names.checked_sub(1) else {
                                    return true;
                                };
                                names = left;
                                stack.push(value);
                            }
                        }
                        _ => return true,
                    }
                }
                SyntaxKind::CallExpression if is_followed => {
                    let callee = skip_parentheses(ast, node.expression(ast));
                    if !self.is_builtin_member(callee) && !self.is_global(callee) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Whether the access `node` is of a member that its object's type names, not
    /// of one that an index reads.
    fn is_of_declared_member(&self, node: Node) -> bool {
        let facts = self.checker.typed_facts().expression(node);
        facts
            .and_then(|facts| facts.symbol)
            .is_some_and(|member| member != SymbolId::NIL)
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
    fn is_quiet_call(&mut self, node: Node, left: &mut Left, within: &mut Within) -> bool {
        let ast = self.ast;
        if is_optional_chain(ast, node) {
            return false;
        }
        let callee = skip_parentheses(ast, node.expression(ast));
        let arguments: Vec<Node> = node.arguments(ast).iter().collect();
        if callee.kind(ast) == SyntaxKind::Identifier {
            left.extend(arguments.iter().copied());
            if self.is_global(callee) {
                return match callee.text(ast) {
                    "Boolean" => true,
                    "String" | "Number" | "isNaN" | "isFinite" => self.are_primitives(&arguments),
                    _ => false,
                };
            }
            let is_given = !arguments
                .iter()
                .any(|&argument| self.may_be_missing(argument, NAMES, within));
            return self.is_quiet_function(callee, is_given, within);
        }
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return false;
        }
        let method = callee.name(ast).text(ast);
        let of = skip_parentheses(ast, callee.expression(ast));
        if self.is_global(of) {
            left.extend(arguments.iter().copied());
            return match of.text(ast) {
                "Math" => arguments
                    .iter()
                    .all(|&argument| self.is_number_value(argument)),
                "Object" => {
                    matches!(method, "hasOwn" | "keys")
                        && self.are_primitives(arguments.get(1..).unwrap_or_default())
                        && arguments.first().is_some_and(|&object| {
                            self.is_object_value(object)
                                && !self.may_be_missing(object, NAMES, within)
                        })
                }
                _ => QUIET_STATICS.contains(&method),
            };
        }
        left.push(of);
        if !self.is_builtin_member(callee) || self.may_be_missing(of, 0, within) {
            return false;
        }
        let is_by_text = QUIET_OF_STRING.contains(&method) && self.is_string_value(of)
            || method == "test" && self.is_regex(of);
        if is_by_text {
            left.extend(arguments.iter().copied());
            return self.are_primitives(&arguments);
        }
        if QUIET_OF_ARRAY.contains(&method) && self.is_array_value(of) {
            left.extend(arguments.iter().copied());
            let rest = arguments.get(1..).unwrap_or_default();
            return self.are_primitives(rest)
                && arguments
                    .iter()
                    .all(|argument| argument.kind(ast) != SyntaxKind::SpreadElement);
        }
        let [callback] = arguments.as_slice() else {
            return false;
        };
        QUIET_METHODS.contains(&method)
            && self.is_array_value(of)
            && self.is_quiet_function(skip_parentheses(ast, *callback), true, within)
    }

    /// Whether the function that `callee`, a name or a function written there,
    /// holds throws nothing whatever it is called with; where `is_given`, what is
    /// there surely.
    fn is_quiet_function(&mut self, callee: Node, is_given: bool, within: &mut Within) -> bool {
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
            || within.iter().any(|&(one, _)| one == function)
            || within.len() > CALLS
        {
            return false;
        }
        if self.writers.quiet.contains(&(function, is_given)) {
            return true;
        }
        within.push((function, is_given));
        let is_quiet = self.throws_nothing(function.body(ast), within);
        within.pop();
        // (That it throws nothing is so whoever calls it so; what may throw
        // ends the question.)
        if is_quiet {
            self.writers.quiet.insert((function, is_given));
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

    /// Whether each of `arguments` is a primitive, none of them a spread.
    fn are_primitives(&mut self, arguments: &[Node]) -> bool {
        arguments.iter().all(|&argument| {
            argument.kind(self.ast) != SyntaxKind::SpreadElement
                && self.is_primitive_value(argument)
        })
    }

    /// Whether `node` is written `null` or `undefined`, or is always one.
    fn is_nullish(&mut self, node: Node) -> bool {
        self.is_all(node, |rules, part| {
            let flags = rules.checker.ty(part).flags;
            flags.intersects(TypeFlags::NULLABLE)
        })
    }

    fn is_object_value(&mut self, node: Node) -> bool {
        self.is_surely_there(node)
            && self.is_all(node, |rules, part| {
                let parts = rules.parts_of(part, TypeFlags::INTERSECTION);
                parts.into_iter().any(|part| {
                    let flags = rules.checker.ty(part).flags;
                    flags.intersects(TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE)
                })
            })
    }

    /// Whether `node` is a regular expression written there, or the `const` of
    /// one.
    fn is_regex(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut made = node;
        if node.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.checker.get_resolved_symbol(node);
            made = self.value_of_const(symbol).unwrap_or(node);
        }
        made.kind(ast) == SyntaxKind::RegularExpressionLiteral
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
