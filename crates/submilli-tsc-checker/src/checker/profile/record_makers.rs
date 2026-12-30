//! Which `Object.assign` made the value that a name holds (I-2577, I-2697), and
//! for which names, told by the program's text: what `record_uses` starts from.
//!
//! A name holds what it is initialized with and, of a `let`, what each
//! assignment gives it: the value of a call onto a literal, that of another
//! name, a copy `{ ...r }`, a choice of such, or what a function of the program
//! returns. What a key writes through the name goes to any of them, so each is
//! known or none is.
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

use super::functions_called::{is_name_alone, is_of_an_own_statement, parameters_given};
use super::held_arrays::is_null_or_undefined_expression;
use super::record_uses::lone_spread;
use super::written_records::Steps;
use crate::prelude::*;

/// What a name may hold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Makers {
    /// The names that each value was made for: every other name that holds one
    /// has it from one of them.
    pub(super) made: Vec<SymbolId>,
    /// The expressions that make the values: each call that is no copy's, and each
    /// copy. What is around one may give the value to another too (`const r =
    /// (kept = Object.assign(…))`, `const r = keep(Object.assign(…))`).
    pub(super) values: Vec<Node>,
    /// The constant of the literal that a call wrote onto, where it has a name.
    pub(super) target: Option<SymbolId>,
    /// The calls that the values, or what they are copies of, come of: values of
    /// one call have the same members, of the same types.
    calls: Vec<Origin>,
}

/// What a value, or the one that it is a copy of, comes of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Call(Node),
    /// What this copy, or the one that this call gives, is of is not told.
    Copy(Node),
}

impl Makers {
    /// Whether what a key writes to one of the values is of the members' types
    /// of each: they come of one call, or are all made for one name, whose own
    /// type is each one's, and no other name has a literal's.
    fn are_alike(&self) -> bool {
        self.calls.len() == 1 || self.made.len() == 1 && self.target.is_none()
    }

    /// Whether the values are of the type of those of `other`: they come of one
    /// call, or of the calls that one name is given.
    pub(super) fn are_of_the_type_of(&self, other: &Self) -> bool {
        self.calls == other.calls
            && (self.calls.len() == 1 || self.made == other.made && self.are_alike())
    }

    /// Whether each value is one of `other`, or of the calls that those come of:
    /// a key read by its own type is of the members' types too.
    pub(super) fn are_among(&self, other: &Self) -> bool {
        !self.calls.is_empty() && self.calls.iter().all(|call| other.calls.contains(call))
    }

    fn come_of(&mut self, origin: Origin) {
        if !self.calls.contains(&origin) {
            self.calls.push(origin);
        }
    }

    /// Notes that `value` makes a value that `name` holds, if it has one.
    fn made_for(&mut self, name: Option<SymbolId>, value: Node) {
        self.values.push(value);
        if let Some(name) = name
            && !self.made.contains(&name)
        {
            self.made.push(name);
        }
    }
}

/// An expression whose value is looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Part {
    value: Node,
    /// The name that holds it, if any does yet.
    holder: Option<SymbolId>,
    /// Where it is copied, the copy.
    copy: Option<Node>,
    /// The call that it is given by, where each call of the function may give a
    /// type of its own.
    given_by: Option<Node>,
}

impl Part {
    /// The name that holds the value, where its type is each value's of the name:
    /// not one of a function that each call may give another.
    fn name(self) -> Option<SymbolId> {
        self.holder.filter(|_| self.given_by.is_none())
    }
}

impl Checker<'_> {
    /// What the name `symbol` may hold, where each value is known and a key may
    /// write one as another.
    pub(super) fn makers_of(&mut self, symbol: SymbolId, steps: &mut Steps) -> Option<Makers> {
        let values = self.values_of_a_variable(symbol, steps)?;
        let parts = values.into_iter().map(|value| Part {
            value,
            holder: Some(symbol),
            copy: None,
            given_by: None,
        });
        let found = self.makers_of_parts(parts.collect(), steps)?;
        found.are_alike().then_some(found)
    }

    /// What the expression `value`, which no name holds yet, may be of.
    pub(super) fn makers_of_value(&mut self, value: Node, steps: &mut Steps) -> Option<Makers> {
        let part = Part {
            value,
            holder: None,
            copy: None,
            given_by: None,
        };
        self.makers_of_parts(vec![part], steps)
    }

    /// Whether an `Object.assign` made what the expression `value` is, by the text.
    pub(super) fn is_a_made_value(&mut self, value: Node) -> bool {
        self.makers_of_value(value, &mut Steps::default()).is_some()
    }

    fn makers_of_parts(&mut self, parts: Vec<Part>, steps: &mut Steps) -> Option<Makers> {
        let mut found = Makers::default();
        let mut seen = FxHashSet::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut pending = parts;
        while let Some(part) = pending.pop() {
            if !steps.step() {
                return None;
            }
            if !seen.insert(part) {
                continue;
            }
            match (self.read_part(part, &mut found, steps), part.copy) {
                (Some(parts), _) => pending.extend(parts),
                (None, Some(copy)) => {
                    found.come_of(Origin::Copy(part.given_by.unwrap_or(copy)));
                }
                (None, None) => return None,
            }
        }
        Some(found)
    }

    /// Reads `part` into `found`: the parts that it is of, where it is known.
    fn read_part(
        &mut self,
        part: Part,
        found: &mut Makers,
        steps: &mut Steps,
    ) -> Option<Vec<Part>> {
        let ast = self.ast;
        let of = |value: Node| Part { value, ..part };
        let value = part.value;
        if is_null_or_undefined_expression(ast, value) {
            return Some(Vec::new());
        }
        match value.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => Some(vec![of(value.expression(ast))]),
            SyntaxKind::ConditionalExpression => {
                Some(vec![of(value.when_true(ast)), of(value.when_false(ast))])
            }
            SyntaxKind::BinaryExpression => match value.operator_token(ast).kind(ast) {
                SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken => {
                    Some(vec![of(value.left(ast)), of(value.right(ast))])
                }
                SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::CommaToken
                | SyntaxKind::EqualsToken => Some(vec![of(value.right(ast))]),
                _ => None,
            },
            SyntaxKind::Identifier => {
                let holder = self.get_resolved_symbol(value);
                let values = self.values_of_a_variable(holder, steps)?;
                let parts = values.into_iter().map(|value| Part {
                    value,
                    holder: Some(holder),
                    ..part
                });
                Some(parts.collect())
            }
            SyntaxKind::ObjectLiteralExpression => {
                let copied = lone_spread(ast, value)?;
                if part.copy.is_none() {
                    found.made_for(part.name(), value);
                }
                Some(vec![Part {
                    value: copied,
                    copy: part.copy.or(Some(value)),
                    ..part
                }])
            }
            SyntaxKind::CallExpression if self.is_call_of_object_assign(value) => {
                self.read_target(part, found)?;
                Some(Vec::new())
            }
            SyntaxKind::CallExpression => {
                let (given, is_of_the_call) = self.value_of_a_call(value)?;
                let given_by = part.given_by.or(is_of_the_call.then_some(value));
                Some(vec![Part {
                    value: given,
                    given_by,
                    ..part
                }])
            }
            _ => None,
        }
    }

    /// Reads the call of `Object.assign` that `part` is into `found`, where it
    /// writes onto a literal.
    fn read_target(&mut self, part: Part, found: &mut Makers) -> Option<()> {
        let ast = self.ast;
        let target = part.value.arguments(ast).iter().next()?;
        let target = skip_parentheses(ast, target);
        let named = match target.kind(ast) {
            SyntaxKind::ObjectLiteralExpression => None,
            SyntaxKind::Identifier => {
                let target = self.get_resolved_symbol(target);
                let literal = self.initializer_of_a_name(target)?;
                (self.is_constant_variable(target)
                    && literal.kind(ast) == SyntaxKind::ObjectLiteralExpression)
                    .then_some(Some(target))?
            }
            _ => return None,
        };
        found.come_of(Origin::Call(part.given_by.unwrap_or(part.value)));
        if part.copy.is_none() {
            found.made_for(part.name(), part.value);
            found.target = found.target.or(named);
        }
        Some(())
    }

    /// What the call `call` of a function or a method of the program that is
    /// known gives: what the function returns, by its one `return` and of no
    /// written type, or the argument that it gives back; and whether the type may be
    /// another at each call, by a type parameter of the function or of its class.
    pub(super) fn value_of_a_call(&mut self, call: Node) -> Option<(Node, bool)> {
        let ast = self.ast;
        let function = self.function_of_a_callee(call.expression(ast))?;
        let returned = self.returned_alone(function)?;
        if returned.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.get_resolved_symbol(returned);
            let parameter = self.sym(symbol).value_declaration;
            if parameter.is_some() && parameter.kind(ast) == SyntaxKind::Parameter {
                if parameter.parent(ast) != function
                    || call.type_arguments(ast).iter().next().is_some()
                    || !self.gives_back_its_own_type(function, parameter)
                {
                    return None;
                }
                let parameters = parameters_given(ast, function);
                let at = parameters.iter().position(|&each| each == parameter)?;
                let mut before = call.arguments(ast).iter();
                let argument = before.nth(at)?;
                let mut all = call.arguments(ast).iter();
                let is_spread = all.any(|each| each.kind(ast) == SyntaxKind::SpreadElement);
                return (!is_spread).then_some((argument, false));
            }
        }
        let is_of_the_call = function.type_parameters(ast).iter().next().is_some()
            || function.kind(ast) == SyntaxKind::MethodDeclaration;
        let is_inferred = function.type_(ast).is_nil();
        is_inferred.then_some((returned, is_of_the_call))
    }

    /// The values that the variable `symbol` may hold, where its type is that of
    /// the first: no type is written and nothing exports it.
    pub(super) fn values_of_a_variable(
        &mut self,
        symbol: SymbolId,
        steps: &mut Steps,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut values = vec![self.initializer_of_a_name(symbol)?];
        if self.is_constant_variable(symbol) {
            return Some(values);
        }
        let declaration = self.sym(symbol).value_declaration;
        // (Wherever it is: a `for` header writes one too.)
        for node in self.uses_of(symbol, declaration, steps)? {
            if is_assignment_target(ast, node) {
                let target = walk_up_parenthesized_expressions(ast, node.parent(ast));
                let is_assigned = target.kind(ast) == SyntaxKind::BinaryExpression
                    && target.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && skip_parentheses(ast, target.left(ast)) == node;
                values.push(is_assigned.then(|| target.right(ast))?);
            }
        }
        Some(values)
    }

    /// What the variable `symbol`, of no written type and no export, is
    /// initialized with.
    pub(super) fn initializer_of_a_name(&mut self, symbol: SymbolId) -> Option<Node> {
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
            || declaration.type_(ast).is_some()
            || !is_of_an_own_statement(ast, declaration)
        {
            return None;
        }
        let value = declaration.initializer(ast);
        value.is_some().then(|| skip_parentheses(ast, value))
    }

    /// Whether `call` is of the library's `Object.assign`.
    pub(super) fn is_call_of_object_assign(&mut self, call: Node) -> bool {
        match self.recorded_signature(call) {
            Some(signature) => self.is_object_assign(signature),
            None => self.is_call_of_the_library(call, &[("Object", "assign")]),
        }
    }
}
