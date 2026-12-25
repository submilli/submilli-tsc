//! What the program's written types tell of an expression's value without
//! asking the checker (PRF-029, D-992): whether it is a `number`, whether
//! it holds no function of the program, and whether it is a value of the
//! default library's whose methods run none.
//!
//! Two analyses of the flow walk decide what a call may run and what a
//! write may write by the types of a callee's receiver, of an argument and
//! of a key (rows `narrowing-across-own-calls`, O-132, and
//! `path-narrowing-across-calls`, O-136). Both run while the checker types
//! an expression, and the type of another may be asked for by that very
//! question, which the checker answers with an error of its own (a
//! variable whose type refers to itself). So this module reads the
//! declarations: a variable's, a parameter's, a field's or a function's
//! annotation, a literal's own type, a member of a written type literal, an
//! interface or a class. A name resolves with no diagnostic and through no
//! alias (`Checker::stability_name`), but for a question that asks to read
//! through imports ([`WrittenNames::follow_aliases`], whose answer types no
//! expression either: [`super::written_aliases`]). What they do not tell (a
//! contextual parameter, an inferred result, a generic's instantiation, a
//! member a heritage clause gives, an import) is unknown, and each caller
//! takes that as the worst case.
//!
//! Each question reads at most a budget of nodes, its caller's.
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

use std::cell::Cell;
use std::rc::Rc;

use super::stability::Asked;
use super::written_aliases::WAY;
use crate::prelude::*;

/// The lookup of the names a written type or an analysis of the program
/// reads (`Checker::stability_name`): the checker's resolver, whose lookup
/// passes over an alias that does not have the meaning by its own flags, as
/// the checker's does one whose target has not, without resolving its
/// target, and notes it in `aliased`. What it found is kept by node.
pub(crate) struct WrittenNames<'a> {
    resolver: NameResolver<'a>,
    aliased: Rc<Cell<Option<SymbolId>>>,
    /// Whether each source file is one of the default library's.
    files: FxHashMap<Node, bool>,
    /// The variable or function each identifier of an expression surely
    /// names.
    values: FxHashMap<Node, Option<SymbolId>>,
    /// The type each identifier of a type surely names.
    types: FxHashMap<Node, Option<SymbolId>>,
    /// Whether a name that may be an alias's target is that target, and a
    /// namespace's member is read (`Self::follow_aliases`).
    through_aliases: bool,
}

impl WrittenNames<'_> {
    /// Reads the names of imports, and those of namespaces' members, as what
    /// they name, for a question of types alone.
    pub(super) fn follow_aliases(&mut self) {
        self.through_aliases = true;
    }
}

/// What an identifier names for the analysis (`Checker::stability_name`).
#[derive(Clone, Copy)]
pub(super) struct Named {
    /// The variable (the merged symbol of its export, if any) it names
    /// where each alias the lookup passed over has no value: the pin's
    /// where it passed over none.
    pub(super) symbol: Option<SymbolId>,
    /// The first alias the lookup passed over, if any: the name may be its
    /// target instead.
    pub(super) alias: Option<SymbolId>,
}

/// The type of an expression as far as the program writes it.
#[derive(Clone, Copy)]
pub(super) enum Written {
    /// The type a type node states.
    Type(Node),
    /// The type of an expression that states its own: a literal, an
    /// operator's value, a `new`.
    Value(Node),
    /// `number`.
    Number,
    /// Another primitive.
    Primitive,
    /// An array of elements no declaration states, or another value of the
    /// library's that a primitive's method gives.
    Array,
}

/// The default library's types whose methods run no function but one an
/// argument or an element's own conversion holds, by name, with the array
/// types and the primitives.
const CONTAINERS: [&str; 9] = [
    "Array",
    "ReadonlyArray",
    "Map",
    "ReadonlyMap",
    "Set",
    "ReadonlySet",
    "RegExp",
    "Uint8Array",
    "String",
];

/// The default library's types whose values hold what their type arguments
/// do, and nothing of the program's else, beside `CONTAINERS`.
const DATA: [&str; 4] = ["Record", "Partial", "Required", "Readonly"];

/// The default library's classes with no type parameter that a `new`
/// types a variable by.
const NOT_GENERIC: [&str; 8] = [
    "Date",
    "Error",
    "RangeError",
    "RegExp",
    "String",
    "SyntaxError",
    "TypeError",
    "Uint8Array",
];

/// The methods of `CONTAINERS` that call methods of an argument
/// (ECMAScript's set records, whose `has` and `keys` a class of the program
/// may write).
const CALLS_ITS_ARGUMENT: [&str; 7] = [
    "union",
    "intersection",
    "difference",
    "symmetricDifference",
    "isSubsetOf",
    "isSupersetOf",
    "isDisjointFrom",
];

/// The methods of a primitive that may find no value, and then give
/// `undefined`.
pub(super) const FINDS_NONE: [&str; 2] = ["at", "codePointAt"];

/// Most nodes a question of the written types reads.
pub(super) const TYPE_BUDGET: usize = 256;

/// Most parts of a list a question takes: one more than it reads, so that
/// a longer one ends its budget.
const PARTS: usize = TYPE_BUDGET + 1;

/// Takes a node of `budget`; `None` where none is left.
pub(super) fn charge(budget: &mut usize) -> Option<()> {
    *budget = budget.checked_sub(1)?;
    Some(())
}

/// Whether the operator `kind` of a binary expression gives a value it
/// makes itself, a primitive: an arithmetic, comparing or bitwise one, or
/// an assignment by one.
fn makes_a_primitive(kind: SyntaxKind) -> bool {
    !matches!(
        kind,
        SyntaxKind::AmpersandAmpersandToken
            | SyntaxKind::BarBarToken
            | SyntaxKind::QuestionQuestionToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken
            | SyntaxKind::EqualsToken
            | SyntaxKind::CommaToken
    )
}

/// Whether the operator `kind` of a binary expression gives a number (or a
/// `bigint`, whose key is a number's too).
pub(super) fn makes_a_number(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::MinusToken
            | SyntaxKind::AsteriskToken
            | SyntaxKind::AsteriskAsteriskToken
            | SyntaxKind::SlashToken
            | SyntaxKind::PercentToken
            | SyntaxKind::AmpersandToken
            | SyntaxKind::BarToken
            | SyntaxKind::CaretToken
            | SyntaxKind::LessThanLessThanToken
            | SyntaxKind::GreaterThanGreaterThanToken
            | SyntaxKind::GreaterThanGreaterThanGreaterThanToken
            | SyntaxKind::MinusEqualsToken
            | SyntaxKind::AsteriskEqualsToken
            | SyntaxKind::AsteriskAsteriskEqualsToken
            | SyntaxKind::SlashEqualsToken
            | SyntaxKind::PercentEqualsToken
            | SyntaxKind::AmpersandEqualsToken
            | SyntaxKind::BarEqualsToken
            | SyntaxKind::CaretEqualsToken
            | SyntaxKind::LessThanLessThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken
    )
}

impl<'a> Checker<'a> {
    /// The lookup of written names (`WrittenNames`): the checker's
    /// resolver with a lookup that never resolves an alias's target.
    pub(super) fn written_names(&self) -> WrittenNames<'a> {
        let aliased = Rc::new(Cell::new(None));
        let noted = Rc::clone(&aliased);
        let mut resolver = self.create_name_resolver();
        let lookup: NameResolverLookupFn = Rc::new(
            move |c: &mut Checker, symbols: SymbolTable, key: &Name, meaning: SymbolFlags| {
                // (The checker's `get_symbol`, whose alias test resolves
                // the alias's target.)
                if !meaning.intersects(SymbolFlags::ALL) {
                    return SymbolId::NIL;
                }
                let found = c.symbols.get(symbols, key);
                let symbol = c.get_merged_symbol(found);
                if symbol.is_some() {
                    let flags = c.sym(symbol).flags;
                    if flags.intersects(meaning) {
                        return symbol;
                    }
                    if flags.intersects(SymbolFlags::ALIAS) {
                        noted.set(noted.get().or(Some(symbol)));
                    }
                }
                SymbolId::NIL
            },
        );
        resolver.lookup = Some(lookup);
        WrittenNames {
            resolver,
            aliased,
            files: FxHashMap::default(),
            values: FxHashMap::default(),
            types: FxHashMap::default(),
            through_aliases: false,
        }
    }

    /// What the identifier `node` names as a value (`Named`), as
    /// `getResolvedSymbol` resolves it but with no diagnostic, no use
    /// marked, and no alias's target resolved (`WrittenNames`).
    pub(super) fn stability_name(&mut self, node: Node, names: &WrittenNames<'_>) -> Named {
        let mut named = self.name_of(node, SymbolFlags::VALUE | SymbolFlags::EXPORT_VALUE, names);
        named.symbol = named
            .symbol
            .map(|symbol| self.get_export_symbol_of_value_symbol_if_exported(symbol));
        named
    }

    pub(super) fn name_of(
        &mut self,
        node: Node,
        meaning: SymbolFlags,
        names: &WrittenNames<'_>,
    ) -> Named {
        names.aliased.set(None);
        let text = self.resolver_name_text(node.text_name(self.ast));
        let symbol = names.resolver.resolve(
            self, node, text, meaning, None, false, /*isUse*/
            false, /*excludeGlobals*/
        );
        Named {
            symbol: (!symbol.is_nil()).then_some(symbol),
            alias: names.aliased.get(),
        }
    }

    /// The variable the identifier `node` surely names
    /// ([`Self::stability_name`]; none where it may be an alias's target,
    /// which may hold any value), kept in `names`.
    pub(super) fn sure_value(
        &mut self,
        node: Node,
        names: &mut WrittenNames<'_>,
    ) -> Option<SymbolId> {
        if let Some(&known) = names.values.get(&node) {
            return known;
        }
        let named = self.stability_name(node, names);
        let symbol = match named.alias {
            Some(alias) => self.name_through_alias(alias, SymbolFlags::VALUE, names),
            None => named.symbol,
        };
        names.values.insert(node, symbol);
        symbol
    }

    /// The type the identifier `node` of a type surely names, kept in
    /// `names`.
    pub(super) fn sure_type(
        &mut self,
        node: Node,
        names: &mut WrittenNames<'_>,
    ) -> Option<SymbolId> {
        if let Some(&known) = names.types.get(&node) {
            return known;
        }
        if node.kind(self.ast) == SyntaxKind::QualifiedName {
            let symbol = if names.through_aliases {
                let mut budget = WAY;
                self.written_entity_name(node, names, &mut budget)
                    .filter(|&found| self.sym(found).flags.intersects(SymbolFlags::TYPE))
            } else {
                None
            };
            names.types.insert(node, symbol);
            return symbol;
        }
        if node.kind(self.ast) != SyntaxKind::Identifier {
            return None;
        }
        let named = self.name_of(node, SymbolFlags::TYPE, names);
        let symbol = match named.alias {
            Some(alias) => self.name_through_alias(alias, SymbolFlags::TYPE, names),
            None => named.symbol,
        };
        names.types.insert(node, symbol);
        symbol
    }

    /// What a name that the lookup passed over the alias `alias` of names of
    /// `meaning`, where `names` reads through imports: the alias's target.
    fn name_through_alias(
        &mut self,
        alias: SymbolId,
        meaning: SymbolFlags,
        names: &WrittenNames<'_>,
    ) -> Option<SymbolId> {
        if !names.through_aliases {
            return None;
        }
        let mut budget = WAY;
        let target = self.past_written_aliases(alias, names, &mut budget)?;
        self.sym(target).flags.intersects(meaning).then_some(target)
    }

    /// Whether `symbol` is the default library's: each of its declarations
    /// is in one of the library's files.
    pub(super) fn is_librarys(&self, symbol: SymbolId, names: &mut WrittenNames<'_>) -> bool {
        let ast = self.ast;
        let declarations = &self.sym(symbol).declarations;
        !declarations.is_empty()
            && declarations.iter().all(|&declaration| {
                let file = get_source_file_of_node(ast, declaration);
                *names.files.entry(file).or_insert_with(|| {
                    is_source_file_default_library(self.program, &source_file_info(ast, file).path)
                })
            })
    }

    /// Whether the value of `expression` is a `number` (or a `bigint`),
    /// as far as `budget` nodes tell: a key by it names an array index or
    /// another numeric name.
    pub(super) fn is_written_number(
        &mut self,
        expression: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let mut stack = vec![expression];
        while let Some(node) = stack.pop() {
            match self.written_type(node, names, budget) {
                Some(Written::Number) => {}
                Some(Written::Type(stated)) => {
                    if !self.states_numbers(stated, names, budget) {
                        return false;
                    }
                }
                Some(Written::Value(value)) => match value.kind(ast) {
                    SyntaxKind::PrefixUnaryExpression => {
                        if value.operator(ast) == SyntaxKind::ExclamationToken {
                            return false;
                        }
                    }
                    SyntaxKind::PostfixUnaryExpression => {}
                    SyntaxKind::ConditionalExpression => {
                        stack.push(value.when_true(ast));
                        stack.push(value.when_false(ast));
                    }
                    SyntaxKind::BinaryExpression => {
                        let operator = value.operator_token(ast).kind(ast);
                        if makes_a_number(operator) {
                            continue;
                        }
                        match operator {
                            SyntaxKind::EqualsToken | SyntaxKind::CommaToken => {
                                stack.push(value.right(ast));
                            }
                            SyntaxKind::PlusToken
                            | SyntaxKind::PlusEqualsToken
                            | SyntaxKind::AmpersandAmpersandToken
                            | SyntaxKind::BarBarToken
                            | SyntaxKind::QuestionQuestionToken => {
                                stack.push(value.left(ast));
                                stack.push(value.right(ast));
                            }
                            _ => return false,
                        }
                    }
                    _ => return false,
                },
                Some(Written::Primitive | Written::Array) | None => return false,
            }
        }
        true
    }

    /// Whether the type node `stated` is of numbers alone.
    fn states_numbers(
        &mut self,
        stated: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let mut stack = vec![stated];
        while let Some(node) = stack.pop() {
            if charge(budget).is_none() {
                return false;
            }
            match node.kind(ast) {
                SyntaxKind::NumberKeyword | SyntaxKind::BigIntKeyword => {}
                SyntaxKind::LiteralType => {
                    if !matches!(
                        node.literal(ast).kind(ast),
                        SyntaxKind::NumericLiteral | SyntaxKind::PrefixUnaryExpression
                    ) {
                        return false;
                    }
                }
                SyntaxKind::ParenthesizedType => stack.push(node.type_(ast)),
                SyntaxKind::UnionType => {
                    stack.extend(node.types(ast).nodes(ast).iter().take(PARTS))
                }
                SyntaxKind::TypeReference => match self.alias_of(node, names) {
                    Some(alias) => stack.push(alias),
                    None => return false,
                },
                _ => return false,
            }
        }
        true
    }

    /// The name of the one property the value of `expression` is a key of:
    /// a string's or a number's literal its written type states, or that of
    /// a member of a `const` object literal asserted `as const`.
    pub(super) fn written_name(
        &mut self,
        expression: Node,
        names: &mut WrittenNames<'_>,
    ) -> Option<Name> {
        let ast = self.ast;
        let mut budget = TYPE_BUDGET;
        if let Some(member) = self.constant_member(expression, names, &mut budget) {
            return literal_name(ast, member);
        }
        let Written::Type(stated) = self.written_type(expression, names, &mut budget)? else {
            return None;
        };
        let mut at = stated;
        loop {
            charge(&mut budget)?;
            match at.kind(ast) {
                SyntaxKind::ParenthesizedType => at = at.type_(ast),
                SyntaxKind::TypeReference => at = self.alias_of(at, names)?,
                SyntaxKind::LiteralType => return literal_name(ast, at.literal(ast)),
                _ => return None,
            }
        }
    }

    /// The value of the member that `expression` reads of a `const` object
    /// literal asserted `as const` (`C.W` of `const C = { W: "w" } as
    /// const`), whose members nothing writes: the initializer of the one
    /// property of the name, in a literal of no other form of member.
    fn constant_member(
        &mut self,
        expression: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<Node> {
        let ast = self.ast;
        if expression.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return None;
        }
        let object = expression.expression(ast);
        if object.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.sure_value(object, names)?;
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_some()
            || !self.is_constant_variable(symbol)
        {
            return None;
        }
        let mut value = declaration.initializer(ast);
        while value.is_some()
            && matches!(
                value.kind(ast),
                SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
            )
        {
            value = value.expression(ast);
        }
        if value.is_nil() || !is_const_assertion(ast, value) {
            return None;
        }
        let literal = skip_parentheses(ast, value.expression(ast));
        if literal.kind(ast) != SyntaxKind::ObjectLiteralExpression {
            return None;
        }
        let name = expression.name(ast).text(ast);
        let mut found = None;
        for property in literal.properties(ast).iter() {
            charge(budget)?;
            let own = (property.kind(ast) == SyntaxKind::PropertyAssignment)
                .then(|| property.name(ast))
                .filter(|own| {
                    own.kind(ast) == SyntaxKind::Identifier
                        || is_string_or_numeric_literal_like(ast, *own)
                })?;
            if own.text(ast) == name {
                found = Some(property.initializer(ast));
            }
        }
        found.map(|value| past_const_assertions(ast, value))
    }

    /// The type that the type reference `node` names, of an alias of the
    /// program with no type parameters.
    pub(super) fn alias_of(&mut self, node: Node, names: &mut WrittenNames<'_>) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.sure_type(node.type_name(ast), names)?;
        let declaration = self.one_declaration(symbol)?;
        (declaration.kind(ast) == SyntaxKind::TypeAliasDeclaration
            && declaration.type_parameters(ast).len() == 0)
            .then(|| declaration.type_(ast))
    }

    /// The type of `expression` as the program writes it; `None` where it
    /// does not, or `budget` does not reach.
    pub(super) fn written_type(
        &mut self,
        expression: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<Written> {
        let ast = self.ast;
        let mut at = expression;
        loop {
            charge(budget)?;
            if at.is_nil() {
                return None;
            }
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression => at = at.expression(ast),
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                    if !is_const_assertion(ast, at) {
                        return Some(Written::Type(at.type_(ast)));
                    }
                    at = at.expression(ast);
                }
                SyntaxKind::NumericLiteral | SyntaxKind::BigIntLiteral => {
                    return Some(Written::Number);
                }
                SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::TemplateExpression
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
                | SyntaxKind::NullKeyword
                | SyntaxKind::TypeOfExpression
                | SyntaxKind::VoidExpression
                | SyntaxKind::DeleteExpression => return Some(Written::Primitive),
                SyntaxKind::RegularExpressionLiteral
                | SyntaxKind::PrefixUnaryExpression
                | SyntaxKind::PostfixUnaryExpression
                | SyntaxKind::BinaryExpression
                | SyntaxKind::ConditionalExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::ObjectLiteralExpression => return Some(Written::Value(at)),
                SyntaxKind::Identifier => {
                    let symbol = self.sure_value(at, names)?;
                    if symbol == self.undefined_symbol {
                        return Some(Written::Primitive);
                    }
                    match self.declared_type(self.sym(symbol).value_declaration)? {
                        Written::Value(value) => at = value,
                        stated => return Some(stated),
                    }
                }
                SyntaxKind::PropertyAccessExpression => {
                    let (object, name) = (at.expression(ast), at.name(ast));
                    let member = match self.namespace_member(object, name, names) {
                        Some(member) => member,
                        None => {
                            let stated = self.written_type(object, names, budget)?;
                            if matches!(name.text(ast), "length" | "size")
                                && self.is_container(stated, names, budget)
                            {
                                return Some(Written::Number);
                            }
                            self.written_member(object, stated, name, names, budget)?
                        }
                    };
                    match self.declared_type(member)? {
                        Written::Value(value) => at = value,
                        stated => return Some(stated),
                    }
                }
                SyntaxKind::ElementAccessExpression => {
                    let object = self.written_type(at.expression(ast), names, budget)?;
                    return self.written_element(object, names, budget);
                }
                SyntaxKind::CallExpression => {
                    return self.written_result(at.expression(ast), names, budget);
                }
                // (A `this` is no type alone: `written_member` reads its
                // class.)
                SyntaxKind::ThisKeyword => return Some(Written::Value(at)),
                _ => return None,
            }
        }
    }

    /// The type the declaration `declaration` of a variable, a parameter
    /// or a member states: its annotation, or its initializer's; `None`
    /// for one a pattern binds or a context types, and for one TypeScript
    /// types by its assignments.
    pub(super) fn declared_type(&self, declaration: Node) -> Option<Written> {
        let ast = self.ast;
        if declaration.is_nil()
            || !matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration
                    | SyntaxKind::Parameter
                    | SyntaxKind::PropertyDeclaration
                    | SyntaxKind::PropertySignature
            )
            || declaration.name(ast).kind(ast) == SyntaxKind::ObjectBindingPattern
            || declaration.name(ast).kind(ast) == SyntaxKind::ArrayBindingPattern
        {
            return None;
        }
        let annotation = declaration.type_(ast);
        if annotation.is_some() {
            return Some(Written::Type(annotation));
        }
        if declaration.kind(ast) == SyntaxKind::PropertySignature {
            return None;
        }
        if declaration.parent(ast).parent(ast).kind(ast) == SyntaxKind::ForInStatement {
            return Some(Written::Primitive);
        }
        // (A context types such a parameter before its default does.)
        let function = declaration.parent(ast);
        if declaration.kind(ast) == SyntaxKind::Parameter
            && (is_function_expression_or_arrow_function(ast, function)
                || is_object_literal_method(ast, function))
        {
            return None;
        }
        let initializer = declaration.initializer(ast);
        if initializer.is_nil() {
            return None;
        }
        let value = skip_parentheses(ast, initializer);
        match value.kind(ast) {
            SyntaxKind::NullKeyword => None,
            // (`undefined`.)
            SyntaxKind::Identifier if value.text(ast) == "undefined" => None,
            SyntaxKind::ArrayLiteralExpression if value.elements(ast).len() == 0 => {
                Some(Written::Array)
            }
            _ => Some(Written::Value(value)),
        }
    }

    /// The declaration of the member `name` of the object `object`, whose
    /// written type is `stated`: of a type literal, of an interface or a
    /// class of one declaration of it (through an alias, and past `null`
    /// and `undefined`), or of the class whose `this` it is.
    pub(super) fn written_member(
        &mut self,
        object: Node,
        stated: Written,
        name: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<Node> {
        let ast = self.ast;
        let holder = match stated {
            Written::Value(this) if this.kind(ast) == SyntaxKind::ThisKeyword => {
                let container = get_this_container(ast, this, false, false);
                let class = container.parent(ast);
                // (A `this` that the member declares is of the type it writes.)
                if !is_class_like(ast, class)
                    || is_static(ast, container)
                    || is_function_like(ast, container)
                        && get_this_parameter(ast, container).is_some()
                {
                    return None;
                }
                class.symbol(ast)
            }
            Written::Type(stated) => self.written_holder(stated, names, budget)?,
            _ => return None,
        };
        if holder.is_nil() {
            return None;
        }
        let holder = self.get_merged_symbol(holder);
        if name.kind(ast) == SyntaxKind::PrivateIdentifier {
            // (A private name's symbol has a name of its own.)
            let class = get_containing_class(ast, object);
            if class.is_nil() || self.get_merged_symbol(class.symbol(ast)) != holder {
                return None;
            }
            for member in class.members(ast) {
                charge(budget)?;
                let own = member.name(ast);
                if own.is_some()
                    && own.kind(ast) == SyntaxKind::PrivateIdentifier
                    && own.text_name(ast) == name.text_name(ast)
                {
                    return Some(member);
                }
            }
            return None;
        }
        let members = self.sym(holder).members;
        let member = self.symbols.get(members, &name.text_name(ast));
        if member.is_nil() {
            return None;
        }
        self.one_declaration(member)
    }

    /// The declaration of the member `name` of the namespace that the name
    /// `object` is (`Math` of the default library's).
    fn namespace_member(
        &mut self,
        object: Node,
        name: Node,
        names: &mut WrittenNames<'_>,
    ) -> Option<Node> {
        let ast = self.ast;
        if object.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.sure_value(object, names)?;
        let data = self.sym(symbol);
        if !data.flags.intersects(SymbolFlags::VALUE_MODULE) {
            return None;
        }
        let member = self.symbols.get(data.exports, &name.text_name(ast));
        if member.is_nil() {
            return None;
        }
        self.one_declaration(member)
    }

    /// The declaration of `symbol`, of one alone.
    pub(super) fn one_declaration(&self, symbol: SymbolId) -> Option<Node> {
        let mut declarations = self.sym(symbol).declarations.iter();
        match (declarations.next(), declarations.next()) {
            (Some(&declaration), None) => Some(declaration),
            _ => None,
        }
    }

    /// The symbol that holds the members of the type node `stated`.
    pub(super) fn written_holder(
        &mut self,
        stated: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<SymbolId> {
        let ast = self.ast;
        let mut at = stated;
        loop {
            charge(budget)?;
            match at.kind(ast) {
                SyntaxKind::ParenthesizedType => at = at.type_(ast),
                SyntaxKind::TypeLiteral => return Some(at.symbol(ast)),
                SyntaxKind::UnionType => {
                    let mut rest = None;
                    for part in at.types(ast).nodes(ast) {
                        charge(budget)?;
                        if is_nullish_type_node(ast, part) {
                            continue;
                        }
                        if rest.is_some() {
                            return None;
                        }
                        rest = Some(part);
                    }
                    at = rest?;
                }
                SyntaxKind::TypeReference => {
                    if let Some(alias) = self.alias_of(at, names) {
                        at = alias;
                        continue;
                    }
                    let symbol = self.sure_type(at.type_name(ast), names)?;
                    return self
                        .sym(symbol)
                        .flags
                        .intersects(SymbolFlags::INTERFACE | SymbolFlags::CLASS)
                        .then_some(symbol);
                }
                _ => return None,
            }
        }
    }

    /// The type of an element of a value of the type `stated`: an array's,
    /// a record's, a string's.
    pub(super) fn written_element(
        &mut self,
        stated: Written,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<Written> {
        let ast = self.ast;
        let mut at = match stated {
            Written::Type(at) => at,
            Written::Primitive => return Some(Written::Primitive),
            _ => return None,
        };
        loop {
            charge(budget)?;
            match at.kind(ast) {
                SyntaxKind::StringKeyword => return Some(Written::Primitive),
                SyntaxKind::ParenthesizedType | SyntaxKind::TypeOperator => at = at.type_(ast),
                SyntaxKind::ArrayType => return Some(Written::Type(at.element_type(ast))),
                SyntaxKind::TypeReference => {
                    if let Some(alias) = self.alias_of(at, names) {
                        at = alias;
                        continue;
                    }
                    let symbol = self.sure_type(at.type_name(ast), names)?;
                    if !self.is_librarys(symbol, names) {
                        return None;
                    }
                    let index = match ast.names.text(&self.sym(symbol).name) {
                        "Array" | "ReadonlyArray" => 0,
                        "Record" => 1,
                        "Uint8Array" => return Some(Written::Number),
                        _ => return None,
                    };
                    return at.type_arguments(ast).iter().nth(index).map(Written::Type);
                }
                _ => return None,
            }
        }
    }

    /// The type of the result of a call of `called`, a function or a
    /// method whose one declaration states it.
    fn written_result(
        &mut self,
        called: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<Written> {
        let ast = self.ast;
        let called = skip_parentheses(ast, called);
        let declaration = match called.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.sure_value(called, names)?;
                match self.one_declaration(symbol) {
                    Some(declaration) => declaration,
                    // (`Number(x)`: a variable and an interface.)
                    _ if self.is_librarys(symbol, names)
                        && ast.names.text(&self.sym(symbol).name) == "Number" =>
                    {
                        return Some(Written::Number);
                    }
                    _ => return None,
                }
            }
            SyntaxKind::PropertyAccessExpression => {
                let (object, name) = (called.expression(ast), called.name(ast));
                match self.namespace_member(object, name, names) {
                    Some(member) => member,
                    None => {
                        let stated = self.written_type(object, names, budget)?;
                        // (What a string's or a number's method gives: a
                        // primitive, or an array or iterator of such.)
                        if self.is_primitive(stated, names, budget) {
                            return Some(Written::Array);
                        }
                        self.written_member(object, stated, name, names, budget)?
                    }
                }
            }
            _ => return None,
        };
        let function = match declaration.kind(ast) {
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature => declaration,
            SyntaxKind::VariableDeclaration
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::Parameter => match self.declared_type(declaration)? {
                Written::Type(stated) if stated.kind(ast) == SyntaxKind::FunctionType => stated,
                _ => return None,
            },
            _ => return None,
        };
        let result = function.type_(ast);
        // (A generator's or an `async` function's is written too.)
        result.is_some().then_some(Written::Type(result))
    }

    /// Whether the value of `expression` is a primitive by its written type.
    pub(super) fn is_written_primitive(
        &mut self,
        expression: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        self.written_type(expression, names, budget)
            .is_some_and(|stated| self.is_primitive(stated, names, budget))
    }

    /// Whether a value of the type `stated` is a primitive alone.
    pub(super) fn is_primitive(
        &mut self,
        stated: Written,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let stated = match stated {
            Written::Number | Written::Primitive => return true,
            Written::Array => return false,
            Written::Value(value) => {
                return match value.kind(ast) {
                    SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => true,
                    SyntaxKind::BinaryExpression => {
                        makes_a_primitive(value.operator_token(ast).kind(ast))
                    }
                    _ => false,
                };
            }
            Written::Type(stated) => stated,
        };
        let mut stack = vec![stated];
        while let Some(node) = stack.pop() {
            if charge(budget).is_none() {
                return false;
            }
            match node.kind(ast) {
                SyntaxKind::ParenthesizedType => stack.push(node.type_(ast)),
                SyntaxKind::UnionType => {
                    stack.extend(node.types(ast).nodes(ast).iter().take(PARTS));
                }
                SyntaxKind::TypeReference => match self.alias_of(node, names) {
                    Some(alias) => stack.push(alias),
                    None => return false,
                },
                _ if is_primitive_type_node(ast, node) => {}
                _ => return false,
            }
        }
        true
    }

    /// Whether a value of the type `stated` is a primitive or one of the
    /// default library's whose methods run no function of the program
    /// (`CONTAINERS`).
    pub(super) fn is_container(
        &mut self,
        stated: Written,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let stated = match stated {
            Written::Number | Written::Primitive | Written::Array => return true,
            Written::Value(value) => {
                return match value.kind(ast) {
                    SyntaxKind::ArrayLiteralExpression
                    | SyntaxKind::RegularExpressionLiteral
                    | SyntaxKind::PrefixUnaryExpression
                    | SyntaxKind::PostfixUnaryExpression => true,
                    SyntaxKind::BinaryExpression => {
                        makes_a_primitive(value.operator_token(ast).kind(ast))
                    }
                    SyntaxKind::NewExpression => {
                        let made = skip_parentheses(ast, value.expression(ast));
                        made.kind(ast) == SyntaxKind::Identifier
                            && self
                                .sure_value(made, names)
                                .is_some_and(|symbol| self.is_one_of(symbol, &[&CONTAINERS], names))
                    }
                    _ => false,
                };
            }
            Written::Type(stated) => stated,
        };
        let mut stack = vec![stated];
        while let Some(node) = stack.pop() {
            if charge(budget).is_none() {
                return false;
            }
            match node.kind(ast) {
                SyntaxKind::ParenthesizedType => stack.push(node.type_(ast)),
                SyntaxKind::TypeOperator if node.operator(ast) == SyntaxKind::ReadonlyKeyword => {
                    stack.push(node.type_(ast));
                }
                SyntaxKind::ArrayType | SyntaxKind::TupleType => {}
                SyntaxKind::UnionType => {
                    stack.extend(node.types(ast).nodes(ast).iter().take(PARTS))
                }
                SyntaxKind::TypeReference => {
                    if let Some(alias) = self.alias_of(node, names) {
                        stack.push(alias);
                    } else if !self
                        .sure_type(node.type_name(ast), names)
                        .is_some_and(|symbol| self.is_one_of(symbol, &[&CONTAINERS], names))
                    {
                        return false;
                    }
                }
                _ if is_primitive_type_node(ast, node) => {}
                _ => return false,
            }
        }
        true
    }

    /// Whether `symbol` is the default library's and has one of the names
    /// of `lists`.
    pub(super) fn is_one_of(
        &self,
        symbol: SymbolId,
        lists: &[&[&str]],
        names: &mut WrittenNames<'_>,
    ) -> bool {
        let name = self.ast.names.text(&self.sym(symbol).name);
        lists.iter().any(|list| list.contains(&name)) && self.is_librarys(symbol, names)
    }

    /// Whether the call of the member `called` (a property access) is of a
    /// method of a primitive or of one of the default library's containers
    /// that runs no function but its arguments'; the name of a member the
    /// program writes too is its caller's to refuse.
    pub(super) fn is_containers_method(
        &mut self,
        called: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        if called.kind(ast) != SyntaxKind::PropertyAccessExpression
            || CALLS_ITS_ARGUMENT.contains(&called.name(ast).text(ast))
        {
            return false;
        }
        self.written_type(called.expression(ast), names, budget)
            .is_some_and(|stated| self.is_container(stated, names, budget))
    }

    /// Whether the value of `expression` is of a type of the default
    /// library's by its written type (`CONTAINERS`, `DATA`): no namespace,
    /// but one assigned to the type, which is let out as a value.
    pub(super) fn is_librarys_object(
        &mut self,
        expression: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let Some(stated) = self.written_type(expression, names, budget) else {
            return false;
        };
        if let Written::Type(node) = stated
            && node.kind(ast) == SyntaxKind::TypeReference
            && self
                .sure_type(node.type_name(ast), names)
                .is_some_and(|symbol| self.is_one_of(symbol, &[&DATA], names))
        {
            return true;
        }
        self.is_container(stated, names, budget)
    }

    /// Whether the value of `expression`, a name, an access or a call,
    /// holds no function of the program by its written type: a primitive,
    /// an array, a record or an object of such (`Self::states_data`). A
    /// value the type is read from (`let x = { … }`) is pushed on `stack`
    /// for the caller to ask about, by the type it gives.
    pub(super) fn is_written_data(
        &mut self,
        expression: Node,
        stack: &mut Vec<(Node, Asked)>,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        match self.written_type(expression, names, budget) {
            Some(Written::Number | Written::Primitive) => true,
            Some(Written::Type(stated)) => self.states_data(stated, names, budget),
            Some(Written::Value(value)) if value.kind(self.ast) != SyntaxKind::ThisKeyword => {
                stack.push((value, Asked::Type));
                true
            }
            Some(Written::Value(_) | Written::Array) | None => false,
        }
    }

    /// Whether the type arguments of the call or `new` `call` hold no
    /// function (`Self::states_data`); `None` where it has none.
    pub(super) fn type_arguments_state(
        &mut self,
        call: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> Option<bool> {
        let arguments = call.type_arguments(self.ast);
        (arguments.len() > 0).then(|| {
            arguments
                .iter()
                .take(PARTS)
                .all(|argument| self.states_data(argument, names, budget))
        })
    }

    /// Whether the type of `call`, a call or a `new` of the default
    /// library's with no type arguments, holds a function only where its
    /// arguments' types do: a `new` of a class of no type parameter
    /// (`NOT_GENERIC`), a call whose one declaration states a result that
    /// holds none, and a generic class's `new` or an `Array.from` whose
    /// argument tells the elements (`Self::tells_its_elements`). Another
    /// may be of `any` (`new Map()`, `new Array(3)`, `Object.create(o)`).
    pub(super) fn makes_typed_data(
        &mut self,
        call: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let made = skip_parentheses(ast, call.expression(ast));
        if call.kind(ast) == SyntaxKind::NewExpression {
            if made.kind(ast) != SyntaxKind::Identifier {
                return false;
            }
            if NOT_GENERIC.contains(&made.text(ast)) {
                return true;
            }
        } else if let Some(Written::Type(result)) = self.written_result(made, names, budget) {
            return self.states_data(result, names, budget);
        } else if made.kind(ast) != SyntaxKind::PropertyAccessExpression
            || made.expression(ast).kind(ast) != SyntaxKind::Identifier
            || made.expression(ast).text(ast) != "Array"
            || made.name(ast).text(ast) != "from"
        {
            return false;
        }
        let first = call.arguments(ast).iter().next();
        first.is_some_and(|first| self.tells_its_elements(first, names, budget))
    }

    /// Whether the type of `argument`, an iterable, is one with elements,
    /// by which a generic of the library's is inferred: a written type that
    /// is no primitive (`null` infers `any`), an array literal or a `new`,
    /// or what a method of a container gives.
    fn tells_its_elements(
        &mut self,
        argument: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        match self.written_type(argument, names, budget) {
            Some(Written::Type(stated)) => !self.is_primitive(Written::Type(stated), names, budget),
            Some(Written::Value(value)) => matches!(
                value.kind(ast),
                SyntaxKind::ArrayLiteralExpression | SyntaxKind::NewExpression
            ),
            Some(Written::Number | Written::Primitive | Written::Array) => false,
            None => {
                let call = skip_parentheses(ast, argument);
                call.kind(ast) == SyntaxKind::CallExpression
                    && self.is_containers_method(
                        skip_parentheses(ast, call.expression(ast)),
                        names,
                        budget,
                    )
            }
        }
    }

    /// Whether the type node `stated` holds no function: primitives, their
    /// enums and literals, arrays, tuples and the library's containers of
    /// such, and objects whose members are properties of such (a type that
    /// holds itself does where its other parts do).
    pub(super) fn states_data(
        &mut self,
        stated: Node,
        names: &mut WrittenNames<'_>,
        budget: &mut usize,
    ) -> bool {
        let ast = self.ast;
        let mut seen: FxHashSet<SymbolId> = FxHashSet::default();
        let mut stack = vec![stated];
        while let Some(node) = stack.pop() {
            if charge(budget).is_none() || node.is_nil() {
                return false;
            }
            match node.kind(ast) {
                _ if is_primitive_type_node(ast, node) => {}
                SyntaxKind::ArrayType => stack.push(node.element_type(ast)),
                SyntaxKind::TupleType => stack.extend(node.elements(ast).iter().take(PARTS)),
                SyntaxKind::UnionType | SyntaxKind::IntersectionType => {
                    stack.extend(node.types(ast).nodes(ast).iter().take(PARTS));
                }
                SyntaxKind::ParenthesizedType
                | SyntaxKind::NamedTupleMember
                | SyntaxKind::RestType
                | SyntaxKind::OptionalType
                | SyntaxKind::TypeOperator
                | SyntaxKind::PropertySignature
                | SyntaxKind::IndexSignature => stack.push(node.type_(ast)),
                // (`{}` is a type of any value.)
                SyntaxKind::TypeLiteral if node.members(ast).len() == 0 => return false,
                SyntaxKind::TypeLiteral => stack.extend(node.members(ast).iter().take(PARTS)),
                SyntaxKind::TypeReference => {
                    let Some(symbol) = self.sure_type(node.type_name(ast), names) else {
                        return false;
                    };
                    if self.is_one_of(symbol, &[&CONTAINERS, &DATA], names) {
                        stack.extend(node.type_arguments(ast).iter().take(PARTS));
                        continue;
                    }
                    if node.type_arguments(ast).len() > 0 || self.is_librarys(symbol, names) {
                        return false;
                    }
                    if !seen.insert(symbol) {
                        continue;
                    }
                    for &declaration in self.sym(symbol).declarations.iter() {
                        // (Each one on the stack is to be charged.)
                        if charge(budget).is_none() || stack.len() > *budget {
                            return false;
                        }
                        match declaration.kind(ast) {
                            SyntaxKind::EnumDeclaration | SyntaxKind::EnumMember => {}
                            SyntaxKind::TypeAliasDeclaration => stack.push(declaration.type_(ast)),
                            SyntaxKind::InterfaceDeclaration
                                if declaration.heritage_clauses(ast).nodes(ast).is_empty()
                                    && declaration.members(ast).len() > 0 =>
                            {
                                stack.extend(declaration.members(ast).iter().take(PARTS));
                            }
                            _ => return false,
                        }
                    }
                }
                _ => return false,
            }
        }
        true
    }
}

/// The value of the constant's initializer `initializer` past the forms
/// that keep its literal type: parentheses, `!`, `satisfies` and `as const`.
pub(super) fn past_const_assertions(ast: &Ast, initializer: Node) -> Node {
    let mut at = initializer;
    while at.is_some()
        && (matches!(
            at.kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression
        ) || is_const_assertion(ast, at))
    {
        at = at.expression(ast);
    }
    at
}

/// The name of the property a string's or a number's literal `value` is a
/// key of, a number's with its sign.
pub(super) fn literal_name(ast: &Ast, value: Node) -> Option<Name> {
    if value.is_nil() {
        return None;
    }
    if is_string_or_numeric_literal_like(ast, value) {
        return Some(value.text_name(ast));
    }
    if value.kind(ast) != SyntaxKind::PrefixUnaryExpression {
        return None;
    }
    let operand = value.operand(ast);
    if operand.kind(ast) != SyntaxKind::NumericLiteral {
        return None;
    }
    match value.operator(ast) {
        SyntaxKind::PlusToken => Some(operand.text_name(ast)),
        // (`-0` is a key of `0`.)
        SyntaxKind::MinusToken if operand.text(ast) == "0" => Some(operand.text_name(ast)),
        SyntaxKind::MinusToken => Some(ast.names.intern(&format!("-{}", operand.text(ast)))),
        _ => None,
    }
}

/// Whether the type node `node`, or nil, is `unique symbol`.
pub(super) fn is_unique_symbol_type_node(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && node.kind(ast) == SyntaxKind::TypeOperator
        && node.operator(ast) == SyntaxKind::UniqueKeyword
}

/// Whether `declaration` is a parameter's or a member's with a `?`.
pub(super) fn is_optional(ast: &Ast, declaration: Node) -> bool {
    declaration.is_some()
        && matches!(
            declaration.kind(ast),
            SyntaxKind::Parameter | SyntaxKind::PropertyDeclaration | SyntaxKind::PropertySignature
        )
        && has_question_token(ast, declaration)
}

/// Whether the type node `node` is `null` or `undefined`.
fn is_nullish_type_node(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::UndefinedKeyword
        || node.kind(ast) == SyntaxKind::LiteralType
            && node.literal(ast).kind(ast) == SyntaxKind::NullKeyword
}

/// Whether the type node `node` states a primitive by itself: a keyword, a
/// literal, a template literal, a `keyof`.
fn is_primitive_type_node(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::StringKeyword
        | SyntaxKind::NumberKeyword
        | SyntaxKind::BooleanKeyword
        | SyntaxKind::BigIntKeyword
        | SyntaxKind::SymbolKeyword
        | SyntaxKind::UndefinedKeyword
        | SyntaxKind::VoidKeyword
        | SyntaxKind::NeverKeyword
        | SyntaxKind::LiteralType
        | SyntaxKind::TemplateLiteralType => true,
        SyntaxKind::TypeOperator => node.operator(ast) == SyntaxKind::KeyOfKeyword,
        _ => false,
    }
}
