//! Where the value of an `Object.assign` with a `Record` goes (I-2577, D-1629):
//! whether anyone reads it by TypeScript's signature.
//!
//! The value holds the call's named members too, and its signature is the
//! `Record`'s, `[key: string]: number` (row `object-assign-record-source`,
//! O-596). A key read of the call's own type is of the members' types as well;
//! one by a `Record<string, number>` that the value is given to is a `number`.
//! So a value may take what a key read gives (`r[j] = r[k]`, `written_records`)
//! where each of its uses is one of these:
//!
//! - a read or write of a named member, or by a key of which the type is no
//!   literal's, where the value is of the call's own type;
//! - one that reads no member by a type: a list of it, `in`, `typeof`, a
//!   comparison;
//! - a constant, a copy `{ ...r }`, a parameter of a function of the program or
//!   what one returns, whose every use is followed in turn.
//!
//! The uses are told by the text alone: what is not one of these forms is a use
//! that may read the value by its type.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::written_records::NODES_OF_A_SCOPE;
use crate::prelude::*;

/// The functions of the library that list a value and read none of its members
/// by a type.
const LISTS: [(&str, &str); 7] = [
    ("Object", "keys"),
    ("Object", "hasOwn"),
    ("JSON", "stringify"),
    ("console", "log"),
    ("console", "error"),
    ("console", "warn"),
    ("console", "info"),
];

/// How a name or an expression that holds the value reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Holding {
    /// By the call's own type: a key read is of the members' types too.
    Itself,
    /// By the type of the literal that the call wrote onto: its own members.
    Target,
    /// By a type that is written, of which no member may be read.
    AsWritten,
}

/// What is still to be followed.
#[derive(Default)]
struct Walk {
    /// The constant that the value was made for, and that of the literal that it
    /// was made of: every name that holds it has the members of one of them, and
    /// their types are known where the value is written.
    made: SymbolId,
    target: SymbolId,
    /// The names whose uses are to be looked for, each with how it holds the
    /// value, and those that were pushed.
    pending: Vec<(SymbolId, Holding)>,
    seen: FxHashSet<(SymbolId, Holding)>,
    /// The functions that return the value, each with how its calls hold it.
    returning: Vec<(SymbolId, Holding)>,
    returned: FxHashSet<(SymbolId, Holding)>,
    /// The keys that a test may narrow.
    keys: FxHashSet<SymbolId>,
    /// The nodes that were read, [`NODES_OF_A_SCOPE`] at most.
    steps: usize,
}

impl Walk {
    fn step(&mut self) -> bool {
        self.steps = self.steps.saturating_add(1);
        self.steps <= NODES_OF_A_SCOPE
    }

    fn follow(&mut self, symbol: SymbolId, holding: Holding) {
        if self.seen.insert((symbol, holding)) {
            self.pending.push((symbol, holding));
        }
    }

    fn follow_calls(&mut self, function: SymbolId, holding: Holding) {
        if self.returned.insert((function, holding)) {
            self.returning.push((function, holding));
        }
    }
}

impl Checker<'_> {
    /// Whether the identifier `node` names a constant that holds what an
    /// `Object.assign` made of a literal, or a copy of it, and whose value no
    /// one reads by TypeScript's signature. Found once for each value.
    pub(super) fn is_read_by_keys_alone(&mut self, node: Node) -> bool {
        let symbol = self.get_resolved_symbol(node);
        let Some((made, target)) = self.maker_of(symbol) else {
            return false;
        };
        let known = &self.typed_facts.object_assign.read_by_keys_alone;
        if let Some(&known) = known.get(&made) {
            return known;
        }
        let mut walk = Walk {
            made,
            target: target.unwrap_or_default(),
            ..Walk::default()
        };
        walk.follow(made, Holding::Itself);
        if let Some(target) = target {
            walk.follow(target, Holding::Target);
        }
        let is_alone = self.are_uses_by_keys(&mut walk);
        let known = &mut self.typed_facts.object_assign.read_by_keys_alone;
        known.insert(made, is_alone);
        is_alone
    }

    /// The constant that the value of the constant `symbol` was made for, by an
    /// `Object.assign` onto a literal or a copy of one's value, with the
    /// constant of that literal where it has a name of its own.
    fn maker_of(&mut self, symbol: SymbolId) -> Option<(SymbolId, Option<SymbolId>)> {
        let ast = self.ast;
        let mut made = symbol;
        let mut seen = FxHashSet::default();
        while seen.insert(made) {
            let value = self.initializer_of_constant(made)?;
            match value.kind(ast) {
                SyntaxKind::Identifier => made = self.get_resolved_symbol(value),
                SyntaxKind::ObjectLiteralExpression => {
                    return lone_spread(ast, value).map(|_| (made, None));
                }
                SyntaxKind::CallExpression => {
                    // (Or what a function of the program returns.)
                    if value.expression(ast).kind(ast) == SyntaxKind::Identifier {
                        let callee = self.get_resolved_symbol(value.expression(ast));
                        let function = self.function_of_a_name(callee)?;
                        let returned = self.returned_alone(function)?;
                        if returned.kind(ast) != SyntaxKind::Identifier {
                            return None;
                        }
                        made = self.get_resolved_symbol(returned);
                        continue;
                    }
                    let signature = self.recorded_signature(value)?;
                    if !self.is_object_assign(signature) {
                        return None;
                    }
                    let target = value.arguments(ast).iter().next()?;
                    let target = skip_parentheses(ast, target);
                    if target.kind(ast) == SyntaxKind::ObjectLiteralExpression {
                        return Some((made, None));
                    }
                    if target.kind(ast) != SyntaxKind::Identifier {
                        return None;
                    }
                    let target = self.get_resolved_symbol(target);
                    let literal = self.initializer_of_constant(target)?;
                    let is_literal = literal.kind(ast) == SyntaxKind::ObjectLiteralExpression;
                    return is_literal.then_some((made, Some(target)));
                }
                _ => return None,
            }
        }
        None
    }

    /// [`only_returned`], found once for each function.
    fn returned_alone(&mut self, function: Node) -> Option<Node> {
        let known = &self.typed_facts.object_assign.returned_alone;
        if let Some(&known) = known.get(&function) {
            return known;
        }
        let returned = only_returned(self.ast, function, &mut Walk::default());
        let known = &mut self.typed_facts.object_assign.returned_alone;
        known.insert(function, returned);
        returned
    }

    /// What the constant `symbol`, of no written type and no export, is
    /// initialized with.
    fn initializer_of_constant(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
            || declaration.type_(ast).is_some()
            || !self.is_constant_variable(symbol)
        {
            return None;
        }
        let statement = declaration.parent(ast).parent(ast);
        let value = declaration.initializer(ast);
        let is_own = statement.kind(ast) == SyntaxKind::VariableStatement
            && !has_syntactic_modifier(ast, statement, ModifierFlags::EXPORT)
            && value.is_some();
        is_own.then(|| skip_parentheses(ast, value))
    }

    /// Whether no use that `walk` comes to reads the value by a signature.
    fn are_uses_by_keys(&mut self, walk: &mut Walk) -> bool {
        loop {
            let is_followed = if let Some((symbol, holding)) = walk.pending.pop() {
                self.are_uses_of_a_name(symbol, holding, walk)
            } else if let Some((function, holding)) = walk.returning.pop() {
                self.are_uses_of_calls(function, holding, walk)
            } else {
                return true;
            };
            if !is_followed {
                return false;
            }
        }
    }

    /// The uses of the variable or the parameter `symbol`, in the block that
    /// declares it. (One of another variable of the name counts as its own.)
    fn are_uses_of_a_name(&mut self, symbol: SymbolId, holding: Holding, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        let Some(uses) = uses_of_a_name(ast, declaration, walk) else {
            return false;
        };
        uses.into_iter()
            .all(|node| self.is_followed(node, (symbol, holding), walk))
    }

    /// The uses of the function `symbol`, which returns the value: each a call,
    /// whose own value is followed.
    fn are_uses_of_calls(&mut self, symbol: SymbolId, holding: Holding, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        let Some(uses) = uses_of_a_name(ast, declaration, walk) else {
            return false;
        };
        uses.into_iter().all(|node| {
            let call = node.parent(ast);
            call.kind(ast) == SyntaxKind::CallExpression
                && call.expression(ast) == node
                && self.is_followed(call, (SymbolId::NIL, holding), walk)
        })
    }

    /// Whether the expression `node`, which holds the value as `holding` (of the
    /// name `symbol`, if it is one), is used in none but the ways of the module
    /// documentation; `walk` is given the names that hold it from here.
    fn is_followed(
        &mut self,
        node: Node,
        (symbol, holding): (SymbolId, Holding),
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let mut node = node;
        while node.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            node = node.parent(ast);
        }
        let around = node.parent(ast);
        match around.kind(ast) {
            SyntaxKind::PropertyAccessExpression if around.expression(ast) == node => {
                let whole = match holding {
                    Holding::Itself => walk.made,
                    Holding::Target => walk.target,
                    Holding::AsWritten => return false,
                };
                symbol.is_some() && self.is_a_member_of(whole, around.name(ast))
            }
            SyntaxKind::PropertyAccessExpression => true,
            SyntaxKind::PropertyAssignment => around.name(ast) == node,
            SyntaxKind::ElementAccessExpression => {
                holding == Holding::Itself
                    && around.expression(ast) == node
                    && self.is_key_of_no_literal(around.argument_expression(ast), &mut walk.keys)
            }
            SyntaxKind::ForInStatement => around.expression(ast) == node,
            SyntaxKind::TypeOfExpression | SyntaxKind::ExpressionStatement => true,
            SyntaxKind::BinaryExpression => match around.operator_token(ast).kind(ast) {
                SyntaxKind::InKeyword => around.right(ast) == node,
                SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::ExclamationEqualsEqualsToken => {
                    true
                }
                _ => false,
            },
            SyntaxKind::VariableDeclaration => {
                around.initializer(ast) == node
                    && self.is_followed_to_a_constant(around, holding, walk)
            }
            SyntaxKind::SpreadAssignment => {
                let copy = around.parent(ast);
                holding != Holding::Target
                    && lone_spread(ast, copy).is_some()
                    && self.is_followed(copy, (SymbolId::NIL, holding), walk)
            }
            SyntaxKind::CallExpression if around.expression(ast) != node => {
                self.is_call_of_a_list(around)
                    || holding == Holding::Target && self.is_the_call_onto(around, node, walk)
                    || self.is_followed_to_a_parameter(around, node, walk)
            }
            SyntaxKind::ReturnStatement | SyntaxKind::ArrowFunction => {
                self.is_followed_to_the_calls(around, holding, walk)
            }
            _ => false,
        }
    }

    /// Whether `name` is a member that the type of the constant `symbol` names,
    /// one whose type is known. (The type of a name that is followed may be the
    /// one being inferred: `const s = f(r[j] = 1)` of an `f` that returns `r`.)
    fn is_a_member_of(&mut self, symbol: SymbolId, name: Node) -> bool {
        let ty = self.get_type_of_symbol(symbol);
        let name = name.text_name(self.ast);
        self.get_property_of_type(ty, &name).is_some()
    }

    /// Whether `declaration`, which is initialized with the value, declares a
    /// constant that is not exported: `walk` is given its name.
    fn is_followed_to_a_constant(
        &mut self,
        declaration: Node,
        holding: Holding,
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let statement = declaration.parent(ast).parent(ast);
        let symbol = self.get_symbol_of_declaration(declaration);
        if symbol.is_nil()
            || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
            || !self.is_constant_variable(symbol)
            || statement.kind(ast) != SyntaxKind::VariableStatement
            || has_syntactic_modifier(ast, statement, ModifierFlags::EXPORT)
        {
            return false;
        }
        let is_written = declaration.type_(ast).is_some();
        let holding = if is_written {
            Holding::AsWritten
        } else {
            holding
        };
        walk.follow(symbol, holding);
        true
    }

    /// Whether the call `call` writes onto its argument `node` and gives the
    /// value to the constant that `walk` follows: each other call onto the
    /// literal gives it a type that is not followed.
    fn is_the_call_onto(&mut self, call: Node, node: Node, walk: &Walk) -> bool {
        let ast = self.ast;
        let around = walk_up_parenthesized_expressions(ast, call.parent(ast));
        call.arguments(ast).iter().next() == Some(node)
            && around.kind(ast) == SyntaxKind::VariableDeclaration
            && {
                let made = self.get_symbol_of_declaration(around);
                walk.seen.contains(&(made, Holding::Itself))
            }
    }

    /// Whether the argument `node` of the call `call` is given to a parameter of
    /// a function of the program that is known by its name: `walk` is given it.
    fn is_followed_to_a_parameter(&mut self, call: Node, node: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let callee = call.expression(ast);
        if callee.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.get_resolved_symbol(callee);
        let Some(function) = self.function_of_a_name(symbol) else {
            return false;
        };
        let mut parameters = function.parameters(ast).iter();
        for argument in call.arguments(ast).iter() {
            let Some(parameter) = parameters.next() else {
                return false;
            };
            if argument.kind(ast) == SyntaxKind::SpreadElement
                || has_dot_dot_dot_token(ast, parameter)
            {
                return false;
            }
            if argument == node {
                let symbol = self.get_symbol_of_declaration(parameter);
                let is_named = parameter.name(ast).kind(ast) == SyntaxKind::Identifier;
                if is_named && symbol.is_some() {
                    walk.follow(symbol, Holding::AsWritten);
                }
                return is_named && symbol.is_some();
            }
        }
        false
    }

    /// Whether `returning`, a `return` of the value or an arrow function whose
    /// body it is, is the only one of a function that is known by its name:
    /// `walk` is given it.
    fn is_followed_to_the_calls(
        &mut self,
        returning: Node,
        holding: Holding,
        walk: &mut Walk,
    ) -> bool {
        let ast = self.ast;
        let function = if returning.kind(ast) == SyntaxKind::ReturnStatement {
            get_containing_function(ast, returning)
        } else {
            returning
        };
        if function.is_nil() || get_function_flags(ast, function) != FunctionFlags::NORMAL {
            return false;
        }
        let name = if function.kind(ast) == SyntaxKind::FunctionDeclaration {
            function
        } else {
            walk_up_parenthesized_expressions(ast, function.parent(ast))
        };
        let is_named = matches!(
            name.kind(ast),
            SyntaxKind::FunctionDeclaration | SyntaxKind::VariableDeclaration
        );
        if !is_named || name.name(ast).is_nil() {
            return false;
        }
        let symbol = self.get_symbol_of_declaration(name);
        // (The host calls `main`, and reads what it returns by its type.)
        if symbol.is_nil()
            || name.name(ast).text(ast) == "main"
            || self.function_of_a_name(symbol) != Some(function)
            || only_returned(ast, function, walk).is_none()
        {
            return false;
        }
        let is_written = function.type_(ast).is_some() || name.type_(ast).is_some();
        let holding = if is_written {
            Holding::AsWritten
        } else {
            holding
        };
        walk.follow_calls(symbol, holding);
        // (A function expression's own name, which its body may call.)
        if function.kind(ast) == SyntaxKind::FunctionExpression && function.name(ast).is_some() {
            let own = self.get_symbol_of_declaration(function);
            walk.follow_calls(own, holding);
        }
        true
    }

    /// The function that each call of the name `symbol` runs: a declaration's
    /// with a body and no overload, or the one that a constant is initialized
    /// with; not exported.
    fn function_of_a_name(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        let found = self.sym(symbol);
        let (declaration, count) = (found.value_declaration, found.declarations.len());
        if declaration.is_nil() || count != 1 {
            return None;
        }
        if declaration.kind(ast) == SyntaxKind::FunctionDeclaration {
            let is_own = declaration.body(ast).is_some()
                && !has_syntactic_modifier(ast, declaration, ModifierFlags::EXPORT);
            return is_own.then_some(declaration);
        }
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || !self.is_constant_variable(symbol)
        {
            return None;
        }
        let statement = declaration.parent(ast).parent(ast);
        let value = declaration.initializer(ast);
        if statement.kind(ast) != SyntaxKind::VariableStatement
            || has_syntactic_modifier(ast, statement, ModifierFlags::EXPORT)
            || value.is_nil()
        {
            return None;
        }
        let value = skip_parentheses(ast, value);
        let is_function = matches!(
            value.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        );
        is_function.then_some(value)
    }

    /// Whether the call `node` is of a function of the library that lists its
    /// arguments ([`LISTS`]).
    fn is_call_of_a_list(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let callee = node.expression(ast);
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            || callee.expression(ast).kind(ast) != SyntaxKind::Identifier
        {
            return false;
        }
        let object = callee.expression(ast);
        let named = (object.text(ast), callee.name(ast).text(ast));
        LISTS.contains(&named) && {
            let symbol = self.get_resolved_symbol(object);
            self.is_declared_by_prelude(symbol)
        }
    }
}

/// What the object literal `node` copies, where it is `{ ...value }`.
fn lone_spread(ast: &Ast, node: Node) -> Option<Node> {
    if node.kind(ast) != SyntaxKind::ObjectLiteralExpression {
        return None;
    }
    let mut members = node.properties(ast).iter();
    let spread = members.next()?;
    let is_lone = members.next().is_none() && spread.kind(ast) == SyntaxKind::SpreadAssignment;
    is_lone.then(|| spread.expression(ast))
}

/// The identifiers of the name of `declaration`, a variable's, a parameter's or
/// a function's, in the block that declares it, but its own; none where a
/// function reads its parameters by `arguments`, or `walk` has read too much.
fn uses_of_a_name(ast: &Ast, declaration: Node, walk: &mut Walk) -> Option<Vec<Node>> {
    let name = declaration.name(ast);
    let text = name.text_name(ast);
    let is_parameter = declaration.kind(ast) == SyntaxKind::Parameter;
    // (Of a `case`, every clause: a function of another may read it.)
    let scope = if is_parameter {
        declaration.parent(ast)
    } else {
        get_enclosing_block_scope_container(ast, declaration)
    };
    if scope.is_nil() {
        return None;
    }
    let mut found = Vec::new();
    // An explicit stack: a source nests as deep as the parser allows.
    let mut pending = vec![scope];
    while let Some(node) = pending.pop() {
        if !walk.step() {
            return None;
        }
        if node.kind(ast) == SyntaxKind::Identifier && node != name {
            let read = node.text_name(ast);
            if is_parameter && node.text(ast) == "arguments" {
                return None;
            }
            if read == text {
                found.push(node);
            }
        }
        node.for_each_child(ast, |child| {
            pending.push(child);
            false
        });
    }
    Some(found)
}

/// What the function `function` returns, where it is by one `return` alone, or
/// an arrow function's body.
fn only_returned(ast: &Ast, function: Node, walk: &mut Walk) -> Option<Node> {
    let body = function.body(ast);
    if body.is_nil() {
        return None;
    }
    if body.kind(ast) != SyntaxKind::Block {
        return Some(skip_parentheses(ast, body));
    }
    let mut found = None;
    let mut pending = vec![body];
    while let Some(node) = pending.pop() {
        if !walk.step() {
            return None;
        }
        if node.kind(ast) == SyntaxKind::ReturnStatement
            && (node.expression(ast).is_nil() || found.replace(node.expression(ast)).is_some())
        {
            return None;
        }
        node.for_each_child(ast, |child| {
            if !is_function_like(ast, child) {
                pending.push(child);
            }
            false
        });
    }
    found.map(|value| skip_parentheses(ast, value))
}
