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
//! What it does not own: what else the body returns (`predicate_rules`), and
//! whether a value that an index reads is there (`missing`).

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
use super::members::past_casts;
use super::missing::{Given, Lacks, NAMES, Runs};
use super::writers::Thrower;
use crate::ast::{
    Ast, get_containing_function, get_function_flags, get_source_file_of_node,
    is_access_expression, is_block, is_function_like, is_node_descendant_of, is_optional_chain,
    skip_parentheses,
};
use crate::prelude::{Node, SymbolId, SyntaxKind, TypeFlags};

/// The functions that a call is followed through, one within another.
const CALLS: usize = 8;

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
/// Those of an array that compare its elements with what they are given.
const QUIET_OF_ARRAY: [&str; 3] = ["includes", "indexOf", "lastIndexOf"];
/// Those of an array that only copy it, by numbers.
const COPIES_OF_ARRAY: [&str; 3] = ["at", "slice", "toReversed"];
/// Those of a `Map` or a `Set` that only look for a key.
const QUIET_OF_COLLECTION: [&str; 2] = ["get", "has"];
/// Those of a string that make no other error than of an object given to them.
const QUIET_OF_STRING: [&str; 20] = [
    "at",
    "charAt",
    "charCodeAt",
    "codePointAt",
    "concat",
    "endsWith",
    "includes",
    "indexOf",
    "lastIndexOf",
    "replace",
    "replaceAll",
    "slice",
    "split",
    "startsWith",
    "substring",
    "toLowerCase",
    "toUpperCase",
    "trim",
    "trimEnd",
    "trimStart",
];

/// How a function is run.
enum Run<'r> {
    /// By a call with these arguments.
    With(&'r [Node]),
    /// By a method, for each element of this list.
    Over(Node),
}

/// The nodes of a `try` that are left to ask about.
type Left = Vec<Node>;
/// The functions that are being run, each with what it is given that may be missing, though
/// its parameters' types say not; and what is told of the calls that run them.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub(super) struct Within {
    functions: Vec<(Node, Given)>,
    pub(super) runs: Runs,
    /// Whether what is asked is so of any call, of each function that is run too: no call is told.
    /// (Each call is asked of so first. Were one told within that, each would be asked of twice
    /// for each function around it.)
    is_of_any: bool,
}

impl Within {
    /// The functions `functions`, of whose calls nothing is told.
    pub(super) fn of(functions: Vec<(Node, Given)>) -> Self {
        Self {
            functions,
            runs: Runs::default(),
            is_of_any: false,
        }
    }

    /// These, of whatever call.
    pub(super) fn of_any(&self) -> Self {
        Self {
            functions: self.functions.clone(),
            runs: Runs::default(),
            is_of_any: true,
        }
    }

    pub(super) const fn is_of_any(&self) -> bool {
        self.is_of_any
    }

    /// `functions`, which these run by `call` last, if that is told.
    pub(super) fn running(
        &self,
        ast: &Ast,
        functions: Vec<(Node, Given)>,
        call: Option<Node>,
    ) -> Self {
        let runs = functions
            .last()
            .map(|&(function, _)| self.runs.within(ast, function, call))
            .unwrap_or_default();
        Self {
            functions,
            runs,
            is_of_any: self.is_of_any,
        }
    }

    pub(super) fn iter(&self) -> std::slice::Iter<'_, (Node, Given)> {
        self.functions.iter()
    }

    /// The guard that they start from, or `NIL` where the whole program is asked of.
    pub(super) fn first(&self) -> Option<&(Node, Given)> {
        self.functions.first()
    }
}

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
                    self.throws_nothing(
                        parent.try_block(ast),
                        &Within::of(vec![(function, Given::THERE)]),
                    )
                });
                self.writers.quiet_tries.insert(parent, is_quiet);
                if known.is_none()
                    && let Some(thrower) = self.writers.thrower.take()
                    && !is_quiet
                {
                    self.writers.loud_tries.insert(parent, thrower);
                }
                if is_quiet {
                    return true;
                }
            }
            at = parent;
        }
        false
    }

    /// What may throw in the `try` whose `catch` the `return` statement `statement` of
    /// `function` is in, as far as [`Self::is_past_no_throw`] was asked of it.
    pub(super) fn thrower_of(&self, statement: Node, function: Node) -> Option<Thrower> {
        let ast = self.ast;
        let mut at = statement;
        while at.is_some() && at != function {
            let parent = at.parent(ast);
            if at.kind(ast) == SyntaxKind::CatchClause {
                return self.writers.loud_tries.get(&parent).copied();
            }
            at = parent;
        }
        None
    }

    /// Records that `node`, in `run`, may throw: where what it calls was found to, that is
    /// kept if it is written there too.
    fn is_thrown_by(&mut self, node: Node, run: Node, within: &Within) {
        let ast = self.ast;
        let is_within = self
            .writers
            .thrower
            .is_some_and(|inner| is_node_descendant_of(ast, inner.at, run));
        if !is_within {
            let row = self.row_missing(node, within);
            let lacks = row.map_or(Lacks::default(), |row| self.lacks_of_row(row, within));
            self.writers.thrower = Some(Thrower {
                at: node,
                row,
                lacks,
                is_made_there: row.is_some_and(|row| self.is_made_in_try(row)),
            });
        }
    }

    /// Whether `row` is a name that a `try` of its function declares.
    fn is_made_in_try(&mut self, row: Node) -> bool {
        let ast = self.ast;
        if row.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(row);
        let mut at = self.checker.sym(symbol).value_declaration;
        while at.is_some() && !is_function_like(ast, at) {
            let around = at.parent(ast);
            if around.is_some()
                && around.kind(ast) == SyntaxKind::TryStatement
                && around.try_block(ast) == at
            {
                return true;
            }
            at = around;
        }
        false
    }

    /// What `node`, which may throw, reads of that may be missing.
    fn row_missing(&mut self, node: Node, within: &Within) -> Option<Node> {
        let ast = self.ast;
        let read = match node.kind(ast) {
            SyntaxKind::NonNullExpression => {
                return Some(skip_parentheses(ast, node.expression(ast)));
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                node.expression(ast)
            }
            SyntaxKind::ForOfStatement => node.expression(ast),
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::InKeyword =>
            {
                node.right(ast)
            }
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, node.expression(ast));
                if callee.kind(ast) == SyntaxKind::PropertyAccessExpression {
                    callee.expression(ast)
                } else {
                    let given: Vec<Node> = node.arguments(ast).iter().collect();
                    return given
                        .into_iter()
                        .find(|&argument| self.may_be_missing(argument, within));
                }
            }
            _ => return None,
        };
        let read = skip_parentheses(ast, read);
        if !self.is_surely_there(read) || self.may_be_missing(read, within) {
            // (The value, as it is before a mark or a cast.)
            return Some(past_casts(ast, read));
        }
        (node.kind(ast) == SyntaxKind::ElementAccessExpression).then_some(node)
    }

    /// Whether nothing in `run`, a block or the body of an arrow function,
    /// throws.
    fn throws_nothing(&mut self, run: Node, within: &Within) -> bool {
        if !self.pay_walk(run) {
            return false;
        }
        let mut left = vec![run];
        while let Some(node) = left.pop() {
            let is_quiet = if is_block(self.ast, node) {
                left.extend(node.statements(self.ast).iter());
                true
            } else {
                self.is_quiet_statement(node, &mut left, within)
                    || self.is_quiet_expression(node, &mut left, within)
            };
            if !is_quiet {
                self.is_thrown_by(node, run, within);
                return false;
            }
        }
        true
    }

    /// Whether the statement `node` throws nothing where what it adds to `left`
    /// does not.
    fn is_quiet_statement(&mut self, node: Node, left: &mut Left, within: &Within) -> bool {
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
                    && !self.may_be_missing(of, within)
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
    fn is_quiet_expression(&mut self, node: Node, left: &mut Left, within: &Within) -> bool {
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
            // (A mark of an element that is there anyway.)
            SyntaxKind::NonNullExpression => {
                let marked = node.expression(ast);
                left.push(marked);
                self.is_surely_there(marked)
                    && self.is_element_there(skip_parentheses(ast, marked), within)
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
                let is_prefix = node.kind(ast) == SyntaxKind::PrefixUnaryExpression;
                is_prefix && node.operator(ast) == SyntaxKind::ExclamationToken
                    || is_prefix
                        && matches!(
                            node.operator(ast),
                            SyntaxKind::MinusToken | SyntaxKind::PlusToken
                        )
                        && self.is_number_value(operand)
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
                            && !self.may_be_missing(other, within)
                    }
                    SyntaxKind::PlusToken => self.are_texts_or_numbers([one, other]),
                    SyntaxKind::PlusEqualsToken => {
                        skip_parentheses(ast, one).kind(ast) == SyntaxKind::Identifier
                            && self.are_texts_or_numbers([one, other])
                    }
                    // (Of numbers alone: another value is made one.)
                    SyntaxKind::AsteriskToken
                    | SyntaxKind::LessThanToken
                    | SyntaxKind::LessThanEqualsToken
                    | SyntaxKind::GreaterThanToken
                    | SyntaxKind::GreaterThanEqualsToken
                    | SyntaxKind::MinusToken
                    | SyntaxKind::PercentToken
                    | SyntaxKind::SlashToken => {
                        self.is_number_value(one) && self.is_number_value(other)
                    }
                    _ => false,
                }
            }
            SyntaxKind::ArrayLiteralExpression => {
                let elements: Vec<Node> = node.elements(ast).iter().collect();
                elements.into_iter().all(|element| {
                    let is_spread = element.kind(ast) == SyntaxKind::SpreadElement;
                    let value = if is_spread {
                        element.expression(ast)
                    } else {
                        element
                    };
                    left.extend(
                        Some(value).filter(|one| one.kind(ast) != SyntaxKind::OmittedExpression),
                    );
                    !is_spread || self.is_array_value(value) && !self.may_be_missing(value, within)
                })
            }
            SyntaxKind::ObjectLiteralExpression => node.properties(ast).iter().all(|member| {
                let is_plain = member.kind(ast) == SyntaxKind::PropertyAssignment
                    && member.name(ast).kind(ast) != SyntaxKind::ComputedPropertyName;
                left.extend(
                    Some(member)
                        .filter(|_| is_plain)
                        .map(|one| one.initializer(ast)),
                );
                is_plain
            }),
            // (A function that is made is not run.)
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => true,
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
                    return !self.may_be_missing(of, within);
                }
                if !is_named {
                    let key = node.argument_expression(ast);
                    left.push(key);
                    if !self.is_primitive_value(key) {
                        return false;
                    }
                }
                // (What an index reads may be missing, wherever it goes then, but
                // an element that is there.)
                (self.is_element_there(node, within)
                    || self.is_of_declared_member(node) && !self.may_run_getter(node)
                    || self.is_by_key_of_union(node, NAMES, within))
                    && (node.question_dot_token(ast).is_some()
                        || !is_optional_chain(ast, node)
                            && self.is_surely_there(of)
                            && !self.may_be_missing(of, within))
            }
            SyntaxKind::CallExpression => self.is_quiet_call(node, left, within),
            _ => false,
        }
    }

    /// Whether the value of `node` is neither `null` nor `undefined` where it is
    /// read, by its type: that of a member's declaration, or one that a test gave it, which
    /// holds for a name that nothing assigns, and of a member where nothing in the function
    /// writes one.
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
        // (No write gives a member what it is not declared to hold.)
        if is_member && let Some(declared) = self.declared_at(root) {
            let mut parts = self.parts_of(declared, TypeFlags::UNION).into_iter();
            if parts.all(|part| !self.checker.ty(part).flags.intersects(NOT_TOLD)) {
                return true;
            }
        }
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
            SyntaxKind::VariableDeclaration => {
                self.is_past_declaration(node, declaration) || self.is_declared_first(declaration)
            }
            // (`const { w: { rows } } = o`, and a parameter's.)
            SyntaxKind::BindingElement => {
                let mut whole = declaration;
                while whole.kind(ast) == SyntaxKind::BindingElement {
                    whole = whole.parent(ast).parent(ast);
                }
                if whole.kind(ast) == SyntaxKind::Parameter {
                    return !is_node_descendant_of(ast, node, whole);
                }
                whole.kind(ast) == SyntaxKind::VariableDeclaration
                    && self.is_past_declaration(node, whole)
            }
            _ => false,
        }
    }

    /// Whether nothing of the program is run before the `const` that `declaration` declares has
    /// its value: one of the file itself, past none but types, functions, and values that are
    /// written there. (No file that it imports calls it: files that import one another are an error.)
    fn is_declared_first(&mut self, declaration: Node) -> bool {
        let ast = self.ast;
        let statement = declaration.parent(ast).parent(ast);
        let file = get_source_file_of_node(ast, declaration);
        if statement.kind(ast) != SyntaxKind::VariableStatement || statement.parent(ast) != file {
            return false;
        }
        if !self.pay_walk(file) {
            return false;
        }
        for before in file.statements(ast).iter() {
            let is_still = match before.kind(ast) {
                SyntaxKind::VariableStatement => before
                    .declaration_list(ast)
                    .declarations(ast)
                    .nodes(ast)
                    .iter()
                    .all(|one| {
                        let value = one.initializer(ast);
                        one.name(ast).kind(ast) == SyntaxKind::Identifier
                            && (value.is_nil() || self.is_written_there(value))
                    }),
                SyntaxKind::EmptyStatement
                | SyntaxKind::ExportDeclaration
                | SyntaxKind::FunctionDeclaration
                | SyntaxKind::ImportDeclaration
                | SyntaxKind::ImportEqualsDeclaration
                | SyntaxKind::InterfaceDeclaration
                | SyntaxKind::TypeAliasDeclaration => true,
                _ => false,
            };
            if !is_still {
                return false;
            }
            if before == statement {
                return true;
            }
        }
        false
    }

    /// Whether `value` is written there, of literals, names and functions, so that nothing is run
    /// to make it: a `Map` or a `Set` of such a list too.
    fn is_written_there(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let mut stack = vec![value];
        while let Some(node) = stack.pop() {
            let node = past_casts(ast, node);
            match node.kind(ast) {
                SyntaxKind::ArrayLiteralExpression => stack.extend(node.elements(ast).iter()),
                SyntaxKind::ObjectLiteralExpression => {
                    for member in node.properties(ast).iter() {
                        if member.kind(ast) != SyntaxKind::PropertyAssignment
                            || member.name(ast).kind(ast) == SyntaxKind::ComputedPropertyName
                        {
                            return false;
                        }
                        stack.push(member.initializer(ast));
                    }
                }
                SyntaxKind::NewExpression => {
                    let class = skip_parentheses(ast, node.expression(ast));
                    let is_collection =
                        self.is_global(class) && matches!(class.text(ast), "Map" | "Set");
                    if !is_collection {
                        return false;
                    }
                    if node.argument_list(ast).is_some() {
                        for list in node.arguments(ast).iter() {
                            if past_casts(ast, list).kind(ast) != SyntaxKind::ArrayLiteralExpression
                            {
                                return false;
                            }
                            stack.push(list);
                        }
                    }
                }
                SyntaxKind::PrefixUnaryExpression => {
                    let operand = skip_parentheses(ast, node.operand(ast));
                    if operand.kind(ast) != SyntaxKind::NumericLiteral {
                        return false;
                    }
                }
                SyntaxKind::ArrowFunction
                | SyntaxKind::FalseKeyword
                | SyntaxKind::FunctionExpression
                | SyntaxKind::Identifier
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::NullKeyword
                | SyntaxKind::NumericLiteral
                | SyntaxKind::OmittedExpression
                | SyntaxKind::RegularExpressionLiteral
                | SyntaxKind::StringLiteral
                | SyntaxKind::TrueKeyword => {}
                _ => return false,
            }
        }
        true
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
    fn is_quiet_call(&mut self, node: Node, left: &mut Left, within: &Within) -> bool {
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
            return self.is_quiet_function(callee, &Run::With(&arguments), Some(node), within);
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
                    // (What lists the values reads each, by a getter too.)
                    let is_quiet = matches!(method, "hasOwn" | "keys")
                        || matches!(method, "entries" | "values") && !self.may_have_getter(None);
                    is_quiet
                        && self.are_primitives(arguments.get(1..).unwrap_or_default())
                        && arguments.first().is_some_and(|&object| {
                            self.is_object_value(object) && !self.may_be_missing(object, within)
                        })
                }
                _ => QUIET_STATICS.contains(&method),
            };
        }
        left.push(of);
        if !self.is_builtin_member(callee) || self.may_be_missing(of, within) {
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
        if COPIES_OF_ARRAY.contains(&method) && self.is_array_value(of) {
            left.extend(arguments.iter().copied());
            return arguments
                .iter()
                .all(|&argument| self.is_number_value(argument));
        }
        if method == "join" && self.is_array_value(of) {
            left.extend(arguments.iter().copied());
            // (An object is made a text by its own code.)
            return self.are_primitives(&arguments) && self.are_elements_primitive(of);
        }
        if QUIET_OF_COLLECTION.contains(&method) && self.is_collection(of) {
            left.extend(arguments.iter().copied());
            let is_plain = arguments
                .iter()
                .all(|argument| argument.kind(ast) != SyntaxKind::SpreadElement);
            // (Another program's class may be one, and one of this may extend it.)
            return is_plain
                && self.is_script
                && !self.has_packages
                && self.doings_of_call(node).is_empty();
        }
        let [callback] = arguments.as_slice() else {
            return false;
        };
        QUIET_METHODS.contains(&method) && self.is_array_value(of) && {
            self.is_quiet_function(
                skip_parentheses(ast, *callback),
                &Run::Over(of),
                None,
                within,
            )
        }
    }

    /// Whether the function that `callee`, a name or a function written there,
    /// holds throws nothing whatever it is called with, but for what may be missing of
    /// what `run` gives it.
    fn is_quiet_function(
        &mut self,
        callee: Node,
        run: &Run<'_>,
        call: Option<Node>,
        within: &Within,
    ) -> bool {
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
            || within.iter().len() > CALLS
        {
            return false;
        }
        let given = match *run {
            Run::With(arguments) => self.given_by_call(function, arguments, within),
            Run::Over(list) => Given::each(self.lacks_of_elements_given(list, within)),
        };
        let thrower = self.writers.thrower;
        if self.is_quiet_run((function, given), None, &within.of_any()) {
            return true;
        }
        // (What it reads may be there by what is told before this call alone.)
        let is_quiet = call
            .and_then(|call| {
                self.where_told(function, call, within, |rules, call| {
                    rules.is_quiet_run((function, given), Some(call), within)
                })
            })
            .unwrap_or(false);
        if is_quiet {
            self.writers.thrower = thrower;
        }
        is_quiet
    }

    /// [`Self::is_quiet_function`], of `function` where `call` runs it; of each call, where none
    /// is told.
    fn is_quiet_run(
        &mut self,
        (function, given): (Node, Given),
        call: Option<Node>,
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        let mut functions: Vec<(Node, Given)> = within.iter().copied().collect();
        functions.push((function, given));
        let run = within.running(ast, functions, call);
        // (One written in a function that is given what may be missing reads that.)
        let is_known_alone = run.runs.is_empty()
            && within.iter().all(|&(one, given)| {
                given.is_there() || !is_node_descendant_of(ast, function, one)
            });
        if is_known_alone && self.writers.quiet.contains(&(function, given)) {
            return true;
        }
        let is_quiet = self.throws_nothing(function.body(ast), &run);
        // (That it throws nothing is so whoever calls it so; what may throw
        // ends the question.)
        if is_quiet && is_known_alone {
            self.writers.quiet.insert((function, given));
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

    fn are_texts_or_numbers(&mut self, nodes: [Node; 2]) -> bool {
        nodes
            .into_iter()
            .all(|node| self.is_number_value(node) || self.is_string_value(node))
    }

    /// Whether each element of the array `of` is a primitive.
    fn are_elements_primitive(&mut self, of: Node) -> bool {
        let elements = self.type_of(of).and_then(|list| self.elements_of(list));
        elements.is_some_and(|(_, of_all)| {
            self.parts_of(of_all, TypeFlags::UNION)
                .into_iter()
                .all(|part| self.checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE))
        })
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

    pub(super) fn is_number_value(&mut self, node: Node) -> bool {
        self.is_all(node, |rules, part| {
            let flags = rules.checker.ty(part).flags;
            flags.intersects(TypeFlags::NUMBER_LIKE)
        })
    }

    pub(super) fn is_string_value(&mut self, node: Node) -> bool {
        self.is_all(node, |rules, part| {
            let flags = rules.checker.ty(part).flags;
            flags.intersects(TypeFlags::STRING_LIKE)
        })
    }
}
