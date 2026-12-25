//! Whether the value of an expression is surely not `undefined`, as far as
//! what the program writes tells (row `closure-parameter-default`, O-194,
//! D-999), for an assignment of a parameter with a default
//! ([`super::parameter_defaults`]).
//!
//! The question is asked while the checker types a read, and the type of
//! the value may be asked for by that very question, so it reads the
//! declarations ([`super::written_types`]): the annotation or the
//! initializer of a variable, what a pattern takes apart and a loop
//! iterates, a property's or a getter's type, the member of an object
//! literal, the result of a function, a method or a signature, of the
//! program or of the library, by its declaration or by what it returns,
//! with a type parameter read from the type arguments, from the
//! receiver's, or from the argument it is inferred from. Names are followed
//! through imports ([`super::written_aliases`]). A variable or a property
//! that a test of the branch it is in, or of an early exit before it, tells
//! is not `undefined` is none. The parameter itself is none where no other
//! of its writes stores one, each being asked about, but only where the
//! value assigned is its own (`const saved = p; … p = saved`): what is
//! typed by it (`let x = p`, `[p]`, a member of `{ v: p }` that the program
//! writes) may be written an `undefined` later.
//!
//! Where a part of this does not tell, the type that the annotations state
//! of the value may ([`super::stated_types`]). What neither tells may be
//! `undefined`, and whatever is past [`TYPE_BUDGET`] steps.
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

use super::stated_types::Stated;
use super::written_types::{FINDS_NONE, TYPE_BUDGET, Written, WrittenNames, charge, is_optional};
use crate::prelude::*;

/// Most parts of a list a question takes: one more than it reads, so that
/// a longer one ends its budget.
const PARTS: usize = TYPE_BUDGET + 1;

/// The library's generic types no value of which is `undefined`.
const DEFINED: [&str; 4] = ["Record", "Pick", "Omit", "NonNullable"];

/// The library's generic types no value of which is `undefined` where none
/// of their first argument is.
const OF_FIRST: [&str; 5] = ["Partial", "Required", "Readonly", "Exclude", "Extract"];

/// What the type parameters of a type are read from.
#[derive(Clone, Copy, Default)]
struct Given {
    /// The call whose signature the type is the result of, and that
    /// signature.
    call: Option<(Node, Node)>,
    /// The type node of the value whose member the type is of.
    receiver: Option<Node>,
    /// Whether the result of the call is of the value assigned itself
    /// (`Question::own`): what it takes is then taken at the assignment.
    own: bool,
}

/// A part that must hold no `undefined`.
enum Part {
    /// An expression's value, and whether it is the assigned one itself
    /// (`Question::own`).
    Value(Node, bool),
    /// Every value of a type node's type.
    Type(Node, Given),
}

/// One question's parts left, and its budget.
struct Question {
    /// The parameter asked about.
    parameter: SymbolId,
    parts: Vec<Part>,
    budget: usize,
    /// The budget of the tests around its values, whose length takes
    /// nothing from what the values' own declarations tell.
    tests: usize,
    /// Whether the part being read is of the value assigned itself, not of
    /// one that the type of the value assigned is taken from.
    own: bool,
}

impl Question {
    fn new(parameter: SymbolId) -> Question {
        Question {
            parameter,
            parts: Vec::new(),
            budget: TYPE_BUDGET,
            tests: TYPE_BUDGET,
            own: true,
        }
    }

    /// The value of `node` is the value of the part being read.
    fn value(&mut self, node: Node) {
        self.parts.push(Part::Value(node, self.own));
    }

    /// The type of `node` is the type of the part being read, whose value
    /// may be another.
    fn typing(&mut self, node: Node) {
        self.parts.push(Part::Value(node, false));
    }

    fn type_(&mut self, node: Node, given: Given) {
        self.parts.push(Part::Type(node, given));
    }
}

impl Checker<'_> {
    /// Whether the value of `expression`, assigned to `parameter`, is surely
    /// not `undefined` (the module documentation).
    pub(super) fn is_written_defined(
        &mut self,
        expression: Node,
        parameter: SymbolId,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        let mut question = Question::new(parameter);
        question.value(expression);
        self.answer(question, names).is_some()
    }

    /// Whether the target `at` is a loop's (`for (p of xs)`) whose turns
    /// surely give it no `undefined`.
    pub(super) fn iterates_defined(
        &mut self,
        at: Node,
        parameter: SymbolId,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        let ast = self.ast;
        let iteration = at.parent(ast);
        match iteration.kind(ast) {
            // (A property's name.)
            SyntaxKind::ForInStatement => true,
            SyntaxKind::ForOfStatement => {
                let mut question = Question::new(parameter);
                let iterated = iteration.expression(ast);
                self.element_of(iterated, &mut question, names)
                    .and_then(|()| self.answer(question, names))
                    .is_some()
                    || self.iterates_stated(iterated, parameter, names)
            }
            _ => false,
        }
    }

    /// Reads each part of `question`; `None` at one that may hold
    /// `undefined`, or past the budget. Where a part does not tell, the
    /// type that the annotations state of the value it is a part of may
    /// ([`super::stated_types`]): of the innermost one first, outward.
    fn answer(&mut self, mut question: Question, names: &mut WrittenNames<'_>) -> Option<()> {
        let mut stated = Stated::new(question.parameter);
        // The values being read, each with the count of the parts left
        // before its own.
        let mut values: Vec<(usize, Node)> = Vec::new();
        while let Some(part) = question.parts.pop() {
            let left = question.parts.len();
            while values.last().is_some_and(|&(before, _)| before > left) {
                values.pop();
            }
            let told = match part {
                Part::Value(node, own) => {
                    values.push((left, node));
                    question.own = own;
                    charge(&mut question.budget)
                        .and_then(|()| self.defined_value(node, &mut question, names))
                }
                Part::Type(node, given) => {
                    question.own = false;
                    charge(&mut question.budget)
                        .and_then(|()| self.defined_type(node, given, &mut question, names))
                }
            };
            if told.is_some() {
                continue;
            }
            loop {
                let (before, value) = values.pop()?;
                if self.states_defined(value, &mut stated, names) {
                    question.parts.truncate(before);
                    break;
                }
            }
        }
        Some(())
    }

    /// The parts of the value of the expression `node`.
    fn defined_value(
        &mut self,
        node: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        if is_optional_chain(ast, node) {
            return None;
        }
        match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression => {
                question.value(node.expression(ast));
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                if is_const_assertion(ast, node) {
                    question.value(node.expression(ast));
                } else {
                    question.type_(node.type_(ast), Given::default());
                }
            }
            SyntaxKind::ConditionalExpression => {
                question.value(node.when_true(ast));
                question.value(node.when_false(ast));
            }
            SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                // (The left operand of `??` and `||` is their value only
                // where it is not `undefined`.)
                SyntaxKind::EqualsToken
                | SyntaxKind::CommaToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::QuestionQuestionEqualsToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::BarBarEqualsToken => question.value(node.right(ast)),
                SyntaxKind::AmpersandAmpersandToken | SyntaxKind::AmpersandAmpersandEqualsToken => {
                    question.value(node.left(ast));
                    question.value(node.right(ast));
                }
                _ => {}
            },
            // (`x!` is checked where it runs.)
            SyntaxKind::NonNullExpression
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::ClassExpression
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::DeleteExpression
            | SyntaxKind::RegularExpressionLiteral
            | SyntaxKind::PrefixUnaryExpression
            | SyntaxKind::PostfixUnaryExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ObjectLiteralExpression => {}
            SyntaxKind::Identifier => self.defined_name(node, question, names)?,
            SyntaxKind::PropertyAccessExpression => {
                if !self.is_tested(node, question, names) {
                    self.defined_member(node, question, names)?;
                }
            }
            SyntaxKind::ElementAccessExpression => {
                self.element_of(node.expression(ast), question, names)?;
            }
            SyntaxKind::CallExpression => self.defined_result(node, question, names)?,
            _ => return None,
        }
        Some(())
    }

    /// The parts of the value of the variable that the identifier `node`
    /// names.
    fn defined_name(
        &mut self,
        node: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        let symbol = self.sure_value(node, names)?;
        if symbol == self.undefined_symbol {
            return None;
        }
        if question.own && symbol == question.parameter || self.is_tested(node, question, names) {
            return Some(());
        }
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() || is_optional(ast, declaration) {
            return None;
        }
        match declaration.kind(ast) {
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::ModuleDeclaration => Some(()),
            SyntaxKind::BindingElement => self.defined_element(declaration, question, names),
            SyntaxKind::VariableDeclaration
                if declaration.type_(ast).is_nil()
                    && declaration.parent(ast).parent(ast).kind(ast)
                        == SyntaxKind::ForOfStatement =>
            {
                let iterated = declaration.parent(ast).parent(ast).expression(ast);
                self.element_of(iterated, question, names)
            }
            _ => self.defined_declaration(declaration, Given::default(), question),
        }
    }

    /// The parts of the value that the declaration `declaration` of a
    /// variable or a member gives; a member's type parameters are read from
    /// `given`.
    fn defined_declaration(
        &mut self,
        declaration: Node,
        given: Given,
        question: &mut Question,
    ) -> Option<()> {
        let ast = self.ast;
        if is_optional(ast, declaration) {
            return None;
        }
        match declaration.kind(ast) {
            SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::EnumMember => return Some(()),
            SyntaxKind::GetAccessor => {
                let result = declaration.type_(ast);
                if result.is_nil() {
                    // (A subclass's may give another value of its type.)
                    question.own = false;
                    return self.returned(declaration, question);
                }
                question.type_(result, given);
                return Some(());
            }
            _ => {}
        }
        match self.declared_type(declaration)? {
            Written::Type(stated) => question.type_(stated, given),
            Written::Value(value) if self.is_a_constant(declaration) => question.value(value),
            Written::Value(value) => question.typing(value),
            Written::Number | Written::Primitive | Written::Array => {}
        }
        Some(())
    }

    /// Whether `declaration` declares a `const`, whose value is its
    /// initializer's.
    fn is_a_constant(&mut self, declaration: Node) -> bool {
        let ast = self.ast;
        matches!(
            declaration.kind(ast),
            SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
        ) && self.is_constant_variable(declaration.symbol(ast))
    }

    /// The parts of the value that the pattern's element `element` binds:
    /// its default's, or the member's or the element's of what the pattern
    /// takes apart, a declaration's.
    fn defined_element(
        &mut self,
        element: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        if element.initializer(ast).is_some() {
            question.own &= self.is_a_constant(element);
            question.value(element.initializer(ast));
            return Some(());
        }
        // (A rest is an object or an array.)
        if element.dot_dot_dot_token(ast).is_some() {
            return Some(());
        }
        let pattern = element.parent(ast);
        let declaration = pattern.parent(ast);
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
        ) {
            return None;
        }
        let whole = if declaration.type_(ast).is_some() {
            Written::Type(declaration.type_(ast))
        } else {
            let initializer = declaration.initializer(ast);
            // (A context types a callback's parameter first.)
            if initializer.is_nil() || declaration.kind(ast) == SyntaxKind::Parameter {
                return None;
            }
            self.written_type(initializer, names, &mut question.budget)?
        };
        if pattern.kind(ast) == SyntaxKind::ArrayBindingPattern {
            return self.element_of_type(whole, question, names);
        }
        let written = element.property_name(ast);
        let name = if written.is_some() {
            written
        } else {
            element.name(ast)
        };
        if name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        if let Some(literal) = self.object_literal(whole) {
            question.own &= self.keeps_its_member(declaration.initializer(ast), name, names);
            return self.literal_member(literal, name, question);
        }
        let member = self.written_member(Node::NIL, whole, name, names, &mut question.budget)?;
        self.defined_declaration(member, given_by(whole), question)
    }

    /// Whether the member `name` of the value of `object`, a constant that
    /// an object literal initializes, has the value it has there: nothing
    /// in the program writes a member of its name.
    fn keeps_its_member(&mut self, object: Node, name: Node, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let object = skip_parentheses(ast, object);
        if object.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let Some(symbol) = self.sure_value(object, names) else {
            return false;
        };
        let declaration = self.sym(symbol).value_declaration;
        declaration.is_some()
            && self.is_a_constant(declaration)
            && !self.writes_a_member(&name.text_name(ast))
    }

    /// The object literal that a value of the written type `stated` is.
    fn object_literal(&self, stated: Written) -> Option<Node> {
        match stated {
            Written::Value(value) if self.is_kind(value, SyntaxKind::ObjectLiteralExpression) => {
                Some(value)
            }
            _ => None,
        }
    }

    /// The parts of the member `name` of the object literal `literal`: its
    /// value there, where no spread and no computed name may give another.
    fn literal_member(&mut self, literal: Node, name: Node, question: &mut Question) -> Option<()> {
        let ast = self.ast;
        let mut found = None;
        for property in literal.properties(ast) {
            charge(&mut question.budget)?;
            let own = match property.kind(ast) {
                SyntaxKind::PropertyAssignment
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor => property.name(ast),
                _ => return None,
            };
            if own.kind(ast) == SyntaxKind::ComputedPropertyName {
                return None;
            }
            if own.text(ast) == name.text(ast) && !self.is_kind(property, SyntaxKind::SetAccessor) {
                found = Some(property);
            }
        }
        let property = found?;
        match property.kind(ast) {
            SyntaxKind::PropertyAssignment => question.value(property.initializer(ast)),
            SyntaxKind::ShorthandPropertyAssignment => question.value(property.name(ast)),
            _ => return self.defined_declaration(property, Given::default(), question),
        }
        Some(())
    }

    /// The parts of what the function `function`, of no declared result,
    /// returns.
    fn returned(&mut self, function: Node, question: &mut Question) -> Option<()> {
        for value in self.returned_values(function, &mut question.budget)? {
            question.value(value);
        }
        Some(())
    }

    /// The values that the function `function` returns: its body's, or each
    /// `return`'s, where its body's last statement is one or throws.
    pub(super) fn returned_values(&self, function: Node, budget: &mut usize) -> Option<Vec<Node>> {
        let ast = self.ast;
        if !is_function_like_declaration(ast, function)
            || get_function_flags(ast, function) != FunctionFlags::NORMAL
        {
            return None;
        }
        let body = function.body(ast);
        if body.is_nil() {
            return None;
        }
        if body.kind(ast) != SyntaxKind::Block {
            return Some(vec![body]);
        }
        let last = body.statements(ast).last()?;
        if !matches!(
            last.kind(ast),
            SyntaxKind::ReturnStatement | SyntaxKind::ThrowStatement
        ) {
            return None;
        }
        let mut values = Vec::new();
        let mut stack = vec![body];
        while let Some(node) = stack.pop() {
            charge(budget)?;
            if node.kind(ast) == SyntaxKind::ReturnStatement {
                let value = node.expression(ast);
                if value.is_nil() {
                    return None;
                }
                values.push(value);
                continue;
            }
            // (No expression but a function holds a `return`.)
            node.for_each_child(ast, |child| {
                if is_statement(ast, child)
                    && !is_function_like(ast, child)
                    && !is_class_like(ast, child)
                    || matches!(
                        child.kind(ast),
                        SyntaxKind::Block
                            | SyntaxKind::CaseBlock
                            | SyntaxKind::CaseClause
                            | SyntaxKind::DefaultClause
                            | SyntaxKind::CatchClause
                    )
                {
                    stack.push(child);
                }
                stack.len() > PARTS
            });
        }
        Some(values)
    }

    /// The parts of an element of the value of `expression`.
    fn element_of(
        &mut self,
        expression: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let stated = self.written_type(expression, names, &mut question.budget)?;
        self.element_of_type(stated, question, names)
    }

    fn element_of_type(
        &mut self,
        stated: Written,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let written = match stated {
            Written::Value(literal)
                if self.is_kind(literal, SyntaxKind::ArrayLiteralExpression) =>
            {
                for element in literal.elements(self.ast) {
                    charge(&mut question.budget)?;
                    question.typing(element);
                }
                return Some(());
            }
            Written::Type(node) => self.past_type_names(node, names, &mut question.budget)?,
            _ => {
                return self
                    .written_element(stated, names, &mut question.budget)
                    .map(|_| ());
            }
        };
        let ast = self.ast;
        match written.kind(ast) {
            // (Any of them: one of an optional or a rest element is not
            // told.)
            SyntaxKind::TupleType => {
                for element in written.elements(ast) {
                    charge(&mut question.budget)?;
                    question.type_(element, Given::default());
                }
                return Some(());
            }
            SyntaxKind::TypeReference
                if let Some(symbol) = self.sure_type(written.type_name(ast), names)
                    && self.is_one_of(symbol, &[&["Set", "ReadonlySet"]], names) =>
            {
                question.type_(written.type_arguments(ast).iter().next()?, Given::default());
                return Some(());
            }
            _ => {}
        }
        if let Written::Type(element) = self.written_element(stated, names, &mut question.budget)? {
            question.type_(element, Given::default());
        }
        Some(())
    }

    /// The parts of the value of the member that the property access `node`
    /// reads.
    fn defined_member(
        &mut self,
        node: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        let (object, name) = (node.expression(ast), node.name(ast));
        if let Some(member) = self.static_member(object, name, question, names) {
            return self.defined_declaration(member, Given::default(), question);
        }
        let stated = match self.receiver_type(object, question, names) {
            Some(stated) => stated,
            None => self.written_type(object, names, &mut question.budget)?,
        };
        if let Some(literal) = self.object_literal(stated) {
            question.own &= self.keeps_its_member(object, name, names);
            return self.literal_member(literal, name, question);
        }
        if matches!(name.text(ast), "length" | "size")
            && self.is_container(stated, names, &mut question.budget)
        {
            return Some(());
        }
        match self.written_member(object, stated, name, names, &mut question.budget) {
            Some(member) => self.defined_declaration(member, given_by(stated), question),
            // (A record's.)
            None => self.element_of_type(stated, question, names),
        }
    }

    /// The declaration of the member `name` of the namespace, the enum or
    /// the class that the identifier `object` names, of one alone.
    fn static_member(
        &mut self,
        object: Node,
        name: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<Node> {
        let ast = self.ast;
        if object.kind(ast) != SyntaxKind::Identifier || name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.sure_value(object, names)?;
        let data = self.sym(symbol);
        if !data
            .flags
            .intersects(SymbolFlags::VALUE_MODULE | SymbolFlags::ENUM | SymbolFlags::CLASS)
        {
            return None;
        }
        let member = if data.flags.intersects(SymbolFlags::VALUE_MODULE) {
            let budget = &mut question.budget;
            let member =
                self.written_member_of_module(symbol, &name.text_name(ast), names, budget)?;
            self.past_written_aliases(member, names, budget)?
        } else {
            self.symbols.get(data.exports, &name.text_name(ast))
        };
        if member.is_nil() {
            return None;
        }
        self.one_declaration(member)
    }

    /// The parts of the result of the call `call`: of each signature its
    /// callee declares.
    fn defined_result(
        &mut self,
        call: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        let called = skip_parentheses(ast, call.expression(ast));
        let mut receiver = None;
        if called.kind(ast) == SyntaxKind::PropertyAccessExpression
            && self
                .static_member(called.expression(ast), called.name(ast), question, names)
                .is_none()
        {
            let stated = self.receiver_type(called.expression(ast), question, names)?;
            // (What a string's or a number's method gives: a primitive, or
            // an array or iterator of such.)
            if self.is_primitive(stated, names, &mut question.budget) {
                return (!FINDS_NONE.contains(&called.name(ast).text(ast))).then_some(());
            }
            receiver = Some(stated);
        }
        let signatures = self.signatures_called(called, receiver, question, names)?;
        let own = question.own;
        // (Another function may be stored in a variable or a property, or
        // override a method.)
        question.own &= self.is_a_functions_name(called, names);
        for signature in signatures {
            charge(&mut question.budget)?;
            let result = signature.type_(ast);
            if result.is_nil() {
                self.returned(signature, question)?;
                continue;
            }
            let given = Given {
                call: Some((call, signature)),
                receiver: receiver.and_then(|stated| given_by(stated).receiver),
                own,
            };
            question.type_(result, given);
        }
        Some(())
    }

    /// Whether `called` names a function's declaration or a constant.
    fn is_a_functions_name(&mut self, called: Node, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        if called.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let Some(symbol) = self.sure_value(called, names) else {
            return false;
        };
        let declaration = self.sym(symbol).value_declaration;
        declaration.is_some()
            && (declaration.kind(ast) == SyntaxKind::FunctionDeclaration
                || self.is_a_constant(declaration))
    }

    /// The signatures that the callee `called` declares, a function's name
    /// or a member of a value of the written type `receiver` (`None`: of a
    /// namespace or a class); none that has no declaration.
    fn signatures_called(
        &mut self,
        called: Node,
        receiver: Option<Written>,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let declarations = match (called.kind(ast), receiver) {
            (SyntaxKind::Identifier, _) => {
                let symbol = self.sure_value(called, names)?;
                let declaration = self.sym(symbol).value_declaration;
                if declaration.is_some() && declaration.kind(ast) == SyntaxKind::FunctionDeclaration
                {
                    self.first_declarations(symbol)
                } else {
                    vec![declaration]
                }
            }
            (SyntaxKind::PropertyAccessExpression, None) => {
                vec![self.static_member(
                    called.expression(ast),
                    called.name(ast),
                    question,
                    names,
                )?]
            }
            (SyntaxKind::PropertyAccessExpression, Some(stated)) => {
                let (object, name) = (called.expression(ast), called.name(ast));
                self.member_declarations(object, stated, name, question, names)?
            }
            _ => return None,
        };
        let mut signatures = Vec::new();
        for declaration in declarations {
            charge(&mut question.budget)?;
            self.signatures_of(declaration, &mut signatures, question, names)?;
        }
        // (An overloaded function's implementation is no signature of it.)
        if signatures.iter().any(|at| at.body(ast).is_nil()) {
            signatures.retain(|at| at.body(ast).is_nil());
        }
        (!signatures.is_empty()).then_some(signatures)
    }

    /// The written type of the receiver `object` of a call: its own
    /// (`Self::written_type`), an array literal's, or what the one signature
    /// of a call states (`xs.map(f).join("")`), down the chain.
    fn receiver_type(
        &mut self,
        object: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<Written> {
        let ast = self.ast;
        // The calls of the chain that no declaration types by itself, from
        // the outermost in.
        let mut calls = Vec::new();
        let mut at = object;
        let mut stated = loop {
            charge(&mut question.budget)?;
            at = skip_parentheses(ast, at);
            match self.written_type(at, names, &mut question.budget) {
                Some(Written::Value(value))
                    if value.kind(ast) == SyntaxKind::ArrayLiteralExpression =>
                {
                    break Written::Array;
                }
                // (Of a call, what a primitive's method gives, a primitive or
                // an array: its signature tells which.)
                Some(Written::Array) if at.kind(ast) == SyntaxKind::CallExpression => {}
                Some(stated) => break stated,
                None => {}
            }
            if at.kind(ast) != SyntaxKind::CallExpression || is_optional_chain(ast, at) {
                return None;
            }
            let called = skip_parentheses(ast, at.expression(ast));
            calls.push(called);
            if called.kind(ast) != SyntaxKind::PropertyAccessExpression {
                return None;
            }
            at = called.expression(ast);
        };
        for called in calls.into_iter().rev() {
            let signatures = self.signatures_called(called, Some(stated), question, names)?;
            let [signature] = signatures.as_slice() else {
                return None;
            };
            let result = signature.type_(ast);
            if result.is_nil() {
                return None;
            }
            stated = Written::Type(result);
        }
        Some(stated)
    }

    /// The declarations of the member `name` of the object `object`, whose
    /// written type is `stated`: each overload of an array's, a library's
    /// or the program's.
    fn member_declarations(
        &mut self,
        object: Node,
        stated: Written,
        name: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let budget = &mut question.budget;
        if let Some(member) = self.written_member(object, stated, name, names, budget) {
            return Some(vec![member]);
        }
        let primitive = self.is_primitive(stated, names, budget);
        let holder = match stated {
            Written::Array => self.array_symbol(),
            _ if primitive => self.ty(self.global_string_type).symbol,
            Written::Type(stated) if self.is_an_array(stated, names, budget) => self.array_symbol(),
            Written::Type(stated) => self.written_holder(stated, names, budget)?,
            _ => return None,
        };
        if holder.is_nil() || name.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        // (A number's own, `toFixed`, are no string's.)
        let number = self.ty(self.global_number_type).symbol;
        let holders = if primitive {
            vec![holder, number]
        } else {
            vec![holder]
        };
        holders
            .into_iter()
            .filter(|holder| holder.is_some())
            .map(|holder| {
                self.symbols
                    .get(self.sym(holder).members, &name.text_name(ast))
            })
            .find(|member| member.is_some())
            .map(|member| self.first_declarations(member))
    }

    /// The declarations of `symbol` that a question reads ([`PARTS`]).
    fn first_declarations(&self, symbol: SymbolId) -> Vec<Node> {
        let declarations = self.sym(symbol).declarations.iter().copied();
        declarations.take(PARTS).collect()
    }

    /// The symbol of the library's `Array`.
    fn array_symbol(&self) -> SymbolId {
        self.ty(self.global_array_type).symbol
    }

    /// Whether the type node `stated` is an array's or a tuple's written
    /// with brackets, through aliases and `readonly`.
    fn is_an_array(
        &mut self,
        stated: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        self.past_type_names(stated, names, budget)
            .is_some_and(|at| self.is_kind(at, SyntaxKind::ArrayType))
    }

    fn is_kind(&self, node: Node, kind: SyntaxKind) -> bool {
        node.kind(self.ast) == kind
    }

    /// The type node `stated` past its parentheses, `readonly` and aliases
    /// with no type parameter.
    fn past_type_names(
        &mut self,
        stated: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<Node> {
        let ast = self.ast;
        let mut at = stated;
        loop {
            charge(budget)?;
            at = match at.kind(ast) {
                SyntaxKind::ParenthesizedType => at.type_(ast),
                SyntaxKind::TypeOperator if at.operator(ast) == SyntaxKind::ReadonlyKeyword => {
                    at.type_(ast)
                }
                SyntaxKind::TypeReference => match self.alias_of(at, names) {
                    Some(alias) => alias,
                    None => return Some(at),
                },
                _ => return Some(at),
            };
        }
    }

    /// Adds to `signatures` those of the value that `declaration` declares:
    /// itself a function's or a method's, the one its initializer is, or
    /// those its annotation states.
    fn signatures_of(
        &mut self,
        declaration: Node,
        signatures: &mut Vec<Node>,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        if declaration.is_nil() || is_optional(ast, declaration) {
            return None;
        }
        if matches!(
            declaration.kind(ast),
            SyntaxKind::FunctionDeclaration
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::MethodSignature
        ) {
            signatures.push(declaration);
            return Some(());
        }
        let stated = match self.declared_type(declaration)? {
            Written::Type(stated) => stated,
            Written::Value(value)
                if matches!(
                    value.kind(ast),
                    SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
                ) =>
            {
                signatures.push(value);
                return Some(());
            }
            _ => return None,
        };
        let stated = self.past_type_names(stated, names, &mut question.budget)?;
        if stated.kind(ast) == SyntaxKind::FunctionType {
            signatures.push(stated);
            return Some(());
        }
        // (An object that is called: `String(x)`.)
        let holder = self.written_holder(stated, names, &mut question.budget)?;
        for declaration in self.first_declarations(holder) {
            charge(&mut question.budget)?;
            if !matches!(
                declaration.kind(ast),
                SyntaxKind::InterfaceDeclaration | SyntaxKind::TypeLiteral
            ) {
                return None;
            }
            for member in declaration.members(ast) {
                charge(&mut question.budget)?;
                if member.kind(ast) == SyntaxKind::CallSignature {
                    signatures.push(member);
                }
            }
        }
        Some(())
    }

    /// The parts of the type node `node`, whose type parameters are read
    /// from `given`: none of a keyword's, a literal's, an object's, a
    /// function's or an array's type, of a class's, an interface's or an
    /// enum's name; an alias's type; the members of a union and an
    /// intersection.
    fn defined_type(
        &mut self,
        node: Node,
        given: Given,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ParenthesizedType => question.type_(node.type_(ast), given),
            SyntaxKind::NamedTupleMember
                if node.question_token(ast).is_nil() && node.dot_dot_dot_token(ast).is_nil() =>
            {
                question.type_(node.type_(ast), given);
            }
            SyntaxKind::UnionType | SyntaxKind::IntersectionType => {
                for part in node.types(ast).nodes(ast).iter().take(PARTS) {
                    question.type_(part, given);
                }
            }
            SyntaxKind::TypeOperator
            | SyntaxKind::ArrayType
            | SyntaxKind::TupleType
            | SyntaxKind::TypeLiteral
            | SyntaxKind::FunctionType
            | SyntaxKind::ConstructorType
            | SyntaxKind::TemplateLiteralType
            | SyntaxKind::LiteralType
            | SyntaxKind::StringKeyword
            | SyntaxKind::NumberKeyword
            | SyntaxKind::BooleanKeyword
            | SyntaxKind::BigIntKeyword
            | SyntaxKind::SymbolKeyword
            | SyntaxKind::ObjectKeyword
            | SyntaxKind::NeverKeyword
            | SyntaxKind::ThisType => {}
            // (A guard's result; an assertion gives none.)
            SyntaxKind::TypePredicate if node.asserts_modifier(ast).is_nil() => {}
            SyntaxKind::TypeReference => {
                if let Some(alias) = self.alias_of(node, names) {
                    question.type_(alias, Given::default());
                    return Some(());
                }
                let symbol = self.sure_type(node.type_name(ast), names)?;
                let flags = self.sym(symbol).flags;
                if flags.intersects(SymbolFlags::TYPE_PARAMETER) {
                    return self.defined_parameter(symbol, given, question, names);
                }
                if flags.intersects(SymbolFlags::INTERFACE | SymbolFlags::CLASS | SymbolFlags::ENUM)
                    || self.is_one_of(symbol, &[&DEFINED], names)
                {
                    return Some(());
                }
                if !self.is_one_of(symbol, &[&OF_FIRST], names) {
                    return None;
                }
                question.type_(node.type_arguments(ast).iter().next()?, given);
            }
            _ => return None,
        }
        Some(())
    }

    /// The parts of the type that `given` gives the type parameter
    /// `symbol`: a type argument written at the call or in the receiver's
    /// type, or the arguments it is inferred from.
    fn defined_parameter(
        &mut self,
        symbol: SymbolId,
        given: Given,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        let declaration = self.one_declaration(symbol)?;
        let owner = declaration.parent(ast);
        let index = owner
            .type_parameters(ast)
            .iter()
            .take(PARTS)
            .position(|parameter| parameter == declaration)?;
        let Some((call, signature)) = given.call.filter(|&(_, signature)| signature == owner)
        else {
            // (The receiver's class's or interface's.)
            let at = self.past_type_names(given.receiver?, names, &mut question.budget)?;
            let argument = match at.kind(ast) {
                SyntaxKind::ArrayType => {
                    (self.array_symbol() == owner.symbol(ast)).then(|| at.element_type(ast))?
                }
                SyntaxKind::TypeReference
                    if self.sure_type(at.type_name(ast), names)? == owner.symbol(ast) =>
                {
                    at.type_arguments(ast).iter().nth(index)?
                }
                _ => return None,
            };
            question.type_(argument, Given::default());
            return Some(());
        };
        let stated = call.type_arguments(ast);
        if stated.len() > 0 {
            question.type_(stated.iter().nth(index)?, Given::default());
            return Some(());
        }
        let mut inferred = false;
        let mut arguments = call.arguments(ast).iter();
        for parameter in signature.parameters(ast) {
            charge(&mut question.budget)?;
            let argument = arguments.next();
            let stated = parameter.type_(ast);
            if stated.is_nil() || !self.mentions(stated, symbol, question, names)? {
                continue;
            }
            let argument = argument?;
            if argument.kind(ast) == SyntaxKind::SpreadElement {
                return None;
            }
            if self.is_the_parameter(stated, symbol, names) {
                // (The result is of the type of the value taken now, whatever
                // the argument's variable may hold later.)
                question.parts.push(Part::Value(argument, given.own));
                inferred = true;
            } else if !self.takes_the_parameter(stated, argument, symbol, names) {
                return None;
            }
        }
        inferred.then_some(())
    }

    /// Whether the type node `stated` is the type parameter `symbol` alone.
    fn is_the_parameter(
        &mut self,
        stated: Node,
        symbol: SymbolId,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        stated.is_some()
            && stated.kind(self.ast) == SyntaxKind::TypeReference
            && self.sure_type(stated.type_name(self.ast), names) == Some(symbol)
    }

    /// Whether the type node `stated` names the type parameter `symbol`.
    fn mentions(
        &mut self,
        stated: Node,
        symbol: SymbolId,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<bool> {
        let ast = self.ast;
        let mut stack = vec![stated];
        while let Some(node) = stack.pop() {
            charge(&mut question.budget)?;
            if self.is_the_parameter(node, symbol, names) {
                return Some(true);
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                // (More than the budget reads end it.)
                stack.len() > PARTS
            });
        }
        Some(false)
    }

    /// Whether `argument`, a callback for a parameter of the type node
    /// `stated`, gives no type to the type parameter `symbol`: it writes no
    /// type itself, and one of its own parameters takes its type from it, so
    /// TypeScript has inferred it from the other arguments before the
    /// callback's result, which it then holds to it.
    fn takes_the_parameter(
        &mut self,
        stated: Node,
        argument: Node,
        symbol: SymbolId,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        let ast = self.ast;
        if stated.kind(ast) != SyntaxKind::FunctionType
            || !is_function_expression_or_arrow_function(ast, argument)
            || argument.type_(ast).is_some()
            || argument
                .parameters(ast)
                .iter()
                .take(PARTS)
                .any(|own| own.type_(ast).is_some() || own.initializer(ast).is_some())
        {
            return false;
        }
        let own = argument.parameters(ast).len();
        stated
            .parameters(ast)
            .iter()
            .take(own.min(PARTS))
            .any(|parameter| self.is_the_parameter(parameter.type_(ast), symbol, names))
    }

    /// Whether the variable or the path of properties `node` is not
    /// `undefined` by the test of the branch it is in, or by one whose
    /// branch leaves before it (`if (x === undefined) { return; }`): of a
    /// constant, or a parameter nothing assigns, any such test; of another,
    /// whose value a call or a write may change, the one that runs right
    /// before it (`if (o.v !== undefined) { p = o.v; … }`).
    fn is_tested(
        &mut self,
        node: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        std::mem::swap(&mut question.budget, &mut question.tests);
        let tested = self.tests_around(node, question, names).is_some();
        std::mem::swap(&mut question.budget, &mut question.tests);
        tested
    }

    fn tests_around(
        &mut self,
        node: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<()> {
        let ast = self.ast;
        let constant = self.is_unchanged(node, names);
        // (Whether nothing runs between the test and the read.)
        let mut next = true;
        let mut at = node;
        loop {
            charge(&mut question.budget)?;
            if !next && !constant || self.runs_from_the_start(at) {
                return None;
            }
            let holder = at.parent(ast);
            if holder.is_nil() {
                return None;
            }
            // The test, and whether it holds at `node`.
            let test = match holder.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::ExpressionStatement => None,
                SyntaxKind::BinaryExpression if holder.right(ast) == at => {
                    match holder.operator_token(ast).kind(ast) {
                        // (The target of an assignment around it runs before
                        // it: `ys[f()] = p = q`.)
                        SyntaxKind::EqualsToken => {
                            next &= self.is_kind(holder.left(ast), SyntaxKind::Identifier);
                            None
                        }
                        SyntaxKind::AmpersandAmpersandToken => Some((holder.left(ast), true)),
                        SyntaxKind::BarBarToken => Some((holder.left(ast), false)),
                        _ => {
                            next = false;
                            None
                        }
                    }
                }
                SyntaxKind::ConditionalExpression if holder.condition(ast) != at => {
                    Some((holder.condition(ast), holder.when_true(ast) == at))
                }
                SyntaxKind::IfStatement if holder.expression(ast) != at => {
                    Some((holder.expression(ast), holder.then_statement(ast) == at))
                }
                SyntaxKind::Block => {
                    if self.is_tested_before(at, holder, node, constant, question, names)? {
                        return Some(());
                    }
                    next &= holder.statements(ast).iter().next() == Some(at);
                    None
                }
                _ => {
                    next = false;
                    None
                }
            };
            if let Some(test) = test
                && self.tells_defined(test, node, constant, question, names)?
            {
                return Some(());
            }
            // (Of a test that tells nothing of it, a part may change it.)
            next &= test.is_none();
            at = holder;
        }
    }

    /// Whether `at` is a function that may run before the statements before
    /// it (a declaration's, hoisted), or that TypeScript types by no test
    /// around it, as any but an arrow, a function's expression and the
    /// methods and accessors of an object's or a class's expression.
    fn runs_from_the_start(&self, at: Node) -> bool {
        let ast = self.ast;
        is_function_like(ast, at)
            && !is_function_expression_or_arrow_function(ast, at)
            && !is_object_literal_or_class_expression_method_or_accessor(ast, at)
            || self.is_kind(at, SyntaxKind::ClassDeclaration)
    }

    /// Whether a statement of the block `block` before `statement` leaves it
    /// where `node` is `undefined`: any, of a `constant` one, else the one
    /// right before it.
    fn is_tested_before(
        &mut self,
        statement: Node,
        block: Node,
        node: Node,
        constant: bool,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<bool> {
        let ast = self.ast;
        let mut last = None;
        for before in block.statements(ast) {
            charge(&mut question.budget)?;
            let at_end = before == statement;
            // (Of one that may change, the last alone.)
            let asked = if constant && !at_end {
                Some(before)
            } else if at_end && !constant {
                last
            } else {
                None
            };
            if let Some(asked) = asked
                && self.is_kind(asked, SyntaxKind::IfStatement)
                && asked.else_statement(ast).is_nil()
                && self.leaves(asked.then_statement(ast))
                && self.tells_defined(
                    (asked.expression(ast), false),
                    node,
                    constant,
                    question,
                    names,
                )?
            {
                return Some(true);
            }
            if at_end {
                break;
            }
            last = Some(before);
        }
        Some(false)
    }

    /// Whether the statement `statement` leaves the block it is in: a
    /// `return`, a `throw`, a `break` or a `continue`, or a block that ends
    /// with one.
    fn leaves(&self, statement: Node) -> bool {
        let ast = self.ast;
        let last = if self.is_kind(statement, SyntaxKind::Block) {
            statement.statements(ast).last()
        } else {
            Some(statement)
        };
        last.is_some_and(|last| {
            matches!(
                last.kind(ast),
                SyntaxKind::ReturnStatement
                    | SyntaxKind::ThrowStatement
                    | SyntaxKind::BreakStatement
                    | SyntaxKind::ContinueStatement
            )
        })
    }

    /// Whether the identifier `node` names a constant, or a parameter that
    /// nothing assigns.
    fn is_unchanged(&mut self, node: Node, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let Some(symbol) = self.sure_value(node, names) else {
            return false;
        };
        let declaration = self.sym(symbol).value_declaration;
        self.is_constant_variable(symbol)
            || declaration.is_some()
                && declaration.kind(ast) == SyntaxKind::Parameter
                && !self.is_symbol_assigned(symbol)
    }

    /// Whether the condition `test`, where it holds or does not (the pair's
    /// second), tells that `node` is not `undefined`: by any operand of an
    /// `&&` that holds, or of a `||` that does not, where `node` is
    /// `constant`, by the last to run where it is not.
    fn tells_defined(
        &mut self,
        test: (Node, bool),
        node: Node,
        constant: bool,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<bool> {
        let ast = self.ast;
        let mut stack = vec![test];
        while let Some((part, holds)) = stack.pop() {
            charge(&mut question.budget)?;
            let both = if holds {
                SyntaxKind::AmpersandAmpersandToken
            } else {
                SyntaxKind::BarBarToken
            };
            if part.kind(ast) == SyntaxKind::ParenthesizedExpression {
                stack.push((part.expression(ast), holds));
            } else if part.kind(ast) == SyntaxKind::PrefixUnaryExpression
                && part.operator(ast) == SyntaxKind::ExclamationToken
            {
                stack.push((part.operand(ast), !holds));
            } else if part.kind(ast) == SyntaxKind::BinaryExpression
                && part.operator_token(ast).kind(ast) == both
            {
                if constant {
                    stack.push((part.left(ast), holds));
                }
                stack.push((part.right(ast), holds));
            } else if let Some(tested) = self.tested_by(part, holds, names)
                && self.is_same_path(tested, node, question, names)?
            {
                return Some(true);
            }
        }
        Some(false)
    }

    /// What the comparison or the value `test` tells is not `undefined`
    /// where it holds, or where it does not (`holds`).
    fn tested_by(&mut self, test: Node, holds: bool, names: &mut WrittenNames<'_>) -> Option<Node> {
        let ast = self.ast;
        if test.kind(ast) != SyntaxKind::BinaryExpression {
            return holds.then_some(test);
        }
        let (left, right) = (test.left(ast), test.right(ast));
        // (`!=` compares like `!==` in this language profile, so `!= null`
        // tells nothing of `undefined`.)
        let equal = match test.operator_token(ast).kind(ast) {
            SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::EqualsEqualsToken => holds,
            SyntaxKind::ExclamationEqualsEqualsToken | SyntaxKind::ExclamationEqualsToken => !holds,
            _ => return None,
        };
        if left.kind(ast) == SyntaxKind::TypeOfExpression {
            let undefined =
                is_string_literal_like(ast, right).then(|| right.text(ast) == "undefined")?;
            return (equal != undefined).then(|| skip_parentheses(ast, left.expression(ast)));
        }
        let none = right.kind(ast) == SyntaxKind::Identifier
            && self.sure_value(right, names) == Some(self.undefined_symbol);
        (none && !equal).then(|| skip_parentheses(ast, left))
    }

    /// Whether `one` and `other` are the same variable, or the same path of
    /// declared properties (no getter's) from one.
    fn is_same_path(
        &mut self,
        one: Node,
        other: Node,
        question: &mut Question,
        names: &mut WrittenNames<'_>,
    ) -> Option<bool> {
        let ast = self.ast;
        let (mut one, mut other) = (one, other);
        loop {
            charge(&mut question.budget)?;
            if one.kind(ast) != other.kind(ast) {
                return Some(false);
            }
            match one.kind(ast) {
                SyntaxKind::Identifier => {
                    let symbol = self.sure_value(one, names);
                    return Some(symbol.is_some() && symbol == self.sure_value(other, names));
                }
                SyntaxKind::ThisKeyword => return Some(true),
                SyntaxKind::PropertyAccessExpression => {
                    let (object, name) = (one.expression(ast), one.name(ast));
                    if name.text(ast) != other.name(ast).text(ast) {
                        return Some(false);
                    }
                    let budget = &mut question.budget;
                    let stated = self.written_type(object, names, budget)?;
                    let member = self.written_member(object, stated, name, names, budget)?;
                    if !matches!(
                        member.kind(ast),
                        SyntaxKind::PropertySignature
                            | SyntaxKind::PropertyDeclaration
                            | SyntaxKind::Parameter
                    ) {
                        return Some(false);
                    }
                    (one, other) = (object, other.expression(ast));
                }
                _ => return Some(false),
            }
        }
    }
}

/// What a member's type parameters are read from, of a value of the written
/// type `stated`.
fn given_by(stated: Written) -> Given {
    Given {
        call: None,
        receiver: match stated {
            Written::Type(node) => Some(node),
            _ => None,
        },
        own: false,
    }
}
