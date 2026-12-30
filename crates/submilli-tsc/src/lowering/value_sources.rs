//! Where a value comes from, for the refusals beside an error (INT-117,
//! D-1599): the part of a literal that a place of a pattern takes, and whether
//! the `any` a value is of is an error's result (that of a call of a function
//! an error is in, `f(1)`, a name of no type), which is whatever the fix makes
//! it. Any other, one written (`c: any`, a parameter of no type) or one whose
//! source is not found, is taken for an `unknown` once the error is fixed: a
//! class beside it is not refused.
//!
//! What it does not own: what a refusal beside such a value covers
//! (`classes`, `patterns`, `script`), and the parts the covering walk links
//! ([`covering`](super::covering)).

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

use submilli_front_end::compiler_error::CompilerFailure;

use crate::ast::{Ast, skip_parentheses};
use crate::prelude::{CheckMode, Checker, Node, SyntaxKind, TypeFlags, TypeId};
use rustc_hash::FxHashSet;

use super::covering::{literal_value, static_key, taken_value, value_declaration};
use super::script::Lowerer;

/// The most values one is followed to ([`Lowerer::is_result_of_error`]), past
/// which its source is not found.
const MAX_SOURCES: usize = 1 << 8;

/// The most nodes of a written type asked whether it takes a value's type
/// ([`Lowerer::asks_a_value`]).
const MAX_WRITTEN_NODES: usize = 1 << 10;

/// A step from a pattern to what one of its places takes of its value.
#[derive(Clone)]
pub(super) enum Taken {
    /// The property of the key.
    Key(String),
    /// The element at the index.
    Index(usize),
}

/// What the literal `value` gives the place `step` names: `None` where it is no
/// literal, or writes the place none it can tell (past a spread, of a computed
/// key).
fn part_at(ast: &Ast, value: Node, step: &Taken) -> Option<Node> {
    match (value.kind(ast), step) {
        (SyntaxKind::ArrayLiteralExpression, Taken::Index(index)) => {
            let mut before = value.elements(ast).iter().take(index.saturating_add(1));
            if before.any(|element| element.kind(ast) == SyntaxKind::SpreadElement) {
                return None;
            }
            value.elements(ast).iter().nth(*index)
        }
        (SyntaxKind::ObjectLiteralExpression, Taken::Key(key)) => {
            // (The last one writes it, a spread literal's among them; one that
            // may, at a computed key or in another spread, hides which.)
            let mut pending: Vec<Node> = value.properties(ast).iter().collect();
            while let Some(property) = pending.pop() {
                if property.kind(ast) == SyntaxKind::SpreadAssignment {
                    let spread = literal_value(ast, property.expression(ast));
                    if spread.kind(ast) != SyntaxKind::ObjectLiteralExpression {
                        return None;
                    }
                    pending.extend(spread.properties(ast).iter());
                } else if static_key(ast, property.name(ast))? == *key {
                    return (property.kind(ast) == SyntaxKind::PropertyAssignment)
                        .then(|| property.initializer(ast));
                }
            }
            None
        }
        _ => None,
    }
}

/// What the assignment `assignment` gives the name `target` in its pattern:
/// the part of the literal it takes apart, as deep as it is one, or the whole
/// of a value that is none.
pub(super) fn taken_of_assignment(
    ast: &Ast,
    checker: &Checker<'_>,
    assignment: Node,
    target: Node,
) -> Node {
    let mut steps = Vec::new();
    let mut place = target;
    let pattern = assignment.left(ast);
    // Up the source: bounded by its size.
    while place != pattern {
        let around = place.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                let Some(index) = around.elements(ast).iter().position(|at| at == place) else {
                    return assignment.right(ast);
                };
                steps.push(Taken::Index(index));
            }
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                let Some(key) = static_key(ast, around.name(ast)) else {
                    return assignment.right(ast);
                };
                steps.push(Taken::Key(key));
            }
            SyntaxKind::ParenthesizedExpression | SyntaxKind::ObjectLiteralExpression => {}
            // (A default, whose place is of it too, or a rest.)
            _ => return assignment.right(ast),
        }
        place = around;
    }
    let mut value = assignment.right(ast);
    while let Some(step) = steps.pop() {
        match part_at(ast, taken_value(ast, checker, value), &step) {
            Some(part) => value = part,
            None => break,
        }
    }
    value
}

impl Lowerer<'_, '_> {
    /// Whether the value `node`, a part of an operator, is beside one of an
    /// `any` that is no error's result, in it or in an operator around it (`c ||
    /// Map` of a parameter `c` of no type, `o.a ?? Map` of an `a: any`): the
    /// operator is of `unknown` once that is fixed, which takes the type of
    /// `node` in.
    pub(super) fn is_beside_written_any(&mut self, node: Node) -> Result<bool, CompilerFailure> {
        let ast = self.ast;
        let mut part = node;
        // Up the source: bounded by its size.
        loop {
            let around = part.parent(ast);
            let beside = match around.kind(ast) {
                SyntaxKind::ParenthesizedExpression => None,
                SyntaxKind::ConditionalExpression if around.condition(ast) != part => {
                    if around.when_true(ast) == part {
                        Some(around.when_false(ast))
                    } else {
                        Some(around.when_true(ast))
                    }
                }
                SyntaxKind::BinaryExpression => match around.operator_token(ast).kind(ast) {
                    SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken
                        if around.left(ast) == part =>
                    {
                        Some(around.right(ast))
                    }
                    SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::AmpersandAmpersandToken
                        if around.right(ast) == part =>
                    {
                        Some(around.left(ast))
                    }
                    SyntaxKind::CommaToken if around.right(ast) == part => None,
                    _ => return Ok(false),
                },
                _ => return Ok(false),
            };
            if let Some(value) = beside
                && self
                    .expression_facts(skip_parentheses(ast, value))
                    .is_some_and(|facts| self.checker.ty(facts.ty).flags.intersects(TypeFlags::ANY))
                && !self.is_result_of_error(Source::whole(value))?
            {
                return Ok(true);
            }
            part = around;
        }
    }

    /// Whether the `any` that `source` holds is an error's result, each one that
    /// may be of it: of a call of a function whose own result is, of a value of a
    /// name of no type, or of a type taken of such a value (`ReturnType<typeof
    /// f>`). Not one written, nor one whose source is not found within
    /// [`MAX_SOURCES`] values.
    fn is_result_of_error(&mut self, source: Source) -> Result<bool, CompilerFailure> {
        let mut found = false;
        // Each with whether a function returns it.
        let mut pending = vec![(source, false)];
        for _ in 0..MAX_SOURCES {
            let Some((source, returned)) = pending.pop() else {
                return Ok(found);
            };
            let (sources, returned) = match self.origin(source)? {
                Origin::Error => {
                    found = true;
                    continue;
                }
                Origin::Untyped if returned => {
                    found = true;
                    continue;
                }
                Origin::Of(sources) => (sources, returned),
                Origin::Returned(sources) => (sources, true),
                Origin::Untyped | Origin::Other => return Ok(false),
            };
            if pending.len().saturating_add(sources.len()) > MAX_SOURCES {
                return Ok(false);
            }
            pending.extend(sources.into_iter().map(|source| (source, returned)));
        }
        Ok(false)
    }

    /// Where the `any` that the value of `source` holds is of.
    fn origin(&mut self, source: Source) -> Result<Origin, CompilerFailure> {
        let ast = self.ast;
        let Source { value, steps } = source;
        let value = literal_value(ast, value);
        if let Some(ty) = self.expression_facts(value).map(|facts| facts.ty)
            && (super::covering::holds_any(self.checker, ty) == Some(false)
                || super::built_types::is_class_value(self.checker, ty))
        {
            // (Nothing of it is an `any`: of a class, only its members are.)
            return Ok(Origin::Of(Vec::new()));
        }
        Ok(match value.kind(ast) {
            SyntaxKind::NonNullExpression | SyntaxKind::AwaitExpression => {
                Origin::Of(vec![Source {
                    value: value.expression(ast),
                    steps,
                }])
            }
            SyntaxKind::ConditionalExpression => Origin::Of(vec![
                Source {
                    value: value.when_true(ast),
                    steps: steps.clone(),
                },
                Source {
                    value: value.when_false(ast),
                    steps,
                },
            ]),
            SyntaxKind::BinaryExpression => match value.operator_token(ast).kind(ast) {
                SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::AmpersandAmpersandToken => Origin::Of(vec![
                    Source {
                        value: value.left(ast),
                        steps: steps.clone(),
                    },
                    Source {
                        value: value.right(ast),
                        steps,
                    },
                ]),
                SyntaxKind::CommaToken | SyntaxKind::EqualsToken => Origin::Of(vec![Source {
                    value: value.right(ast),
                    steps,
                }]),
                _ => Origin::Other,
            },
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                self.written_origin(value.type_(ast), None)
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                self.call_origin(value, steps)
            }
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
                self.result_origin(value, Vec::new())
            }
            SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression => {
                Origin::Of(literal_sources(ast, value, steps))
            }
            SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => {
                let receiver =
                    (value.kind(ast) != SyntaxKind::Identifier).then(|| value.expression(ast));
                let symbol = self.expression_facts(value).and_then(|facts| facts.symbol);
                let declaration = symbol
                    .filter(|symbol| !symbol.is_nil())
                    .map(|symbol| value_declaration(ast, self.checker, symbol))
                    .filter(|declaration| !declaration.is_nil());
                match (declaration, receiver) {
                    (Some(declaration), _) => self.declared_origin(declaration, receiver, steps)?,
                    // (Of an index signature, a mapped type or an `any`: what is
                    // read of it.)
                    (None, Some(receiver)) => Origin::Of(vec![Source::whole(receiver)]),
                    (None, None) => self.unresolved_origin(value),
                }
            }
            _ => Origin::Other,
        })
    }

    /// [`Self::origin`] of the name `name` that resolves to nothing the check
    /// knows: an error's.
    fn unresolved_origin(&mut self, name: Node) -> Origin {
        let is_error = self
            .expression_facts(name)
            .is_some_and(|facts| self.checker.is_error_type(facts.ty));
        if is_error {
            Origin::Error
        } else {
            Origin::Other
        }
    }

    /// [`Self::origin`] of the call `call`: its written return type's, that of
    /// what makes it for a generic one, or that of what the function returns.
    fn call_origin(&mut self, call: Node, steps: Vec<Taken>) -> Origin {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        let declaration = self
            .resolved_signature(call)
            .map(|signature| self.checker.sig(signature).declaration)
            .filter(|declaration| !declaration.is_nil());
        let Some(declaration) = declaration else {
            // (Of a callee of an `any`.)
            return Origin::Of(vec![Source::whole(callee)]);
        };
        let receiver = matches!(
            callee.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        )
        .then(|| callee.expression(ast));
        let written = declaration.type_(ast);
        // (A generic one that writes none returns its arguments' too.)
        if written.is_nil()
            && call.kind(ast) == SyntaxKind::CallExpression
            && declaration.type_parameters(ast).is_empty()
        {
            return self.result_origin(declaration, steps);
        }
        if !written.is_nil() && !self.names_type_variable(written) {
            return self.written_origin(written, None);
        }
        // (Its type arguments', written, or made of its arguments and its
        // receiver.)
        let arguments: Vec<Node> = call.type_arguments(ast).iter().collect();
        if !arguments.is_empty() {
            return if arguments
                .iter()
                .any(|argument| self.asks_a_value(*argument))
            {
                Origin::Error
            } else {
                Origin::Other
            };
        }
        let mut sources: Vec<Source> = call.arguments(ast).iter().map(Source::whole).collect();
        sources.extend(receiver.map(Source::whole));
        Origin::Of(sources)
    }

    /// [`Self::origin`] of the result of the function `function`: of the values
    /// it returns, or its written type's.
    fn result_origin(&mut self, function: Node, steps: Vec<Taken>) -> Origin {
        let written = function.type_(self.ast);
        if !written.is_nil() {
            return self.written_origin(written, None);
        }
        if function.body(self.ast).is_nil() {
            return Origin::Other;
        }
        let returned = returned_values(self.ast, function);
        returned.map_or(Origin::Other, |values| {
            Origin::Returned(
                values
                    .into_iter()
                    .map(|value| Source {
                        value,
                        steps: steps.clone(),
                    })
                    .collect(),
            )
        })
    }

    /// [`Self::origin`] of what `declaration` declares, read off `receiver`
    /// where it is a member.
    fn declared_origin(
        &mut self,
        declaration: Node,
        receiver: Option<Node>,
        mut steps: Vec<Taken>,
    ) -> Result<Origin, CompilerFailure> {
        let ast = self.ast;
        let mut holder = declaration;
        // Up the source: bounded by its size.
        while holder.kind(ast) == SyntaxKind::BindingElement {
            match taken_by_element(ast, holder) {
                Some(step) => steps.push(step),
                // (A rest, or a computed key's: of the whole.)
                None => steps.clear(),
            }
            holder = holder.parent(ast).parent(ast);
        }
        Ok(match holder.kind(ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature => {
                if !holder.type_(ast).is_nil() {
                    return Ok(self.written_origin(holder.type_(ast), receiver));
                }
                if holder.kind(ast) == SyntaxKind::PropertySignature {
                    return Ok(Origin::Other);
                }
                let value = holder.initializer(ast);
                if !value.is_nil() {
                    return Ok(Origin::Of(vec![Source { value, steps }]));
                }
                if let Some(receiver) = context_receiver(ast, holder) {
                    return Ok(Origin::Of(vec![Source::whole(receiver)]));
                }
                let statement = holder.parent(ast).parent(ast);
                if holder.kind(ast) == SyntaxKind::VariableDeclaration
                    && statement.kind(ast) == SyntaxKind::ForOfStatement
                {
                    return Ok(Origin::Of(vec![Source::whole(statement.expression(ast))]));
                }
                // (A variable of no value is of its assignments.)
                let is_untyped = holder.kind(ast) == SyntaxKind::Parameter
                    && (self.is_error_of_declaration(holder)?
                        || self.is_error_of_declaration(declaration)?);
                if is_untyped {
                    Origin::Untyped
                } else {
                    Origin::Other
                }
            }
            SyntaxKind::PropertyAssignment => Origin::Of(vec![Source {
                value: holder.initializer(ast),
                steps,
            }]),
            _ => Origin::Other,
        })
    }

    /// [`Self::origin`] of what is of the written type `written`, a member of
    /// `receiver` where it is one: that one's where the type names a variable of
    /// the receiver's.
    fn written_origin(&mut self, written: Node, receiver: Option<Node>) -> Origin {
        if written.is_nil() {
            return Origin::Other;
        }
        let ty = self.checker.get_type_from_type_node(written);
        if self.checker.is_error_type(ty) || self.asks_a_value(written) {
            return Origin::Error;
        }
        if let Some(receiver) = receiver
            && self.names_type_variable(written)
        {
            return Origin::Of(vec![Source::whole(receiver)]);
        }
        Origin::Other
    }

    /// Whether an error is at `declaration` or its name: that it writes no
    /// type.
    fn is_error_of_declaration(&self, declaration: Node) -> Result<bool, CompilerFailure> {
        let name = declaration.name(self.ast);
        Ok(self.is_error_at(declaration)? || !name.is_nil() && self.is_error_at(name)?)
    }

    /// Whether the type of the type node `written` holds a type variable.
    fn names_type_variable(&mut self, written: Node) -> bool {
        let ty = self.checker.get_type_from_type_node(written);
        crate::type_parts::holds_part(self.checker, ty, |checker, part| {
            checker.ty(part).flags.intersects(TypeFlags::TYPE_PARAMETER)
        }) != Some(false)
    }

    /// Whether the type node `written`, or what an alias or an interface of the
    /// script it names declares, holds a type query; not where none is found in
    /// [`MAX_WRITTEN_NODES`] nodes.
    fn asks_a_value(&mut self, written: Node) -> bool {
        let ast = self.ast;
        let mut declared: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![written];
        for _ in 0..MAX_WRITTEN_NODES {
            let Some(node) = pending.pop() else {
                return false;
            };
            if node.kind(ast) == SyntaxKind::TypeQuery {
                return true;
            }
            if node.kind(ast) == SyntaxKind::TypeReference {
                let symbol = self.symbol_at(node.type_name(ast));
                if !symbol.is_nil() {
                    let library = &self.library;
                    let named = self.checker.sym(symbol).declarations.iter().copied();
                    // (The script's: no error of its is in another file.)
                    pending.extend(named.filter(|declaration| {
                        matches!(
                            declaration.kind(ast),
                            SyntaxKind::TypeAliasDeclaration | SyntaxKind::InterfaceDeclaration
                        ) && library.file_of(ast, *declaration).is_none()
                            && declared.insert(*declaration)
                    }));
                }
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// Whether what the binding element `element` takes of its value, its
    /// default aside, is of an `any` that is no error's result (`{ a = Map }: {
    /// a?: any }`, `[a = Map]: any[]`), or of a member of a name of no type: the
    /// element is of the type that is once fixed, an `unknown`, and its default
    /// is lowered or refused for itself.
    pub(super) fn is_of_written_error(&mut self, element: Node) -> Result<bool, CompilerFailure> {
        let taken = self.taken_type(element);
        if !taken.is_some_and(|ty| self.checker.ty(ty).flags.intersects(TypeFlags::ANY)) {
            return Ok(false);
        }
        let sources = match self.declared_origin(element, None, Vec::new())? {
            Origin::Error => return Ok(false),
            Origin::Untyped | Origin::Other => return Ok(true),
            Origin::Of(sources) | Origin::Returned(sources) => sources,
        };
        for source in sources {
            if !self.is_result_of_error(source)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The type of what the binding element `element` takes of its value, its
    /// default aside; `None` of a rest and of a computed key.
    fn taken_type(&mut self, element: Node) -> Option<TypeId> {
        let ast = self.ast;
        let pattern = element.parent(ast);
        let step = taken_by_element(ast, element)?;
        self.checker.begin_query();
        let value = self
            .checker
            .get_type_for_binding_element_parent(pattern.parent(ast), CheckMode::NORMAL);
        if value.is_nil() {
            return None;
        }
        let taken = match step {
            Taken::Key(_) => {
                let property = element.property_name(ast);
                let name = if property.is_nil() {
                    element.name(ast)
                } else {
                    property
                };
                self.checker.get_type_of_destructured_property(value, name)
            }
            Taken::Index(index) => self
                .checker
                .get_type_of_destructured_array_element(value, i32::try_from(index).ok()?),
        };
        (!taken.is_nil()).then_some(taken)
    }
}

/// What a place takes of a value: the part of it at `steps` (the outermost
/// last), or the whole.
struct Source {
    value: Node,
    steps: Vec<Taken>,
}

impl Source {
    /// The whole of `value`.
    fn whole(value: Node) -> Self {
        Self {
            value,
            steps: Vec::new(),
        }
    }
}

/// Where an `any` is of.
enum Origin {
    /// An error's result.
    Error,
    /// That of each of these that holds one.
    Of(Vec<Source>),
    /// The same, of the values a function returns.
    Returned(Vec<Source>),
    /// A parameter's of no type, of what its error's fix writes: an error's
    /// result where a function returns it.
    Untyped,
    /// Written, or not found.
    Other,
}

/// The parts of the literal `value` that the place at `steps` takes: the one it
/// names, or, of the whole or past a spread, each.
fn literal_sources(ast: &Ast, value: Node, mut steps: Vec<Taken>) -> Vec<Source> {
    if let Some(step) = steps.pop()
        && let Some(part) = part_at(ast, value, &step)
    {
        return vec![Source { value: part, steps }];
    }
    let parts: Vec<Node> = if value.kind(ast) == SyntaxKind::ArrayLiteralExpression {
        value.elements(ast).iter().collect()
    } else {
        value.properties(ast).iter().collect()
    };
    parts
        .into_iter()
        .map(|part| match part.kind(ast) {
            SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment => {
                Source::whole(part.expression(ast))
            }
            SyntaxKind::PropertyAssignment => Source::whole(part.initializer(ast)),
            _ => Source::whole(part),
        })
        .collect()
}

/// The values the function `function` returns: `None` past
/// [`MAX_WRITTEN_NODES`] nodes of its body.
fn returned_values(ast: &Ast, function: Node) -> Option<Vec<Node>> {
    let body = function.body(ast);
    if body.kind(ast) != SyntaxKind::Block {
        return Some(vec![body]);
    }
    let mut values = Vec::new();
    let mut pending = vec![body];
    for _ in 0..MAX_WRITTEN_NODES {
        let Some(node) = pending.pop() else {
            return Some(values);
        };
        if node.kind(ast) == SyntaxKind::ReturnStatement {
            values.extend(Some(node.expression(ast)).filter(|value| !value.is_nil()));
        } else if !crate::ast::is_function_like(ast, node)
            && !matches!(
                node.kind(ast),
                SyntaxKind::ClassDeclaration | SyntaxKind::ClassExpression
            )
        {
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
    }
    None
}

/// What the binding element `element` takes of its pattern's value: `None` of
/// a rest and of a computed key.
fn taken_by_element(ast: &Ast, element: Node) -> Option<Taken> {
    if !element.dot_dot_dot_token(ast).is_nil() {
        return None;
    }
    let pattern = element.parent(ast);
    if pattern.kind(ast) == SyntaxKind::ObjectBindingPattern {
        return super::covering::element_key(ast, element).map(Taken::Key);
    }
    let index = pattern.elements(ast).iter().position(|at| at == element)?;
    Some(Taken::Index(index))
}

/// The receiver of the method that the closure of the parameter `parameter` is
/// an argument of, which gives the parameter its type (`xs.map((x) => …)`).
fn context_receiver(ast: &Ast, parameter: Node) -> Option<Node> {
    let closure = parameter.parent(ast);
    if parameter.kind(ast) != SyntaxKind::Parameter
        || !matches!(
            closure.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        )
    {
        return None;
    }
    let call = closure.parent(ast);
    if call.kind(ast) != SyntaxKind::CallExpression {
        return None;
    }
    let callee = skip_parentheses(ast, call.expression(ast));
    (callee != closure
        && matches!(
            callee.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ))
    .then(|| callee.expression(ast))
}
