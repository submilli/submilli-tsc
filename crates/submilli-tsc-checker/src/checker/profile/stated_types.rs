//! The type of an expression that the program's annotations alone state,
//! with the checker's own type operations (row `closure-parameter-default`,
//! O-194, I-881, D-1009): what [`super::defined_values`] asks of a value
//! that its reading of the declarations does not follow (an inherited
//! member, a union's, a `new`'s, a `Map`'s entry, a callback's parameter,
//! the result of a generic function's callback, a computed type).
//!
//! The question is asked while the checker types a read, and the type of
//! an expression may be asked for by that very question. So no expression
//! is checked here: an expression has the type of the annotation that
//! declares it, of the member of such a type (which its own annotation
//! gives, whatever the heritage, the union or the type arguments), of the
//! instance of the class it makes, or of the result a signature states,
//! instantiated by the types so stated of the arguments; and a function of
//! no written result the types so stated of what it returns. What a
//! type node, and an operation on types, may ask for is `named_types`'s to
//! tell: one that may ask for an expression's type states nothing. A
//! variable has its declared type: no narrowing is asked for, so the type is
//! that of every value the expression may have.
//!
//! Each question reads at most a budget of nodes, down at most
//! [`DEPTH`] expressions.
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

use super::named_types::Asks;
use super::written_types::{
    TYPE_BUDGET, WrittenNames, charge, is_optional, makes_a_number, past_const_assertions,
};
use crate::prelude::*;

/// Most expressions one of which is typed by the next.
const DEPTH: usize = 24;

/// Most signatures a call may choose among, and members of a union asked.
const WAYS: usize = 32;

/// One question: the parameter asked about, whose own type is what is
/// asked for, and what is left of its budget.
pub(super) struct Stated {
    parameter: SymbolId,
    budget: usize,
    depth: usize,
}

impl Stated {
    pub(super) const fn new(parameter: SymbolId) -> Stated {
        Stated {
            parameter,
            budget: TYPE_BUDGET,
            depth: DEPTH,
        }
    }
}

impl Checker<'_> {
    /// Whether the annotations of the program tell that no value of the
    /// expression `node` is `undefined`.
    pub(super) fn states_defined(
        &mut self,
        node: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        // (A question that failed on its way down leaves its depth.)
        question.depth = DEPTH;
        self.stated_type(node, question, names)
            .is_some_and(|stated| self.holds_no_undefined(stated))
    }

    /// Whether the annotations tell that no element that a loop over the
    /// expression `node` gives is `undefined`.
    pub(super) fn iterates_stated(
        &mut self,
        node: Node,
        parameter: SymbolId,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        self.stated_type(node, &mut Stated::new(parameter), names)
            .and_then(|iterated| self.stated_iteration(iterated, names))
            .is_some_and(|stated| self.holds_no_undefined(stated))
    }

    /// Whether no value of the type `stated` is `undefined`, a type
    /// parameter's by its constraint.
    fn holds_no_undefined(&mut self, stated: TypeId) -> bool {
        !self.has_type_facts(stated, TypeFacts::EQ_UNDEFINED)
    }

    /// The type that the annotations state of the expression `node`.
    fn stated_type(
        &mut self,
        node: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        charge(&mut question.budget)?;
        question.depth = question.depth.checked_sub(1)?;
        let stated = self.stated_expression(node, question, names);
        question.depth = question.depth.saturating_add(1);
        stated
    }

    fn stated_expression(
        &mut self,
        node: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let ast = self.ast;
        if is_optional_chain(ast, node) {
            return None;
        }
        Some(match node.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression => {
                let stated = self.stated_type(node.expression(ast), question, names)?;
                if node.kind(ast) == SyntaxKind::NonNullExpression {
                    self.get_type_with_facts(stated, TypeFacts::NE_UNDEFINED_OR_NULL)
                } else {
                    stated
                }
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                if is_const_assertion(ast, node) {
                    self.stated_type(node.expression(ast), question, names)?
                } else {
                    self.stated_node(node.type_(ast), names)?
                }
            }
            SyntaxKind::ConditionalExpression => {
                let one = self.stated_type(node.when_true(ast), question, names)?;
                let other = self.stated_type(node.when_false(ast), question, names)?;
                self.get_union_type(&[one, other])
            }
            SyntaxKind::BinaryExpression => self.stated_operation(node, question, names)?,
            SyntaxKind::NumericLiteral => self.number_type,
            SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::TypeOfExpression => self.string_type,
            SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword => self.boolean_type,
            SyntaxKind::NullKeyword => self.null_type,
            SyntaxKind::PrefixUnaryExpression => match node.operator(ast) {
                SyntaxKind::ExclamationToken => self.boolean_type,
                _ => self.number_type,
            },
            SyntaxKind::PostfixUnaryExpression => self.number_type,
            SyntaxKind::Identifier => {
                let symbol = self.sure_value(node, names)?;
                self.stated_symbol(symbol, question, names)?
            }
            SyntaxKind::ThisKeyword => self.stated_this(node, names)?,
            // (Its signature's type: no body is checked for it.)
            SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::MethodDeclaration => {
                let symbol = node.symbol(ast);
                if self.has_computed_members(symbol) {
                    return None;
                }
                self.get_type_of_symbol(symbol)
            }
            SyntaxKind::PropertyAccessExpression => {
                self.stated_access(node, node.name(ast), question, names)?
            }
            SyntaxKind::ElementAccessExpression => {
                let key = skip_parentheses(ast, node.argument_expression(ast));
                if is_string_literal_like(ast, key) {
                    self.stated_access(node, key, question, names)?
                } else {
                    let object = self.stated_type(node.expression(ast), question, names)?;
                    let place = if key.kind(ast) == SyntaxKind::NumericLiteral {
                        key.text(ast).parse().ok()
                    } else {
                        None
                    };
                    self.stated_element(object, place)?
                }
            }
            SyntaxKind::CallExpression => {
                let called = self.stated_type(node.expression(ast), question, names)?;
                self.stated_result(node, called, SignatureKind::CALL, question, names)?
            }
            SyntaxKind::NewExpression => {
                let called = self.stated_type(node.expression(ast), question, names)?;
                self.stated_result(node, called, SignatureKind::CONSTRUCT, question, names)?
            }
            _ => return None,
        })
    }

    /// The type of what the operator of the binary expression `node`
    /// gives.
    fn stated_operation(
        &mut self,
        node: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let ast = self.ast;
        // (What the left operand is where it is the value, and where not.)
        let (kept, passed) = match node.operator_token(ast).kind(ast) {
            SyntaxKind::PlusToken => return Some(self.string_or_number_type),
            SyntaxKind::QuestionQuestionToken => (
                TypeFacts::NE_UNDEFINED_OR_NULL,
                TypeFacts::EQ_UNDEFINED_OR_NULL,
            ),
            SyntaxKind::BarBarToken => (TypeFacts::TRUTHY, TypeFacts::FALSY),
            SyntaxKind::AmpersandAmpersandToken => (TypeFacts::FALSY, TypeFacts::TRUTHY),
            SyntaxKind::EqualsEqualsToken
            | SyntaxKind::EqualsEqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken
            | SyntaxKind::ExclamationEqualsEqualsToken
            | SyntaxKind::LessThanToken
            | SyntaxKind::LessThanEqualsToken
            | SyntaxKind::GreaterThanToken
            | SyntaxKind::GreaterThanEqualsToken
            | SyntaxKind::InKeyword
            | SyntaxKind::InstanceOfKeyword => return Some(self.boolean_type),
            SyntaxKind::EqualsToken | SyntaxKind::CommaToken => {
                return self.stated_type(node.right(ast), question, names);
            }
            kind => return makes_a_number(kind).then_some(self.number_type),
        };
        let left = self.stated_type(node.left(ast), question, names)?;
        // (Whether an object may be falsy asks for its members.)
        if kept != TypeFacts::NE_UNDEFINED_OR_NULL
            && !self.is_written_out(left, &mut question.budget, names)
        {
            return None;
        }
        if !self.has_type_facts(left, passed) {
            return Some(left);
        }
        let left = self.get_type_with_facts(left, kept);
        let right = self.stated_type(node.right(ast), question, names)?;
        Some(self.get_union_type(&[left, right]))
    }

    /// Whether an assignment gives the function `symbol` a member by a key
    /// that is no literal (`f[k] = 1`), whose type its own asks for.
    fn has_computed_members(&self, symbol: SymbolId) -> bool {
        symbol.is_some()
            && self
                .symbols
                .get(
                    self.sym(symbol).exports,
                    &Name::INTERNAL_ASSIGNMENT_DECLARATION,
                )
                .is_some()
    }

    /// The type of the type node `node`, where it asks for no expression's
    /// ([`Checker::asks_no_expression`]).
    fn stated_node(&mut self, node: Node, names: &mut WrittenNames<'_>) -> Option<TypeId> {
        self.asks_no_expression(node, names)
            .then(|| self.get_type_from_type_node(node))
    }

    /// The declared type of the variable, the function, the class, the enum
    /// or the namespace `symbol`.
    fn stated_symbol(
        &mut self,
        symbol: SymbolId,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        if symbol == question.parameter || symbol == self.undefined_symbol {
            return None;
        }
        let ast = self.ast;
        let data = self.sym(symbol);
        if data.flags.intersects(
            SymbolFlags::FUNCTION
                | SymbolFlags::CLASS
                | SymbolFlags::ENUM
                | SymbolFlags::VALUE_MODULE,
        ) {
            let declaration = data.value_declaration;
            let enums: Vec<Node> = data
                .declarations
                .iter()
                .copied()
                .filter(|declaration| declaration.kind(ast) == SyntaxKind::EnumDeclaration)
                .collect();
            let of_enum = enums
                .into_iter()
                .all(|declaration| self.is_constant_enum(declaration));
            // (A class's type is its base's too.)
            if !of_enum
                || self.has_computed_members(symbol)
                || declaration.is_some()
                    && is_class_like(ast, declaration)
                    && !self.asks_no_expression(declaration, names)
            {
                return None;
            }
            return Some(self.get_type_of_symbol(symbol));
        }
        let declaration = data.value_declaration;
        self.stated_declaration(declaration, question, names)
    }

    /// The type of the variable or the parameter that `declaration`
    /// declares: its annotation's, its initializer's, the element's or the
    /// member's of what a loop or a pattern takes apart, or the one a
    /// context gives a function's parameter.
    fn stated_declaration(
        &mut self,
        declaration: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let ast = self.ast;
        charge(&mut question.budget)?;
        if declaration.is_nil() || is_optional(ast, declaration) {
            return None;
        }
        match declaration.kind(ast) {
            SyntaxKind::BindingElement => {
                return self.stated_binding(declaration, question, names);
            }
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter => {}
            _ => return None,
        }
        if declaration.type_(ast).is_some() {
            return self.stated_node(declaration.type_(ast), names);
        }
        if declaration.kind(ast) == SyntaxKind::Parameter {
            // (One with a default has the context's type first.)
            return self.stated_by_context(declaration, question, names);
        }
        let statement = declaration.parent(ast).parent(ast);
        match statement.kind(ast) {
            SyntaxKind::ForInStatement => return Some(self.string_type),
            SyntaxKind::ForOfStatement => {
                let iterated = self.stated_type(statement.expression(ast), question, names)?;
                return self.stated_iteration(iterated, names);
            }
            _ => {}
        }
        let initializer = declaration.initializer(ast);
        if initializer.is_nil() {
            return None;
        }
        let stated = self.stated_type(initializer, question, names)?;
        // (`let x = null` is typed by its assignments.)
        (!self.ty(stated).flags.intersects(TypeFlags::NULLABLE)).then_some(stated)
    }

    /// The type of the variable that the pattern's element `element` binds,
    /// of no default.
    fn stated_binding(
        &mut self,
        element: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let ast = self.ast;
        if element.initializer(ast).is_some() || element.dot_dot_dot_token(ast).is_some() {
            return None;
        }
        question.depth = question.depth.checked_sub(1)?;
        let pattern = element.parent(ast);
        let whole = self.stated_declaration(pattern.parent(ast), question, names);
        question.depth = question.depth.saturating_add(1);
        let whole = whole?;
        if pattern.kind(ast) == SyntaxKind::ArrayBindingPattern {
            let place = pattern
                .elements(ast)
                .iter()
                .take(TYPE_BUDGET)
                .position(|other| other == element);
            return self.stated_element(whole, place);
        }
        let written = element.property_name(ast);
        let name = if written.is_some() {
            written
        } else {
            element.name(ast)
        };
        if !matches!(
            name.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::StringLiteral
        ) {
            return None;
        }
        self.member_stated(whole, &name.text_name(ast), question, names)
    }

    /// The instance type of the class whose member's body reads `node`, a
    /// `this` that the member writes no type of.
    fn stated_this(&mut self, node: Node, names: &mut WrittenNames<'_>) -> Option<TypeId> {
        let ast = self.ast;
        let member = find_ancestor(ast, node, |at| {
            is_function_like(ast, at) && at.kind(ast) != SyntaxKind::ArrowFunction
                || is_class_like(ast, at)
        });
        let class = if member.is_some() {
            member.parent(ast)
        } else {
            Node::NIL
        };
        if class.is_nil()
            || !is_class_like(ast, class)
            || is_static(ast, member)
            || is_function_like(ast, member) && get_this_parameter(ast, member).is_some()
            || !self.asks_no_expression(class, names)
        {
            return None;
        }
        let symbol = class.symbol(ast);
        Some(self.get_declared_type_of_symbol(symbol))
    }

    /// The type of the property `name` (an identifier or a literal) that the
    /// access `node` reads.
    fn stated_access(
        &mut self,
        node: Node,
        name: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let object = node.expression(ast);
        let name = name.text_name(ast);
        if let Some(literal) = self.literal_held(object, question, names) {
            let value = self.literal_value(literal, &name, question)?;
            return self.stated_type(value, question, names);
        }
        let object = self.stated_type(object, question, names)?;
        self.member_stated(object, &name, question, names)
    }

    /// The object literal that types the value of `node`: the initializer of
    /// the variable of no annotation, or the member of such a literal, that
    /// it reads.
    fn literal_held(
        &mut self,
        node: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<Node> {
        let ast = self.ast;
        // The members read, the innermost last.
        let mut members = Vec::new();
        let mut at = skip_parentheses(ast, node);
        loop {
            charge(&mut question.budget)?;
            let name = match at.kind(ast) {
                SyntaxKind::PropertyAccessExpression => at.name(ast),
                SyntaxKind::ElementAccessExpression => {
                    let key = skip_parentheses(ast, at.argument_expression(ast));
                    if !is_string_literal_like(ast, key) {
                        return None;
                    }
                    key
                }
                _ => break,
            };
            members.push(name.text_name(ast));
            at = skip_parentheses(ast, at.expression(ast));
        }
        if at.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.sure_value(at, names)?;
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_some()
        {
            return None;
        }
        let mut value = past_const_assertions(ast, declaration.initializer(ast));
        while let Some(name) = members.pop() {
            if value.is_nil() || value.kind(ast) != SyntaxKind::ObjectLiteralExpression {
                return None;
            }
            let member = self.literal_value(value, &name, question)?;
            value = past_const_assertions(ast, member);
        }
        (value.is_some() && value.kind(ast) == SyntaxKind::ObjectLiteralExpression).then_some(value)
    }

    /// The value that the object literal `literal` gives its member `name`,
    /// where no spread and no computed name may give another.
    fn literal_value(&mut self, literal: Node, name: &Name, question: &mut Stated) -> Option<Node> {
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
            if own.text_name(ast) == *name {
                found = Some(property);
            }
        }
        let property = found?;
        match property.kind(ast) {
            SyntaxKind::PropertyAssignment => Some(property.initializer(ast)),
            SyntaxKind::ShorthandPropertyAssignment => Some(property.name(ast)),
            SyntaxKind::MethodDeclaration => Some(property),
            _ => None,
        }
    }

    /// The type of the member `name` of a value of the type `object`: of
    /// each member of a union that has it, as a read that TypeScript accepts
    /// is of one a test left; none where a member without it may be tested
    /// to be of a class that has it ([`Checker::may_be_tested_to_have`]).
    fn member_stated(
        &mut self,
        object: TypeId,
        name: &Name,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let parts = self.union_parts(object)?;
        let mut found = Vec::new();
        for part in parts {
            charge(&mut question.budget)?;
            if self
                .ty(part)
                .flags
                .intersects(TypeFlags::ANY_OR_UNKNOWN | TypeFlags::NULLABLE)
            {
                if self.ty(part).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                    return None;
                }
                continue;
            }
            let member = self.get_property_of_type(part, name);
            if member.is_some() {
                if !self.is_stated(member, part, &mut question.budget, names) {
                    return None;
                }
                found.push(self.get_type_of_symbol(member));
            } else {
                // (A key of an index signature may be missing: the storage of
                // such a read asks for an `undefined`, `missing-read-storage`.)
                let given = self.get_index_type_of_type(part, self.string_type);
                if given.is_some() || self.may_be_tested_to_have(name, question, names) {
                    return None;
                }
            }
        }
        (!found.is_empty()).then(|| self.get_union_type(&found))
    }

    /// Whether a test of the program may leave, of a value whose type has no
    /// member `name`, one that has it: an `instanceof` of a class with such
    /// a member, or a function whose result is a type predicate.
    fn may_be_tested_to_have(
        &mut self,
        name: &Name,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        let Some(classes) = self.tested_classes(names) else {
            return true;
        };
        for &symbol in classes.iter() {
            if charge(&mut question.budget).is_none() {
                return true;
            }
            let declaration = self.sym(symbol).value_declaration;
            if declaration.is_nil()
                || !self
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::CLASS | SymbolFlags::INTERFACE)
                || !self.is_librarys(symbol, names) && !self.asks_no_expression(declaration, names)
            {
                return true;
            }
            let instance = self.get_declared_type_of_symbol(symbol);
            if self.get_property_of_type(instance, name).is_some() {
                return true;
            }
        }
        false
    }

    /// The members of the union `object`, or itself; none past [`WAYS`].
    fn union_parts(&self, object: TypeId) -> Option<Vec<TypeId>> {
        if !self.ty(object).flags.intersects(TypeFlags::UNION) {
            return Some(vec![object]);
        }
        let parts = self.ty(object).types();
        (parts.len() <= WAYS).then(|| parts.to_vec())
    }

    /// The type of the element of an array or a tuple of the type `object`,
    /// at the index `place` where it is known, or of a string. Of another
    /// object, a key that is not known may name a member that an index
    /// signature says nothing of (`x["w" as "w"]`), and be missing.
    fn stated_element(&mut self, object: TypeId, place: Option<usize>) -> Option<TypeId> {
        if self.is_tuple_type(object)
            && let Some(place) = place.and_then(|place| i32::try_from(place).ok())
        {
            let stated = self.get_tuple_element_type(object, place);
            return stated.is_some().then_some(stated);
        }
        if !self.is_array_type(object)
            && !self.is_tuple_type(object)
            && !self.ty(object).flags.intersects(TypeFlags::STRING_LIKE)
        {
            return None;
        }
        let given = self.get_index_type_of_type(object, self.number_type);
        given.is_some().then_some(given)
    }

    /// The type of what a loop over a value of the type `iterated` gives:
    /// of a string or of an object of the library's.
    fn stated_iteration(
        &mut self,
        iterated: TypeId,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let data = self.ty(iterated);
        let symbol = data.symbol;
        if !data.flags.intersects(TypeFlags::STRING_LIKE)
            && !self.is_tuple_type(iterated)
            && !(symbol.is_some() && self.is_librarys(symbol, names))
        {
            return None;
        }
        let given = self.get_iterated_type_or_element_type(
            IterationUse::FOR_OF,
            iterated,
            self.undefined_type,
            Node::NIL,
            false, /*checkAssignability*/
        );
        given.is_some().then_some(given)
    }

    /// The type of the result of the call or the `new` `call` of a value of
    /// the type `called`: of each signature that takes as many arguments.
    fn stated_result(
        &mut self,
        call: Node,
        called: TypeId,
        kind: SignatureKind,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let mut results = Vec::new();
        for signature in self.signatures_taking(call, called, kind, names)? {
            charge(&mut question.budget)?;
            let instantiated = self.stated_instantiation(signature, call, question, names)?;
            results.push(self.result_stated(instantiated, kind, question, names)?);
        }
        (!results.is_empty()).then(|| self.get_union_type(&results))
    }

    /// The signatures of the type `called`, of each member of a union but
    /// `null` and `undefined`, that take as many arguments, and type
    /// arguments, as `call` has; none where it spreads some, whose number is
    /// not known, or where one's own count asks for an expression's type (a
    /// parameter's with no annotation).
    fn signatures_taking(
        &mut self,
        call: Node,
        called: TypeId,
        kind: SignatureKind,
        names: &mut WrittenNames<'_>,
    ) -> Option<Vec<SignatureId>> {
        let ast = self.ast;
        let arguments = i32::try_from(call.arguments(ast).len()).ok()?;
        if call
            .arguments(ast)
            .iter()
            .any(|argument| argument.kind(ast) == SyntaxKind::SpreadElement)
        {
            return None;
        }
        let written = call.type_arguments(ast).len();
        let mut signatures = Vec::new();
        for part in self.union_parts(called)? {
            if self.ty(part).flags.intersects(TypeFlags::NULLABLE) {
                continue;
            }
            let own = self.get_signatures_of_type(part, kind);
            if own.is_empty() {
                return None;
            }
            signatures.extend(own.iter().copied());
        }
        if signatures.len() > WAYS {
            return None;
        }
        let mut taking = Vec::new();
        for signature in signatures {
            if !self.states_required_parameters(signature, names)
                || !self.hides_no_argument(signature, names)
            {
                return None;
            }
            let least = self.get_min_argument_count(signature);
            let most = self.get_parameter_count(signature);
            if arguments >= least
                && (arguments <= most || self.has_effective_rest_parameter(signature))
                && (written == 0 || written <= self.sig(signature).type_parameters.len())
            {
                taking.push(signature);
            }
        }
        Some(taking)
    }

    /// `signature` with its type parameters instantiated by the type
    /// arguments of `call`, or by the types stated of its arguments.
    fn stated_instantiation(
        &mut self,
        signature: SignatureId,
        call: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<SignatureId> {
        let ast = self.ast;
        if self.sig(signature).type_parameters.is_empty() {
            return Some(signature);
        }
        let written = call.type_arguments(ast);
        let arguments = if written.len() > 0 {
            // (A default gives the others.)
            if written.len() != self.sig(signature).type_parameters.len() {
                return None;
            }
            let mut stated = Vec::new();
            let computed = !self.asks_only_names(signature, names);
            for argument in written {
                let given = self.stated_node(argument, names)?;
                if computed && !self.is_written_out(given, &mut question.budget, names) {
                    return None;
                }
                stated.push(given);
            }
            stated
        } else {
            self.inferred_arguments(signature, call, None, question, names)?
        };
        Some(self.get_signature_instantiation(signature, &arguments, &[], 0))
    }

    /// The type by which TypeScript types the parameter at `place` of the
    /// callback at the argument `at` of `call`, a call of `signature`: with
    /// the type parameters instantiated by the arguments that it types
    /// first.
    fn callbacks_parameter(
        &mut self,
        signature: SignatureId,
        call: Node,
        (at, place): (i32, i32),
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let expected = self.get_type_at_position(signature, at);
        let expected = self.one_signature(expected)?;
        let asked = self.get_type_at_position(expected, place);
        if self.sig(signature).type_parameters.is_empty()
            || !self.could_contain_type_variables(asked)
        {
            return Some(asked);
        }
        let instantiated = if call.type_arguments(self.ast).len() > 0 {
            self.stated_instantiation(signature, call, question, names)?
        } else {
            let arguments =
                self.inferred_arguments(signature, call, Some((at, asked)), question, names)?;
            self.get_signature_instantiation(signature, &arguments, &[], 0)
        };
        let expected = self.get_type_at_position(instantiated, at);
        let expected = self.one_signature(expected)?;
        Some(self.get_type_at_position(expected, place))
    }

    /// The type arguments that TypeScript's inference gives `signature` from
    /// the types stated of the arguments of `call`, of a callback from what
    /// it returns: for its result, or, where `asked` names a callback's
    /// place and the type of a parameter of its, for that, which TypeScript
    /// gives before the callback's result is known. None where another
    /// source may tell more: a type parameter that no argument tells of is
    /// inferred from the place the result stands at, and another callback's
    /// result may or may not be known by then; and of a function that writes
    /// no result, whose body the inference itself asks for (whether a type
    /// parameter is its result's own type, `getCovariantInference`).
    fn inferred_arguments(
        &mut self,
        signature: SignatureId,
        call: Node,
        asked: Option<(i32, TypeId)>,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<Vec<TypeId>> {
        let ast = self.ast;
        if !self.writes_its_result(signature, names)
            || !self.states_parameters(signature, names)
            || !self.writes_parameters(signature, names)
            || !self.infers_alike(signature, names)
        {
            return None;
        }
        let context = self.new_inference_context_of_signature(signature, InferenceFlags::NONE);
        for (at, argument) in call.arguments(ast).iter().enumerate() {
            charge(&mut question.budget)?;
            let at = i32::try_from(at).ok()?;
            let taken = self.get_type_at_position(signature, at);
            if !self.could_contain_type_variables(taken) {
                continue;
            }
            let argument = skip_parentheses(ast, argument);
            let (source, target) = if is_function_expression_or_arrow_function(ast, argument) {
                // (A type a callback writes of its own parameter is another
                // source of the type parameter.)
                if argument
                    .parameters(ast)
                    .iter()
                    .take(TYPE_BUDGET)
                    .any(|own| own.type_(ast).is_some())
                {
                    return None;
                }
                let expected = self.one_signature(taken)?;
                let target = self.get_return_type_of_signature(expected);
                if let Some((callback, _)) = asked {
                    if callback != at && self.could_contain_type_variables(target) {
                        return None;
                    }
                    continue;
                }
                (self.returned_type(argument, question, names)?, target)
            } else {
                (self.stated_type(argument, question, names)?, taken)
            };
            if !self.is_written_out(source, &mut question.budget, names) {
                return None;
            }
            self.infer_types(context, source, target, InferencePriority::NONE, false);
        }
        let told = match asked {
            Some((_, asked)) => Some(asked),
            None => Some(self.get_return_type_of_signature(signature)),
        };
        let untold: Vec<TypeId> = self
            .inference_context(context)
            .inferences
            .iter()
            .filter(|inference| {
                inference.candidates().is_empty() && inference.contra_candidates().is_empty()
            })
            .map(|inference| inference.type_parameter)
            .collect();
        for parameter in untold {
            charge(&mut question.budget)?;
            let mapper = self.new_simple_type_mapper(parameter, self.never_type);
            let told = told?;
            if self.instantiate_type(told, mapper) != told {
                return None;
            }
        }
        Some(self.get_inferred_types(context).to_vec())
    }

    /// Whether `signature` writes its result, or makes an instance: its body
    /// is asked for nothing.
    fn writes_its_result(&mut self, signature: SignatureId, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let declaration = self.sig(signature).declaration;
        declaration.is_some()
            && (is_class_like(ast, declaration)
                || declaration.kind(ast) == SyntaxKind::Constructor
                || self.asks_no_expression(declaration.type_(ast), names))
    }

    /// Whether nothing that `signature` writes, its parameters' types and
    /// its result's, is computed from others' members.
    fn asks_only_names(&mut self, signature: SignatureId, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let declaration = self.sig(signature).declaration;
        declaration.is_nil()
            || is_class_like(ast, declaration)
            || declaration
                .parameters(ast)
                .iter()
                .map(|parameter| parameter.type_(ast))
                .chain([declaration.type_(ast)])
                .all(|part| part.is_nil() || self.asks(part, names) == Asks::Nothing)
    }

    /// Whether what `signature` writes asks for no member of the type
    /// arguments of the type whose member it is, which its instantiation
    /// does not tell here.
    fn hides_no_argument(&mut self, signature: SignatureId, names: &mut WrittenNames<'_>) -> bool {
        self.sig(signature).mapper.is_nil() || self.asks_only_names(signature, names)
    }

    /// Whether every member that the types of the parameters of the generic
    /// `signature` name, and those that bound its type parameters, is
    /// written: an inference relates them.
    fn writes_parameters(&mut self, signature: SignatureId, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let declaration = self.sig(signature).declaration;
        if declaration.is_nil() {
            return false;
        }
        let bounded = if declaration.kind(ast) == SyntaxKind::Constructor {
            declaration.parent(ast)
        } else {
            declaration
        };
        let parameters = if is_class_like(ast, declaration) {
            Vec::new()
        } else {
            declaration
                .parameters(ast)
                .iter()
                .map(|parameter| parameter.type_(ast))
                .collect()
        };
        parameters
            .into_iter()
            .chain(bounded.type_parameters(ast))
            .all(|part| self.writes_members(part, names))
    }

    /// Whether the generic signature `signature` gives a type of the same
    /// kind whatever a test left of the arguments that its type arguments
    /// are inferred from ([`Checker::decides_nothing`]).
    fn infers_alike(&mut self, signature: SignatureId, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let declaration = self.sig(signature).declaration;
        if declaration.is_nil() {
            return false;
        }
        let result = if declaration.kind(ast) == SyntaxKind::Constructor {
            declaration.parent(ast)
        } else if is_class_like(ast, declaration) {
            declaration
        } else {
            declaration.type_(ast)
        };
        // (One with no written result: `Checker::result_stated`.)
        (result.is_nil() || self.decides_nothing(result, names))
            && (is_class_like(ast, declaration)
                || declaration
                    .parameters(ast)
                    .iter()
                    .all(|parameter| self.decides_nothing(parameter.type_(ast), names)))
    }

    /// Whether each parameter that `signature` declares has an annotation
    /// that asks for no expression's type.
    fn states_parameters(&mut self, signature: SignatureId, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let declaration = self.sig(signature).declaration;
        declaration.is_some()
            && (is_class_like(ast, declaration)
                || declaration
                    .parameters(ast)
                    .iter()
                    .all(|parameter| self.asks_no_expression(parameter.type_(ast), names)))
    }

    /// Whether each parameter that `signature` declares and that a call must
    /// give has such an annotation: the count of a signature's arguments
    /// asks for their types, as a `void` one may be left out.
    fn states_required_parameters(
        &mut self,
        signature: SignatureId,
        names: &mut WrittenNames<'_>,
    ) -> bool {
        let ast = self.ast;
        let declaration = self.sig(signature).declaration;
        declaration.is_nil()
            || is_class_like(ast, declaration)
            || declaration.parameters(ast).iter().all(|parameter| {
                is_optional(ast, parameter)
                    || parameter.initializer(ast).is_some()
                    || self.asks_no_expression(parameter.type_(ast), names)
            })
    }

    /// The one call signature of the function type `taken`.
    fn one_signature(&mut self, taken: TypeId) -> Option<SignatureId> {
        let signatures = self.get_signatures_of_type(taken, SignatureKind::CALL);
        match signatures.as_ref() {
            &[one] => Some(one),
            _ => None,
        }
    }

    /// The type that the signature `signature` gives: the instance of the
    /// class it makes, the result it writes, or, of a function that writes
    /// none, that of what it returns.
    fn result_stated(
        &mut self,
        signature: SignatureId,
        kind: SignatureKind,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let declaration = self.sig(signature).declaration;
        let makes = kind == SignatureKind::CONSTRUCT
            && (declaration.is_nil()
                || is_class_like(ast, declaration)
                || declaration.kind(ast) == SyntaxKind::Constructor);
        if makes {
            return Some(self.get_return_type_of_signature(signature));
        }
        if declaration.is_nil() {
            return None;
        }
        if declaration.type_(ast).is_some() {
            return self
                .asks_no_expression(declaration.type_(ast), names)
                .then(|| self.get_return_type_of_signature(signature));
        }
        let mut result = self.returned_type(declaration, question, names)?;
        if self.sig(signature).mapper.is_some()
            && self
                .union_parts(result)?
                .into_iter()
                .any(|part| self.may_decide(part, names))
        {
            return None;
        }
        // (Its type parameters are the declaration's: the signature's are
        // instantiated, in turn, from the declared one's.)
        let mut mappers = Vec::new();
        let mut at = signature;
        while at.is_some() {
            charge(&mut question.budget)?;
            mappers.push(self.sig(at).mapper);
            at = self.sig(at).target;
        }
        for mapper in mappers.into_iter().rev().filter(|mapper| mapper.is_some()) {
            result = self.instantiate_type(result, mapper);
        }
        Some(result)
    }

    /// Whether `part`, the type of a value of a generic function's body, may
    /// hold a conditional type, by the alias or the declaration it is of.
    fn may_decide(&mut self, part: TypeId, names: &mut WrittenNames<'_>) -> bool {
        let data = self.ty(part);
        if data.flags.intersects(TypeFlags::CONDITIONAL) {
            return true;
        }
        let alias = data.alias.as_ref().map(|alias| alias.symbol());
        let symbol = alias.unwrap_or(data.symbol);
        if symbol.is_nil() || self.is_librarys(symbol, names) {
            return false;
        }
        self.sym(symbol)
            .declarations
            .clone()
            .into_iter()
            .any(|declaration| {
                matches!(
                    declaration.kind(self.ast),
                    SyntaxKind::TypeAliasDeclaration
                        | SyntaxKind::InterfaceDeclaration
                        | SyntaxKind::ClassDeclaration
                ) && !self.decides_nothing(declaration, names)
            })
    }

    /// The type of what the function `function` returns: the one it writes,
    /// or that stated of each value it returns.
    fn returned_type(
        &mut self,
        function: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let ast = self.ast;
        if function.type_(ast).is_some() {
            return self.stated_node(function.type_(ast), names);
        }
        let mut types = Vec::new();
        for value in self.returned_values(function, &mut question.budget)? {
            types.push(self.stated_type(value, question, names)?);
        }
        Some(self.get_union_type(&types))
    }

    /// The type that the context of a function's expression gives its
    /// parameter `parameter`: that of the parameter of the function type
    /// which a variable's annotation states, or the parameter of the call
    /// that takes the function.
    fn stated_by_context(
        &mut self,
        parameter: Node,
        question: &mut Stated,
        names: &mut WrittenNames<'_>,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let function = parameter.parent(ast);
        if !is_function_expression_or_arrow_function(ast, function)
            || parameter.dot_dot_dot_token(ast).is_some()
        {
            return None;
        }
        let place = function
            .parameters(ast)
            .iter()
            .take(TYPE_BUDGET)
            .position(|other| other == parameter)?;
        let place = i32::try_from(place).ok()?;
        let mut held = function;
        while held.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            held = held.parent(ast);
        }
        let holder = held.parent(ast);
        let mut given = Vec::new();
        match holder.kind(ast) {
            SyntaxKind::VariableDeclaration if holder.type_(ast).is_some() => {
                let expected = self.stated_node(holder.type_(ast), names)?;
                let expected = self.one_signature(expected)?;
                given.push(self.get_type_at_position(expected, place));
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                let at = holder
                    .arguments(ast)
                    .iter()
                    .take(TYPE_BUDGET)
                    .position(|argument| argument == held)?;
                let at = i32::try_from(at).ok()?;
                let kind = if holder.kind(ast) == SyntaxKind::NewExpression {
                    SignatureKind::CONSTRUCT
                } else {
                    SignatureKind::CALL
                };
                let called = self.stated_type(holder.expression(ast), question, names)?;
                for signature in self.signatures_taking(holder, called, kind, names)? {
                    if !self.states_parameters(signature, names) {
                        return None;
                    }
                    given.push(self.callbacks_parameter(
                        signature,
                        holder,
                        (at, place),
                        question,
                        names,
                    )?);
                }
            }
            _ => return None,
        }
        (!given.is_empty()).then(|| self.get_union_type(&given))
    }
}
