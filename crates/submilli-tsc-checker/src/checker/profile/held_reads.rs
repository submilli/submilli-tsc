//! Whether the value of an expression may come of a read by a key of the value
//! of an `Object.assign`, told by the program's text (D-1586): such a read is of
//! more than TypeScript has it of (rows `object-assign-record-source`, O-596,
//! and `object-assign-instance-source`, O-217), and so is what is inferred from
//! it, which a write by a key then takes though its type says that it may not
//! ([`super::writes_by_keys`]). Of every other expression the type is
//! TypeScript's, and so is the error.
//!
//! The walk goes from an expression to what its type is inferred from, and
//! stops at a type that the program writes. Where it does not know a form it
//! says that there may be a read, and the write is taken.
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

use super::held_arrays::is_null_or_undefined_expression;
use super::inferred_from::{holder_of_this, literal_name, name_written, root_name};
use crate::prelude::*;

/// Most nodes that a walk reads of one source of a write; past them there may
/// be a read.
pub(super) const NODES_OF_A_SOURCE: usize = 4096;

/// What a walk has yet to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    /// An expression, for its value.
    Value(Node),
    /// A type that the program writes, for what it asks of a value.
    Type(Node),
    /// The members of a class or an interface.
    Members(Node),
}

/// A walk in progress.
#[derive(Debug, Default)]
struct Walk {
    seen: FxHashSet<Part>,
    pending: Vec<Part>,
    steps: usize,
    /// The reads by a text of a key of an `Object.assign`'s value, where they are
    /// asked for beside the others.
    texts: Option<Vec<Node>>,
}

impl Walk {
    /// Takes a step; none is left past [`NODES_OF_A_SOURCE`].
    fn step(&mut self) -> bool {
        self.steps = self.steps.saturating_add(1);
        self.steps <= NODES_OF_A_SOURCE
    }

    fn value(&mut self, node: Node) {
        self.pending.push(Part::Value(node));
    }

    fn values(&mut self, nodes: impl IntoIterator<Item = Node>) {
        self.pending.extend(nodes.into_iter().map(Part::Value));
    }

    fn ty(&mut self, node: Node) {
        self.pending.push(Part::Type(node));
    }

    fn members(&mut self, declaration: Node) {
        self.pending.push(Part::Members(declaration));
    }
}

/// A reference that a test may narrow.
#[derive(Debug)]
struct Reference {
    /// An identifier, `this` or `super`.
    root: Node,
    /// The members that it reads, from the root's; none where a key that is no
    /// literal reads one.
    members: Vec<Option<Name>>,
}

impl Reference {
    /// The reference that `node` is.
    fn of(ast: &Ast, node: Node) -> Option<Self> {
        let mut members = Vec::new();
        let mut at = skip_outer_expressions(ast, node);
        while let Some(member) = member_read(ast, at) {
            members.push(member);
            at = skip_outer_expressions(ast, at.expression(ast));
        }
        members.reverse();
        root_name(ast, at).map(|_| Self { root: at, members })
    }

    /// Whether what narrows the reference of the members `members` of the same
    /// root may narrow this one's value: it is the same, it holds the value, or
    /// it is a part of it.
    fn is_narrowed_by(&self, members: &[Option<Name>]) -> bool {
        let mut both = self.members.iter().zip(members);
        both.all(|pair| !matches!(pair, (Some(a), Some(b)) if a != b))
    }
}

/// The member that the access `node` reads, where it is one: its name, or none
/// of a key that is no literal.
fn member_read(ast: &Ast, node: Node) -> Option<Option<Name>> {
    match node.kind(ast) {
        SyntaxKind::PropertyAccessExpression => Some(Some(node.name(ast).text_name(ast))),
        SyntaxKind::ElementAccessExpression => {
            let key = skip_outer_expressions(ast, node.argument_expression(ast));
            Some(literal_name(ast, key))
        }
        _ => None,
    }
}

/// What a call may tell of its arguments.
#[derive(Debug, Clone, Copy)]
enum Guard {
    None,
    /// What the predicate of this function says.
    Of(Node),
    /// Anything: which function it calls, or whether TypeScript infers a
    /// predicate for it, is not known yet, and is not asked for here.
    Unknown,
}

/// What may narrow a variable at a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Narrowed {
    /// Nothing.
    Never,
    /// Tests of its own value and of literals: what they leave at a read asks for
    /// the type of nothing else.
    ByLiterals,
    /// Any test.
    Otherwise,
}

/// What the test around the identifier `node`, a variable of the type `string`
/// or `number`, tells of it: an order (`j > "a"`), a member (`j.length`) or a
/// part of another value tells nothing.
fn what_narrows_a_primitive(ast: &Ast, node: Node) -> Narrowed {
    let mut at = node;
    while is_outer_expression(ast, at.parent(ast)) {
        at = at.parent(ast);
    }
    let around = at.parent(ast);
    match around.kind(ast) {
        SyntaxKind::BinaryExpression => match around.operator_token(ast).kind(ast) {
            SyntaxKind::LessThanToken
            | SyntaxKind::GreaterThanToken
            | SyntaxKind::LessThanEqualsToken
            | SyntaxKind::GreaterThanEqualsToken
            | SyntaxKind::PlusToken
            | SyntaxKind::InKeyword => Narrowed::Never,
            SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::ExclamationEqualsEqualsToken => {
                let other = if around.left(ast) == at {
                    around.right(ast)
                } else {
                    around.left(ast)
                };
                if is_told_alone(ast, other) {
                    Narrowed::ByLiterals
                } else {
                    Narrowed::Otherwise
                }
            }
            SyntaxKind::AmpersandAmpersandToken
            | SyntaxKind::BarBarToken
            | SyntaxKind::QuestionQuestionToken => Narrowed::ByLiterals,
            _ => Narrowed::Otherwise,
        },
        SyntaxKind::SwitchStatement => {
            let mut clauses = around.case_block(ast).clauses(ast).nodes(ast).iter();
            let are_told = clauses.all(|clause| {
                clause.kind(ast) != SyntaxKind::CaseClause
                    || is_told_alone(ast, clause.expression(ast))
            });
            if are_told {
                Narrowed::ByLiterals
            } else {
                Narrowed::Otherwise
            }
        }
        SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::TypeOfExpression
        | SyntaxKind::IfStatement
        | SyntaxKind::WhileStatement
        | SyntaxKind::DoStatement
        | SyntaxKind::ForStatement
        | SyntaxKind::ConditionalExpression => Narrowed::ByLiterals,
        SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ElementAccessExpression
        | SyntaxKind::TemplateSpan
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::CallExpression => Narrowed::Never,
        _ => Narrowed::Otherwise,
    }
}

/// Whether the type of the expression `node` is told by its own text: a
/// literal, `null` or `undefined`.
fn is_told_alone(ast: &Ast, node: Node) -> bool {
    literal_name(ast, skip_parentheses(ast, node)).is_some()
        || is_null_or_undefined_expression(ast, node)
}

/// `node` without the parentheses, `!`, `satisfies` and casts around it.
pub(super) fn skip_outer_expressions(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    while is_outer_expression(ast, at) {
        at = at.expression(ast);
    }
    at
}

fn is_outer_expression(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
    )
}

/// Whether the identifier `node` is the key of an element access, whose test
/// tells of the element alone.
fn is_key(ast: &Ast, node: Node) -> bool {
    let around = node.parent(ast);
    around.kind(ast) == SyntaxKind::ElementAccessExpression
        && around.argument_expression(ast) == node
}

/// Whether the outcome of `node` tells of what it names, in an expression: a
/// condition, or the left side of `&&`, `||` or `??`.
fn is_test_within(ast: &Ast, node: Node) -> bool {
    let around = node.parent(ast);
    match around.kind(ast) {
        SyntaxKind::ConditionalExpression => around.condition(ast) == node,
        SyntaxKind::BinaryExpression => {
            around.left(ast) == node
                && is_logical_or_coalescing_binary_operator(around.operator_token(ast).kind(ast))
        }
        _ => false,
    }
}

/// Whether `node` is within what declares type parameters.
fn is_in_generic(ast: &Ast, node: Node) -> bool {
    let mut around = node;
    while around.is_some() {
        let is_generic = match around.kind(ast) {
            SyntaxKind::MappedType => true,
            SyntaxKind::TypeAliasDeclaration | SyntaxKind::InterfaceDeclaration => {
                around.type_parameters(ast).iter().next().is_some()
            }
            _ if is_function_like(ast, around) || is_class_like(ast, around) => {
                around.type_parameters(ast).iter().next().is_some()
            }
            _ => false,
        };
        if is_generic {
            return true;
        }
        around = around.parent(ast);
    }
    false
}

/// Whether the expression `node` is `[]`.
fn is_empty_array(ast: &Ast, node: Node) -> bool {
    let node = skip_outer_expressions(ast, node);
    node.kind(ast) == SyntaxKind::ArrayLiteralExpression
        && node.elements(ast).iter().next().is_none()
}

impl Checker<'_> {
    /// Whether the value of one of the expressions `sources` may be one that a read by
    /// a key gave whose type is wider than TypeScript's, or its type one that is
    /// inferred from such a read.
    pub(super) fn may_hold_a_read(&mut self, sources: &[Node]) -> bool {
        self.walk_holds_a_read(sources, &mut Walk::default())
    }

    /// The reads by a text of a key of an `Object.assign`'s value that the value
    /// of one of the expressions `sources` may be; none where it may be another
    /// read whose type is wider than TypeScript's ([`Self::may_hold_a_read`]).
    pub(super) fn texts_read_in(&mut self, sources: &[Node]) -> Option<Vec<Node>> {
        let mut walk = Walk {
            texts: Some(Vec::new()),
            ..Walk::default()
        };
        if self.walk_holds_a_read(sources, &mut walk) {
            None
        } else {
            walk.texts
        }
    }

    fn walk_holds_a_read(&mut self, sources: &[Node], walk: &mut Walk) -> bool {
        // An explicit stack: a source nests as deep as the parser allows.
        walk.values(sources.iter().copied());
        while let Some(part) = walk.pending.pop() {
            if !walk.seen.insert(part) {
                continue;
            }
            if !walk.step() {
                return true;
            }
            let may_hold = match part {
                Part::Value(node) => self.value_may_hold(node, walk),
                Part::Type(node) => self.type_may_hold(node, walk),
                Part::Members(node) => self.class_may_hold(node, walk),
            };
            if may_hold {
                return true;
            }
        }
        false
    }

    /// Whether the value of `node` may be a read's, of what the parts that it
    /// adds to `walk` do not tell.
    fn value_may_hold(&mut self, node: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::RegularExpressionLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::VoidExpression
            | SyntaxKind::DeleteExpression
            | SyntaxKind::PrefixUnaryExpression
            | SyntaxKind::PostfixUnaryExpression
            | SyntaxKind::OmittedExpression => {}
            SyntaxKind::ClassExpression => walk.members(node),
            SyntaxKind::ThisKeyword => {
                return match holder_of_this(ast, node) {
                    Some(class) if is_class_like(ast, class) => {
                        walk.members(class);
                        self.may_be_narrowed_to_a_read(node, walk)
                    }
                    _ => true,
                };
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                if is_const_assertion(ast, node) {
                    walk.value(node.expression(ast));
                } else {
                    walk.ty(node.type_(ast));
                }
            }
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AwaitExpression
            | SyntaxKind::SpreadElement => walk.value(node.expression(ast)),
            SyntaxKind::ConditionalExpression => {
                walk.values([node.when_true(ast), node.when_false(ast)]);
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                SyntaxKind::CommaToken | SyntaxKind::EqualsToken => walk.value(node.right(ast)),
                SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::PlusToken
                | SyntaxKind::PlusEqualsToken => {
                    walk.values([node.left(ast), node.right(ast)]);
                }
                SyntaxKind::QuestionQuestionEqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken => return true,
                _ => {}
            },
            SyntaxKind::ArrayLiteralExpression => {
                walk.values(node.elements(ast).iter());
            }
            SyntaxKind::ObjectLiteralExpression => {
                for property in node.properties(ast).iter() {
                    if self.member_may_hold(property, walk) {
                        return true;
                    }
                }
            }
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
                return self.returned_may_hold(node, walk);
            }
            SyntaxKind::NewExpression => {
                walk.value(node.expression(ast));
                walk.values(node.arguments(ast).iter());
                for argument in node.type_arguments(ast).iter() {
                    walk.ty(argument);
                }
            }
            SyntaxKind::CallExpression => return self.call_may_hold(node, walk),
            SyntaxKind::Identifier => return self.name_may_hold(node, walk),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                return self.access_may_hold(node, walk);
            }
            _ => return true,
        }
        false
    }

    /// Whether the written type `node` asks for a value's type (`typeof q`),
    /// itself, by an alias, by the bound of a type parameter or by a member of
    /// a class or an interface.
    fn type_may_hold(&mut self, node: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::TypeQuery | SyntaxKind::ImportType => return true,
            SyntaxKind::TypeReference | SyntaxKind::ExpressionWithTypeArguments => {
                if node.kind(ast) == SyntaxKind::ExpressionWithTypeArguments
                    && !is_entity_name_expression(ast, node.expression(ast))
                {
                    return true;
                }
                let symbol = self.get_symbol_from_type_reference(node);
                for declaration in self.sym(symbol).declarations.to_vec() {
                    match declaration.kind(ast) {
                        SyntaxKind::TypeAliasDeclaration => walk.ty(declaration.type_(ast)),
                        SyntaxKind::TypeParameter => {
                            let constraint = declaration.constraint(ast);
                            if constraint.is_some() {
                                walk.ty(constraint);
                            }
                        }
                        SyntaxKind::ClassDeclaration
                        | SyntaxKind::ClassExpression
                        | SyntaxKind::InterfaceDeclaration => walk.members(declaration),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        node.for_each_child(ast, |child| {
            walk.ty(child);
            false
        });
        false
    }

    /// Whether the type of a member that a value of the class or the interface
    /// `declaration` holds, the class itself included, may be inferred from a
    /// read. (A method's is asked for where it is called.)
    fn class_may_hold(&mut self, declaration: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        // (The library writes each type.)
        if self.is_prelude_declaration(declaration) {
            return false;
        }
        for clause in declaration.heritage_clauses(ast).nodes(ast).iter() {
            for base in clause.types(ast).nodes(ast).iter() {
                walk.ty(base);
            }
        }
        for member in declaration.members(ast).iter() {
            if !walk.step() {
                return true;
            }
            let may_hold = match member.kind(ast) {
                SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertySignature
                | SyntaxKind::GetAccessor => self.member_may_hold(member, walk),
                SyntaxKind::Constructor => {
                    let parameters: Vec<Node> = member.parameters(ast).iter().collect();
                    parameters.into_iter().any(|parameter| {
                        is_parameter_property_declaration(ast, parameter, member)
                            && self.member_may_hold(parameter, walk)
                    })
                }
                SyntaxKind::IndexSignature => {
                    walk.ty(member.type_(ast));
                    false
                }
                _ => false,
            };
            if may_hold {
                return true;
            }
        }
        false
    }

    /// Whether what the function `declaration` returns may hold a read.
    fn returned_may_hold(&mut self, declaration: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        if declaration.type_(ast).is_some() {
            walk.ty(declaration.type_(ast));
            return false;
        }
        let body = declaration.body(ast);
        if body.is_nil() || declaration.asterisk_token(ast).is_some() {
            return true;
        }
        if body.kind(ast) == SyntaxKind::Block {
            for_each_return_statement(ast, body, |statement| {
                let returned = statement.expression(ast);
                if returned.is_some() {
                    walk.value(returned);
                }
                false
            });
        } else {
            walk.value(body);
        }
        false
    }

    /// Whether the type of the member that `declaration` declares may be
    /// inferred from a read.
    fn member_may_hold(&mut self, declaration: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        match declaration.kind(ast) {
            SyntaxKind::PropertyAssignment => walk.value(declaration.initializer(ast)),
            SyntaxKind::PropertySignature
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::Parameter => {
                if declaration.type_(ast).is_some() {
                    walk.ty(declaration.type_(ast));
                } else if declaration.initializer(ast).is_some() {
                    walk.value(declaration.initializer(ast));
                } else {
                    return true;
                }
            }
            SyntaxKind::SpreadAssignment => walk.value(declaration.expression(ast)),
            SyntaxKind::EnumMember => {}
            SyntaxKind::MethodSignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor => {
                return self.returned_may_hold(declaration, walk);
            }
            _ => return true,
        }
        false
    }

    /// Whether what the call `node` gives may hold a read.
    fn call_may_hold(&mut self, node: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let Some(signature) = self.recorded_signature(node) else {
            // (A question that comes before the call's place asks its text.)
            let function = walk.texts.is_some().then(|| {
                let known = self.function_called(node);
                known.or_else(|| self.function_of_a_callee(node.expression(ast)))
            });
            let Some(function) = function.flatten() else {
                return true;
            };
            if function.type_parameters(ast).iter().next().is_some() {
                Self::arguments_of_call(ast, node, walk);
            }
            return self.returned_may_hold(function, walk);
        };
        // (Its value has a wider signature.)
        if self.is_object_assign(signature) {
            return true;
        }
        // (A call whose type is not what its declaration says is another
        // row's. An argument is asked about before its check is recorded.)
        if let Some(given) = self.typed_facts.last_checked(node).map(|facts| facts.ty) {
            let returned = self.get_return_type_of_signature(signature);
            let returned = self.get_type_with_facts(returned, TypeFacts::NE_UNDEFINED_OR_NULL);
            let given = self.get_type_with_facts(given, TypeFacts::NE_UNDEFINED_OR_NULL);
            if self.get_regular_type_of_literal_type(returned)
                != self.get_regular_type_of_literal_type(given)
            {
                return true;
            }
        }
        let (declaration, is_instance) = {
            let signature = self.sig(signature);
            (signature.declaration, signature.mapper.is_some())
        };
        if declaration.is_nil() {
            return true;
        }
        if is_instance {
            self.values_of_call(node, walk);
        }
        self.returned_may_hold(declaration, walk)
    }

    /// Adds to `walk` what the call `node` is given.
    fn arguments_of_call(ast: &Ast, node: Node, walk: &mut Walk) {
        walk.values(node.arguments(ast).iter());
        for argument in node.type_arguments(ast).iter() {
            walk.ty(argument);
        }
    }

    /// Adds to `walk` what the type arguments of the call `node` are inferred
    /// from.
    fn values_of_call(&mut self, node: Node, walk: &mut Walk) {
        let ast = self.ast;
        Self::arguments_of_call(ast, node, walk);
        let callee = skip_parentheses(ast, node.expression(ast));
        walk.value(match callee.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                callee.expression(ast)
            }
            _ => callee,
        });
    }

    /// Whether the value that the identifier `node` names may be a read's.
    fn name_may_hold(&mut self, node: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let symbol = self.get_resolved_symbol(node);
        if symbol == self.undefined_symbol {
            return false;
        }
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return true;
        }
        match declaration.kind(ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::BindingElement => {
                let root = get_root_declaration(ast, declaration);
                let (ty, initializer) = (root.type_(ast), root.initializer(ast));
                let is_variable = root.kind(ast) == SyntaxKind::VariableDeclaration;
                if ty.is_some() {
                    walk.ty(ty);
                } else if !is_variable || initializer.is_nil() || is_empty_array(ast, initializer) {
                    // (An empty array's elements are what is put into it.)
                    return true;
                }
                // (A variable of a written type is narrowed to what it is
                // initialized with, and a pattern's part has its default.)
                if is_variable && initializer.is_some() {
                    walk.value(initializer);
                }
                let mut at = declaration;
                while ty.is_nil() && at.kind(ast) == SyntaxKind::BindingElement {
                    if at.initializer(ast).is_some() {
                        walk.value(at.initializer(ast));
                    }
                    at = at.parent(ast).parent(ast);
                }
                self.may_be_narrowed_to_a_read(node, walk)
            }
            SyntaxKind::FunctionDeclaration => self.returned_may_hold(declaration, walk),
            SyntaxKind::ClassDeclaration => {
                walk.members(declaration);
                false
            }
            SyntaxKind::EnumDeclaration => false,
            _ => true,
        }
    }

    /// Whether the value that the property or element access `node` reads may be
    /// a read's.
    fn access_may_hold(&mut self, node: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        // (No test narrows what is read by such a key.)
        if let Some(texts) = &mut walk.texts
            && self.is_by_a_text_of_a_made_value(node)
        {
            texts.push(node);
            return false;
        }
        if self.is_wider_read(node) {
            return true;
        }
        let Some(member) = self.recorded_member(node) else {
            if node.kind(ast) == SyntaxKind::PropertyAccessExpression {
                return true;
            }
            // (By a key: an element of what the value is declared as.)
            walk.value(node.expression(ast));
            return self.may_be_narrowed_to_a_read(node, walk);
        };
        let of_the_value = CheckFlags::MAPPED
            | CheckFlags::REVERSE_MAPPED
            | CheckFlags::DEFERRED_TYPE
            | CheckFlags::SYNTHETIC;
        let data = self.sym(member);
        let (flags, declarations) = (data.check_flags, data.declarations.to_vec());
        // (An instance's member is of the type arguments, where there are any.)
        let is_of_the_value = flags.intersects(of_the_value)
            || flags.intersects(CheckFlags::INSTANTIATED)
                && declarations
                    .iter()
                    .any(|&declaration| is_in_generic(ast, declaration));
        if is_of_the_value || declarations.is_empty() {
            walk.value(node.expression(ast));
        }
        for declaration in declarations {
            if self.member_may_hold(declaration, walk) {
                return true;
            }
        }
        self.may_be_narrowed_to_a_read(node, walk)
    }

    /// Whether an assignment to the reference `node`, or a test of it, of what
    /// holds it or of a part of it, may narrow it to the type of a read:
    /// TypeScript has it as that type then, whatever type is written for it.
    /// The values that it is assigned and compared with are added to `walk`.
    fn may_be_narrowed_to_a_read(&mut self, node: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        // (What a call gives, no test narrows.)
        let Some(reference) = Reference::of(ast, node) else {
            return false;
        };
        let name = root_name(ast, reference.root);
        for test in self.tests_of_root(reference.root) {
            let mut pending = vec![test];
            while let Some(part) = pending.pop() {
                if !walk.step() {
                    return true;
                }
                if root_name(ast, part) == name && self.is_narrowed_at(part, &reference, walk) {
                    return true;
                }
                part.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
        }
        false
    }

    /// The tests that may name the root `root` of a reference: of a variable
    /// that a block declares, those of the block.
    fn tests_of_root(&mut self, root: Node) -> Vec<Node> {
        let ast = self.ast;
        let mut tests = self.tests_that_name(root);
        if root.kind(ast) != SyntaxKind::Identifier {
            return tests;
        }
        let symbol = self.get_resolved_symbol(root);
        let data = self.sym(symbol);
        let declaration = data.value_declaration;
        let is_of_a_block = data.flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE)
            || declaration.is_some() && declaration.kind(ast) == SyntaxKind::Parameter;
        if is_of_a_block && declaration.is_some() {
            let scope = get_enclosing_block_scope_container(ast, declaration);
            if scope.is_some() {
                let (from, to) = (scope.pos(ast), scope.end(ast));
                tests.retain(|test| test.end(ast) > from && test.pos(ast) < to);
            }
        }
        tests
    }

    /// Whether what is around the root `root` in a test may narrow `reference`
    /// to the type of a read, of what the values it adds to `walk` do not tell.
    fn is_narrowed_at(&mut self, root: Node, reference: &Reference, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let mut members = Vec::new();
        let mut at = root;
        loop {
            while is_outer_expression(ast, at.parent(ast)) {
                at = at.parent(ast);
            }
            if self.is_narrowed_whole(at, walk) {
                return true;
            }
            let around = at.parent(ast);
            let Some(member) = member_read(ast, around) else {
                return false;
            };
            members.push(member);
            if around.expression(ast) != at || !reference.is_narrowed_by(&members) {
                return false;
            }
            at = around;
        }
    }

    /// [`Self::is_narrowed_at`], of the whole reference `at`.
    fn is_narrowed_whole(&mut self, at: Node, walk: &mut Walk) -> bool {
        let ast = self.ast;
        let mut at = at;
        // (`(a = b) === c` tells of `a` too, and `(b, a) === c`.)
        loop {
            let around = at.parent(ast);
            match around.kind(ast) {
                _ if is_outer_expression(ast, around) => {}
                SyntaxKind::BinaryExpression => {
                    let (left, right) = (around.left(ast), around.right(ast));
                    match around.operator_token(ast).kind(ast) {
                        SyntaxKind::EqualsToken if left == at => walk.value(right),
                        SyntaxKind::CommaToken | SyntaxKind::EqualsToken if right == at => {}
                        SyntaxKind::EqualsEqualsToken
                        | SyntaxKind::EqualsEqualsEqualsToken
                        | SyntaxKind::ExclamationEqualsToken
                        | SyntaxKind::ExclamationEqualsEqualsToken => {
                            walk.value(if left == at { right } else { left });
                            return false;
                        }
                        _ => return is_assignment_target(ast, at),
                    }
                }
                SyntaxKind::SwitchStatement => {
                    for clause in around.case_block(ast).clauses(ast).nodes(ast).iter() {
                        if clause.kind(ast) == SyntaxKind::CaseClause {
                            walk.value(clause.expression(ast));
                        }
                    }
                    return false;
                }
                SyntaxKind::CallExpression => {
                    return match self.guard_of_call(around) {
                        Guard::None => false,
                        // (One that is being resolved asks about its argument.)
                        Guard::Unknown => !self.is_being_resolved(around),
                        Guard::Of(declaration) => {
                            self.values_of_call(around, walk);
                            self.returned_may_hold(declaration, walk)
                        }
                    };
                }
                _ => return is_assignment_target(ast, at),
            }
            at = around;
        }
    }

    /// Whether the variable that the identifier `node` names has the type of
    /// its declaration at every read, by the text: it is assigned nowhere, and
    /// no test names it. (Past `limit` nodes it may not.)
    pub(super) fn is_never_narrowed(&mut self, node: Node, limit: usize) -> bool {
        self.what_narrows(node, limit) == Narrowed::Never
    }

    /// What may narrow the variable that the identifier `node` names, by the
    /// text, of `limit` nodes at most.
    pub(super) fn what_narrows(&mut self, node: Node, limit: usize) -> Narrowed {
        let ast = self.ast;
        // (An assignment narrows a variable of a union alone.)
        let symbol = self.get_resolved_symbol(node);
        let declaration = self.sym(symbol).value_declaration;
        let is_primitive = declaration.is_some()
            && declaration.type_(ast).is_some()
            && matches!(
                declaration.type_(ast).kind(ast),
                SyntaxKind::StringKeyword | SyntaxKind::NumberKeyword
            );
        let text = node.text_name(ast);
        let mut found = Narrowed::Never;
        let mut steps = 0_usize;
        for test in self.tests_of_root(node) {
            let around = test.parent(ast);
            let is_test = !is_assignment_expression(ast, test, false)
                && around.kind(ast) != SyntaxKind::ExpressionStatement;
            // Each node with whether a test is around it.
            let mut pending = vec![(test, is_test)];
            while let Some((part, is_tested)) = pending.pop() {
                steps = steps.saturating_add(1);
                if steps > limit {
                    return Narrowed::Otherwise;
                }
                let is_tested = is_tested || part != test && is_test_within(ast, part);
                if part.kind(ast) == SyntaxKind::Identifier
                    && part.text_name(ast) == text
                    && !is_key(ast, part)
                {
                    let by_test = match is_tested {
                        true if is_primitive => what_narrows_a_primitive(ast, part),
                        true => Narrowed::Otherwise,
                        false => Narrowed::Never,
                    };
                    if by_test == Narrowed::Otherwise
                        || !is_primitive && is_assignment_target(ast, part)
                        || self.is_guarded_by_a_call(part)
                    {
                        return Narrowed::Otherwise;
                    }
                    if by_test == Narrowed::ByLiterals {
                        found = by_test;
                    }
                }
                part.for_each_child(ast, |child| {
                    pending.push((child, is_tested));
                    false
                });
            }
        }
        found
    }

    /// Whether the identifier `node` is an argument of a call that may tell its
    /// type.
    fn is_guarded_by_a_call(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let mut at = node;
        while is_outer_expression(ast, at.parent(ast)) {
            at = at.parent(ast);
        }
        let around = at.parent(ast);
        around.kind(ast) == SyntaxKind::CallExpression
            && !matches!(self.guard_of_call(around), Guard::None)
    }

    /// What the call `node` may tell of its arguments. Nothing is inferred for
    /// it that the walk may be a part of.
    fn guard_of_call(&mut self, node: Node) -> Guard {
        let ast = self.ast;
        // (A statement asserts by a function whose type is written.)
        let is_statement = node.parent(ast).kind(ast) == SyntaxKind::ExpressionStatement;
        let recorded = match self.recorded_signature(node) {
            None if is_statement && !self.is_being_resolved(node) => {
                // (As the flow walk asks for it.)
                let signature = self.get_effects_signature(node);
                if signature.is_nil() {
                    return Guard::None;
                }
                Some(signature)
            }
            recorded => recorded,
        };
        let declaration = match recorded {
            Some(signature) => self.sig(signature).declaration,
            None => self.function_called(node).unwrap_or(Node::NIL),
        };
        if declaration.is_nil() {
            if recorded.is_some() {
                return Guard::Unknown;
            }
            return self.guard_of_a_callee(node).unwrap_or_else(|| {
                self.note_not_asked();
                Guard::Unknown
            });
        }
        let written = declaration.type_(ast);
        if written.is_some() {
            return if is_type_predicate_node(ast, written) {
                Guard::Of(declaration)
            } else {
                Guard::None
            };
        }
        if is_statement {
            return Guard::None;
        }
        // (While one is being inferred the function has none.)
        let in_progress = &self.typed_facts.object_assign.guards_in_progress;
        if in_progress.contains(&declaration) {
            self.note_not_asked();
            return Guard::Unknown;
        }
        // (TypeScript infers one of a function that returns a `boolean`.)
        let mut signature = recorded.unwrap_or_default();
        while signature.is_some() {
            let data = self.sig(signature);
            let (predicate, returned, target) = (
                data.resolved_type_predicate,
                data.resolved_return_type,
                data.target,
            );
            if predicate.is_some() {
                return if predicate == self.no_type_predicate {
                    Guard::None
                } else {
                    Guard::Of(declaration)
                };
            }
            if returned.is_some()
                && !self.is_type_assignable_to_kind(returned, TypeFlags::BOOLEAN_LIKE)
            {
                return Guard::None;
            }
            signature = target;
        }
        if !may_be_inferred_a_predicate(ast, declaration) {
            return Guard::None;
        }
        match self.is_inferred_a_guard(declaration) {
            Some(true) => Guard::Of(declaration),
            Some(false) => Guard::None,
            None => {
                self.note_not_asked();
                Guard::Unknown
            }
        }
    }

    /// What the call `node`, whose check has not ended and whose function its text
    /// does not tell, tells of its arguments by the type of what it calls: a
    /// method's, `xs.includes(j)`. None where that may not be asked for here.
    fn guard_of_a_callee(&mut self, node: Node) -> Option<Guard> {
        let ast = self.ast;
        let callee = self.type_checked_now(node.expression(ast))?;
        let signatures = self.get_signatures_of_type(callee, SignatureKind::CALL);
        if signatures.is_empty() {
            return None;
        }
        for &signature in signatures.iter() {
            let declaration = self.sig(signature).declaration;
            if declaration.is_nil() {
                return None;
            }
            let written = declaration.type_(ast);
            let is_guard = if written.is_some() {
                is_type_predicate_node(ast, written)
            } else {
                may_be_inferred_a_predicate(ast, declaration)
                    && self.is_inferred_a_guard(declaration)?
            };
            if is_guard {
                return Some(Guard::Of(declaration));
            }
        }
        Some(Guard::None)
    }

    /// The function that the call `node`, whose check has not ended, calls by
    /// its name, where the text tells it.
    fn function_called(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, node.expression(ast));
        if callee.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.get_resolved_symbol(callee);
        let &[declaration] = self.sym(symbol).declarations.as_ref() else {
            return None;
        };
        match declaration.kind(ast) {
            SyntaxKind::FunctionDeclaration => Some(declaration),
            SyntaxKind::VariableDeclaration
                if declaration.type_(ast).is_nil() && declaration.initializer(ast).is_some() =>
            {
                let value = skip_parentheses(ast, declaration.initializer(ast));
                matches!(
                    value.kind(ast),
                    SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
                )
                .then_some(value)
            }
            _ => None,
        }
    }

    /// The value that the assignment target `target`, a part of a pattern or of
    /// a `for...of`, is given.
    pub(super) fn value_given_to(&self, target: Node) -> Option<GivenValue> {
        let ast = self.ast;
        let mut at = target;
        let mut places = Vec::new();
        let mut defaults = Vec::new();
        let (source, mut is_alone) = loop {
            let around = at.parent(ast);
            if around.is_nil() {
                return None;
            }
            match around.kind(ast) {
                SyntaxKind::ParenthesizedExpression => {}
                SyntaxKind::ArrayLiteralExpression => {
                    places.push(if at.kind(ast) == SyntaxKind::SpreadElement {
                        Place::Rest
                    } else {
                        Place::Element(around.elements(ast).iter().position(|part| part == at)?)
                    });
                }
                SyntaxKind::ObjectLiteralExpression => {
                    let name = at.name(ast);
                    let name = name.is_some().then(|| name_written(ast, name)).flatten();
                    places.push(name.map_or(Place::Rest, Place::Member));
                }
                SyntaxKind::PropertyAssignment
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::SpreadElement
                | SyntaxKind::SpreadAssignment => {}
                SyntaxKind::BinaryExpression
                    if around.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                        && around.left(ast) == at =>
                {
                    if !is_assignment_target(ast, around) {
                        break (around.right(ast), true);
                    }
                    // (A target's own default is checked by itself.)
                    if at != target {
                        defaults.push(around.right(ast));
                    }
                }
                SyntaxKind::ForOfStatement => break (around.expression(ast), false),
                _ => return None,
            }
            at = around;
        };
        let mut given = source;
        while is_alone && let Some(place) = places.pop() {
            match place.of(ast, given) {
                Some(part) => given = part,
                None => is_alone = false,
            }
        }
        is_alone &= defaults.is_empty();
        defaults.push(given);
        Some(GivenValue {
            values: defaults,
            is_alone,
        })
    }
}

/// Whether TypeScript may infer a type predicate for `function`, which writes no
/// return type, by its text: it does for a function of one `return`
/// (`get_type_predicate_from_body`), of a `boolean`.
fn may_be_inferred_a_predicate(ast: &Ast, function: Node) -> bool {
    let body = function.body(ast);
    if body.is_nil() {
        return true;
    }
    let mut returned = Node::NIL;
    if is_block(ast, body) {
        let has_another = for_each_return_statement(ast, body, |statement| {
            let is_first = returned.is_nil();
            returned = statement.expression(ast);
            !is_first || returned.is_nil()
        });
        if has_another || returned.is_nil() {
            return false;
        }
    } else {
        returned = body;
    }
    !matches!(
        skip_parentheses(ast, returned).kind(ast),
        SyntaxKind::NumericLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::NewExpression
    )
}

/// What a part of a pattern is given.
#[derive(Debug)]
pub(super) struct GivenValue {
    /// The expression that is written at its place, or one that its value is a
    /// part of, last, and the defaults of the patterns that it is in.
    pub(super) values: Vec<Node>,
    /// Whether it is that expression's value alone.
    pub(super) is_alone: bool,
}

/// The place of a part in a pattern.
#[derive(Debug)]
enum Place {
    Element(usize),
    Member(Name),
    Rest,
}

impl Place {
    /// The part of the literal `value` at the place, where it is told.
    fn of(&self, ast: &Ast, value: Node) -> Option<Node> {
        let value = skip_parentheses(ast, value);
        match self {
            Self::Element(at) if value.kind(ast) == SyntaxKind::ArrayLiteralExpression => {
                let elements: Vec<Node> = value.elements(ast).iter().collect();
                let before = elements.get(..=*at)?;
                let is_told = before.iter().all(|part| {
                    !matches!(
                        part.kind(ast),
                        SyntaxKind::SpreadElement | SyntaxKind::OmittedExpression
                    )
                });
                is_told.then(|| before.last().copied()).flatten()
            }
            Self::Member(name) if value.kind(ast) == SyntaxKind::ObjectLiteralExpression => {
                let mut found = None;
                for property in value.properties(ast).iter() {
                    if property.kind(ast) != SyntaxKind::PropertyAssignment {
                        return None;
                    }
                    let written = name_written(ast, property.name(ast))?;
                    if written == *name {
                        found = Some(property.initializer(ast));
                    }
                }
                found
            }
            _ => None,
        }
    }
}
