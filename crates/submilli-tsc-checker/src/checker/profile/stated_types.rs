//! What the program states of an expression's type, before any narrowing:
//! the type of the variable or the property it reads, of the result of the
//! function it calls (PRF-033, D-1017; PRF-035, D-1118).
//!
//! The rows of a condition whose value may be another than TypeScript
//! narrows by ([`super::left_ways`], [`super::case_truth`]) ask within a flow
//! walk what an operand may be, which TypeScript does not ask. So no flow
//! walk is asked for the answer, and none that may make a cycle TypeScript
//! has not: while another type is being resolved, only what is known, or
//! written as a type that asks for no expression's ([`Checker::is_told`]).
//! A variable of no written type is then told by its first value, where that
//! is a literal, a call of a function with a written result, or another
//! such (I-904): a type that holds the variable's. And an object type is asked
//! for its members, as its truth is asked by them, only where its bases ask
//! for no expression ([`Checker::members_are_told`]).
//!
//! An operand that its stated type leaves open is asked of the type it has
//! where it is read ([`Checker::operand_may`], I-1196): by a flow walk of its
//! own, asked where the answer cannot depend on the walk around it: while no
//! loop is being analyzed, not within another such walk, and, while another
//! type is being resolved, only where the walk asks for none that is not told
//! ([`super::told_walks`], I-1735). Asked elsewhere, the stated type stands:
//! wider, never wrong.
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

use crate::prelude::*;

/// Most accesses and calls of an expression whose stated type is read
/// (`a.b.c`, `a.b().c`): past them it may be of any value.
const STEPS: usize = 16;

/// Most variables whose first value is followed to tell the type of one.
const FIRST_VALUES: usize = 4;

/// Most types read of what a type is made of, to tell whether a relation of
/// it asks for an expression's type.
const RELATED: usize = 64;

/// The answers of [`Checker::type_stated_of`], once told.
#[derive(Debug, Default)]
pub(super) struct StatedTypes {
    /// Whether the walk of an operand's own type runs
    /// ([`Checker::operand_may`]).
    is_asking: bool,
    /// What the values of an operand may be: told, or left open by its
    /// stated type and waiting for a walk of its own (`None`).
    answers: FxHashMap<(Node, Truth), Option<bool>>,
    /// By operand, whether its walk asks for no type that is not told.
    told_walks: FxHashMap<Node, bool>,
    /// By the name of a property access, the type stated for the property,
    /// once told.
    properties: FxHashMap<Node, Stated>,
    /// By the name of a property access, the part of the holder's type
    /// whose property was not told ([`Checker::property_is_told`]): asked
    /// first at the next walk.
    untold: FxHashMap<Node, TypeId>,
}

/// What is asked of an operand's values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Truth {
    /// Whether one is falsy.
    Falsy,
    /// Whether one is falsy and neither `null` nor `undefined`.
    PresentFalsy,
    /// Whether one is truthy and not `true`.
    Other,
    /// Whether one is falsy and not `false`.
    OtherFalsy,
}

/// The type stated for what an expression reads, before any narrowing.
#[derive(Clone, Copy, Debug)]
pub(super) enum Stated {
    Type(TypeId),
    /// None: the expression is no reference and no call, or one whose type
    /// is not read.
    None,
    /// Not told yet: to ask for it here may make a cycle that TypeScript has
    /// not ([`Checker::is_told`]).
    Untold,
}

/// How an expression reads on from what is before it.
#[derive(Clone, Copy)]
enum Step {
    /// The property of this name.
    Property(Node),
    /// The property or element that this key names, no literal.
    Keyed(Node),
    /// The result of its call.
    Call,
}

impl Checker<'_> {
    /// The type of the variable or the property that `expression` reads, or
    /// of the result of its call, before any narrowing, so that no flow walk
    /// is asked within another; `undefined` too of a chain that may read
    /// nothing; of an assignment, whose value its target holds, that of the
    /// target; none of any other expression.
    pub(super) fn type_stated_of(&mut self, expression: Node) -> Stated {
        self.type_stated_within(expression, FIRST_VALUES)
    }

    /// [`Self::type_stated_of`], by the first values of `left` variables at
    /// most.
    fn type_stated_within(&mut self, expression: Node, left: usize) -> Stated {
        let ast = self.ast;
        let mut steps = Vec::new();
        let mut at = expression;
        loop {
            let step = match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression => None,
                SyntaxKind::PropertyAccessExpression => Some(Step::Property(at.name(ast))),
                SyntaxKind::ElementAccessExpression => {
                    let key = at.argument_expression(ast);
                    Some(if is_string_or_numeric_literal_like(ast, key) {
                        Step::Property(key)
                    } else {
                        Step::Keyed(key)
                    })
                }
                SyntaxKind::CallExpression => Some(Step::Call),
                SyntaxKind::BinaryExpression
                    if steps.is_empty()
                        && (at.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                            || is_logical_or_coalescing_assignment_expression(ast, at)) =>
                {
                    at = at.left(ast);
                    continue;
                }
                _ => break,
            };
            if let Some(step) = step {
                if steps.len() >= STEPS {
                    return Stated::None;
                }
                steps.push((step, at.question_dot_token(ast).is_some()));
            }
            at = at.expression(ast);
        }
        let mut stated = match at.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.get_resolved_symbol(at);
                self.type_stated_of_symbol(symbol, left)
            }
            SyntaxKind::ThisKeyword => self.class_of_this(at),
            _ => return Stated::None,
        };
        let mut may_end = false;
        for (step, is_optional) in steps.into_iter().rev() {
            let Stated::Type(of) = stated else {
                return stated;
            };
            stated = match step {
                Step::Property(name) => self.property_stated_by(of, name, left),
                Step::Keyed(key) => self.element_stated_by(of, key, left),
                Step::Call => self.result_stated_by(of),
            };
            may_end |= is_optional
                && matches!(stated, Stated::Type(_))
                && self.get_non_nullable_type(of) != of;
        }
        match stated {
            // (A chain that ends at a `?.` is `undefined`.)
            Stated::Type(read) if may_end => {
                let absent = self.undefined_type;
                Stated::Type(self.get_union_type(&[read, absent]))
            }
            _ => stated,
        }
    }

    /// The type stated for the property `name` of a value of the type `of`,
    /// where it is not `null` or `undefined`; none of a private name.
    fn property_stated_by(&mut self, of: TypeId, name: Node, left: usize) -> Stated {
        let ast = self.ast;
        if name.kind(ast) == SyntaxKind::PrivateIdentifier {
            return Stated::None;
        }
        if let Some(&known) = self.left_ways.stated.properties.get(&name) {
            return known;
        }
        if !self.property_is_told(of, name) {
            return Stated::Untold;
        }
        let holder = self.get_non_nullable_type(of);
        let holder = self.get_apparent_type(holder);
        let property = self.get_property_of_type(holder, &name.text_name(ast));
        let stated = self.type_stated_of_symbol(property, left);
        if !matches!(stated, Stated::Untold) {
            self.left_ways.stated.properties.insert(name, stated);
        }
        stated
    }

    /// The type stated for what the key `key` names of a value of the type
    /// `of`, and `undefined`, as it may name none; asked only while nothing
    /// else is being resolved.
    fn element_stated_by(&mut self, of: TypeId, key: Node, left: usize) -> Stated {
        if !self.type_resolutions.is_empty() {
            return Stated::Untold;
        }
        let Some(left) = left.checked_sub(1) else {
            return Stated::None;
        };
        let Stated::Type(key) = self.type_stated_within(key, left) else {
            return Stated::None;
        };
        let holder = self.get_non_nullable_type(of);
        let element = self.get_indexed_access_type_or_undefined(
            holder,
            key,
            AccessFlags::NONE,
            Node::NIL,
            None,
        );
        if element.is_nil() {
            return Stated::None;
        }
        let absent = self.undefined_type;
        Stated::Type(self.get_union_type(&[element, absent]))
    }

    /// Whether the value of `operand` may be of the truth `truth`: by its
    /// stated type `stated`, and, where that leaves it open and `operand` reads
    /// a variable of primitives that nothing writes, by the type it is
    /// narrowed to where it is read. Kept once it is told; `None` where it may be, and a
    /// later question may be told otherwise.
    pub(super) fn operand_may(
        &mut self,
        operand: Node,
        stated: impl FnOnce(&mut Self) -> Stated,
        truth: Truth,
    ) -> Option<bool> {
        match self.left_ways.stated.answers.get(&(operand, truth)) {
            Some(Some(known)) => return Some(*known),
            // (Neither its stated type nor that type's members again, at each
            // walk past it.)
            Some(None) => {}
            None => {
                let stated = match stated(self) {
                    Stated::Untold => return None,
                    Stated::None => return Some(true),
                    Stated::Type(stated) if !self.members_are_told(stated) => return None,
                    Stated::Type(stated) => stated,
                };
                let may = self.may_be_of(stated, truth);
                let is_left_open =
                    may && self.is_all_primitive(stated) && self.is_narrowed_by_name(operand);
                let told = (!is_left_open).then_some(may);
                let answers = &mut self.left_ways.stated.answers;
                answers.insert((operand, truth), told);
                if told.is_some() {
                    return told;
                }
            }
        }
        if self.left_ways.stated.is_asking
            || !self.flow_loop_stack.is_empty()
            || !self.type_resolutions.is_empty() && !self.is_walk_told(operand)
        {
            return None;
        }
        self.left_ways.stated.is_asking = true;
        let read = self.get_type_of_expression(operand);
        self.left_ways.stated.is_asking = false;
        let told = Some(self.may_be_of(read, truth));
        let answers = &mut self.left_ways.stated.answers;
        answers.insert((operand, truth), told);
        told
    }

    /// [`Self::walk_is_told`], read once for each operand.
    fn is_walk_told(&mut self, operand: Node) -> bool {
        if let Some(&known) = self.left_ways.stated.told_walks.get(&operand) {
            return known;
        }
        let is_told = self.walk_is_told(operand);
        self.left_ways.stated.told_walks.insert(operand, is_told);
        is_told
    }

    /// Whether `operand`'s stated type leaves `truth` open, and a walk of its
    /// own is still to tell it.
    pub(super) fn is_left_open(&self, operand: Node, truth: Truth) -> bool {
        self.left_ways.stated.answers.get(&(operand, truth)) == Some(&None)
    }

    /// Whether a value of `t` may be of the truth `truth`.
    fn may_be_of(&mut self, t: TypeId, truth: Truth) -> bool {
        let rest = match truth {
            Truth::Other => return self.has_other_truth(t),
            Truth::OtherFalsy => return self.has_other_falsity(t),
            Truth::Falsy => self.get_type_with_facts(t, TypeFacts::FALSY),
            Truth::PresentFalsy => {
                let falsy = self.get_type_with_facts(t, TypeFacts::FALSY);
                self.get_type_with_facts(falsy, TypeFacts::NE_UNDEFINED_OR_NULL)
            }
        };
        !self.ty(rest).flags.intersects(TypeFlags::NEVER)
    }

    /// Whether `operand` reads a variable that holds what the tests before it
    /// say: a `const`, or a parameter or a local that nothing assigns.
    /// TypeScript keeps the narrowing of any other past a write that its flow
    /// does not see (a call's, one through another name of the object, a
    /// getter's), or narrows it by a comparison whose other operand writes it
    /// (`m === (m = w, false)`), and what the condition tells of another
    /// variable would rest on it. (Nor is one that may hold an object asked:
    /// an object may be of two members of a union where a test tells one.)
    fn is_narrowed_by_name(&mut self, operand: Node) -> bool {
        let read = skip_parentheses(self.ast, operand);
        if read.kind(self.ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.get_resolved_symbol(read);
        self.is_constant_variable(symbol)
            || self.is_parameter_or_mutable_local_variable(symbol)
                && !self.is_symbol_assigned(symbol)
    }

    /// The type of the result of a call of a value of the type `callee`: of
    /// each of its overloads, as which one a call takes is not asked.
    fn result_stated_by(&mut self, callee: TypeId) -> Stated {
        if !self.members_are_told(callee) {
            return Stated::Untold;
        }
        let callee = self.get_non_nullable_type(callee);
        // (To join the signatures of a union's members compares their
        // types.)
        if !self.type_resolutions.is_empty()
            && self
                .ty(callee)
                .flags
                .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            return Stated::Untold;
        }
        let signatures = self.get_signatures_of_type(callee, SignatureKind::CALL);
        let mut results = Vec::with_capacity(signatures.len());
        for &signature in signatures.iter() {
            if !self.result_is_told(signature) {
                return Stated::Untold;
            }
            results.push(self.get_return_type_of_signature(signature));
        }
        if results.is_empty() {
            Stated::None
        } else {
            Stated::Type(self.get_union_type(&results))
        }
    }

    /// Whether the type of the result of `signature` may be asked here
    /// ([`Self::is_told`]).
    pub(super) fn result_is_told(&mut self, signature: SignatureId) -> bool {
        if self.type_resolutions.is_empty() || self.sig(signature).resolved_return_type.is_some() {
            return true;
        }
        let declaration = self.sig(signature).declaration;
        if declaration.is_nil() {
            return false;
        }
        let written = declaration.type_(self.ast);
        written.is_some()
            && self.ask_written(|checker, names| checker.asks_no_expression(written, names))
    }

    /// The type of `symbol`, unless there is none or it is not told yet.
    fn type_stated_of_symbol(&mut self, symbol: SymbolId, left: usize) -> Stated {
        if symbol.is_nil() || symbol == self.unknown_symbol {
            Stated::None
        } else if self.is_told(symbol) {
            Stated::Type(self.get_type_of_symbol(symbol))
        } else {
            self.type_of_first_value(symbol, left)
        }
    }

    /// A type that holds that of `symbol`, a variable of no written type
    /// that is not told ([`Self::is_told`]): the one stated for its first
    /// value (I-904), which `let a = open()` takes from the result written
    /// for `open`. (A variable that may be written is of the widened type of
    /// a literal: `let a = yes` of a `const yes = true` is a `boolean`.)
    fn type_of_first_value(&mut self, symbol: SymbolId, left: usize) -> Stated {
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        let Some(left) = left.checked_sub(1) else {
            return Stated::Untold;
        };
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_some()
            || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
            || declaration.initializer(ast).is_nil()
        {
            return Stated::Untold;
        }
        let value = skip_parentheses(ast, declaration.initializer(ast));
        match value.kind(ast) {
            // (A literal's type, and a function's own, ask for no other.)
            SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression => Stated::Type(self.get_type_of_symbol(symbol)),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if !is_const_assertion(ast, value) =>
            {
                self.type_written_as(value.type_(ast))
            }
            SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::CallExpression
            | SyntaxKind::NonNullExpression => match self.type_stated_within(value, left) {
                Stated::None | Stated::Untold => Stated::Untold,
                Stated::Type(stated) if self.is_constant_variable(symbol) => Stated::Type(stated),
                Stated::Type(stated) => Stated::Type(self.get_base_type_of_literal_type(stated)),
            },
            _ => Stated::Untold,
        }
    }

    /// The type the type node `written` states, where it asks for no
    /// expression's.
    pub(super) fn type_written_as(&mut self, written: Node) -> Stated {
        if self.ask_written(|checker, names| checker.asks_no_expression(written, names)) {
            Stated::Type(self.get_type_from_type_node(written))
        } else {
            Stated::Untold
        }
    }

    /// Whether the type of `symbol` may be asked here: not while another
    /// type is being resolved, whose question this walk may be part of,
    /// where it is neither known yet nor written as a type that asks for no
    /// expression's. To infer it could ask for the other in turn, a cycle
    /// that TypeScript, which does not ask, has not.
    pub(super) fn is_told(&mut self, symbol: SymbolId) -> bool {
        // (The deferred type of a union's property is of types known since the
        // property was made.)
        if self.type_resolutions.is_empty()
            || self
                .sym(symbol)
                .check_flags
                .intersects(CheckFlags::DEFERRED_TYPE)
            || self
                .value_symbol_links
                .try_get_without_id(symbol)
                .is_some_and(|links| links.resolved_type.is_some())
        {
            return true;
        }
        let ast = self.ast;
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return false;
        }
        let written = match declaration.kind(ast) {
            // (A function's own type asks for neither its parameters' nor
            // its result's.)
            SyntaxKind::FunctionDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature => return true,
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature => declaration.type_(ast),
            _ => return false,
        };
        written.is_some()
            && self.ask_written(|checker, names| checker.asks_no_expression(written, names))
    }

    /// Whether the property `name` of a value of the type `ty` may be asked
    /// for here ([`Self::is_told`]), of each part of `ty`: the property of a
    /// union asks for the types of each member's.
    fn property_is_told(&mut self, ty: TypeId, name: Node) -> bool {
        if self.type_resolutions.is_empty() {
            return true;
        }
        if let Some(&part) = self.left_ways.stated.untold.get(&name)
            && !self.property_of_part_is_told(part, name)
        {
            return false;
        }
        let mut pending = vec![ty];
        while let Some(part) = pending.pop() {
            let data = self.ty(part);
            if data.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(data.types());
            } else if !self.property_of_part_is_told(part, name) {
                self.left_ways.stated.untold.insert(name, part);
                return false;
            }
        }
        true
    }

    /// Whether each part of `ty`, or of what a type parameter extends, may be
    /// asked for its members here ([`Self::is_told`]), as its signatures and
    /// its truth are asked by them.
    pub(super) fn members_are_told(&mut self, ty: TypeId) -> bool {
        if self.type_resolutions.is_empty() {
            return true;
        }
        let mut pending = vec![ty];
        while let Some(part) = pending.pop() {
            let data = self.ty(part);
            if data.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(data.types());
            } else if data.flags.intersects(TypeFlags::INSTANTIABLE) {
                let constraint = self.get_base_constraint_of_type(part);
                if constraint.is_some() && constraint != part {
                    pending.push(constraint);
                }
            } else if !self.members_of_part_are_told(part) {
                return false;
            }
        }
        true
    }

    /// [`Self::members_are_told`] of `part`, no union and no intersection.
    /// To ask for its members asks for a class's bases, whose expression may
    /// be what is being resolved (`class A extends mixed(size(1))`, of a
    /// `size` that reads a member of an `A`).
    fn members_of_part_are_told(&mut self, part: TypeId) -> bool {
        let ast = self.ast;
        let data = self.ty(part);
        if !data.flags.intersects(TypeFlags::OBJECT)
            || data.object_flags.intersects(ObjectFlags::MEMBERS_RESOLVED)
        {
            return true;
        }
        let symbol = data.symbol;
        // (A tuple's are the library's.)
        if self.is_tuple_type(part) {
            return true;
        }
        if symbol.is_nil() {
            return false;
        }
        let Some(&declaration) = self.sym(symbol).declarations.first() else {
            return false;
        };
        // (A function's own ask for neither its parameters' types nor its
        // result's. The other declarations of an interface or a class are
        // asked with the first.)
        is_function_like(ast, declaration)
            || self.ask_written(|checker, names| checker.asks_no_expression(declaration, names))
    }

    /// Whether a relation of `ty` to another type may be asked here
    /// ([`Self::is_told`]): whether each member it may read, down the
    /// members' own, has its type written.
    pub(super) fn is_told_throughout(&mut self, ty: TypeId) -> bool {
        if self.type_resolutions.is_empty() {
            return true;
        }
        let mut seen = FxHashSet::default();
        let mut pending = vec![ty];
        while let Some(part) = pending.pop() {
            if !seen.insert(part) {
                continue;
            }
            if seen.len() > RELATED {
                return false;
            }
            let data = self.ty(part);
            let flags = data.flags;
            if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                pending.extend(data.types());
            } else if flags.intersects(TypeFlags::TYPE_PARAMETER) {
                let constraint = self.get_base_constraint_of_type(part);
                if constraint.is_some() {
                    pending.push(constraint);
                }
            } else if flags.intersects(TypeFlags::INSTANTIABLE) {
                return false;
            } else if flags.intersects(TypeFlags::OBJECT) {
                // (Made of another type's members.)
                if self
                    .ty(part)
                    .object_flags
                    .intersects(ObjectFlags::INSTANTIATED | ObjectFlags::MAPPED)
                {
                    let Some(members) = self.member_types_told(part) else {
                        return false;
                    };
                    pending.extend(members);
                    continue;
                }
                if !self.object_is_told_throughout(part) {
                    return false;
                }
                if self
                    .ty(part)
                    .object_flags
                    .intersects(ObjectFlags::REFERENCE)
                {
                    pending.extend(self.type_arguments_of(part).iter());
                }
            }
        }
        true
    }

    /// [`Self::is_told_throughout`] of the object type `part`, made of no
    /// other's members, but for its type arguments, which may be asked for
    /// where it is.
    fn object_is_told_throughout(&mut self, part: TypeId) -> bool {
        let ast = self.ast;
        let data = self.ty(part);
        let symbol = data.symbol;
        if data.object_flags.intersects(ObjectFlags::REFERENCE) {
            let reference = data.as_type_reference();
            let node = reference.node;
            if reference.resolved_type_arguments.is_empty()
                && node.is_some()
                && !self.ask_written(|checker, names| checker.writes_members(node, names))
            {
                return false;
            }
            if self.is_tuple_type(part) {
                return true;
            }
        }
        if symbol.is_nil() {
            return false;
        }
        let Some(&declaration) = self.sym(symbol).declarations.first() else {
            return false;
        };
        self.ask_written(|checker, names| {
            checker.is_librarys(symbol, names)
                || (is_class_like(ast, declaration)
                    || matches!(
                        declaration.kind(ast),
                        SyntaxKind::InterfaceDeclaration
                            | SyntaxKind::TypeLiteral
                            | SyntaxKind::FunctionType
                    ))
                    && checker.writes_members(declaration, names)
        })
    }

    /// [`Self::property_is_told`] of `part`, no union and no intersection.
    fn property_of_part_is_told(&mut self, part: TypeId, name: Node) -> bool {
        let flags = self.ty(part).flags;
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            return false;
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            // (A primitive's are the prelude's, each written.)
            return true;
        }
        if !self.members_of_part_are_told(part) {
            return false;
        }
        let property = self.get_property_of_type(part, &name.text_name(self.ast));
        property.is_nil() || (self.is_told(property) && self.is_told_to_a_write(property))
    }

    /// Whether the type a write to `property` takes, which a union's
    /// property asks for too, may be asked here ([`Self::is_told`]), where
    /// its type may be: the one a setter's parameter states, if any.
    fn is_told_to_a_write(&mut self, property: SymbolId) -> bool {
        let ast = self.ast;
        let setter = get_declaration_of_kind(ast, &self.symbols, property, SyntaxKind::SetAccessor);
        if setter.is_nil() {
            return true;
        }
        let written = get_effective_set_accessor_type_annotation_node(ast, setter);
        written.is_nil()
            || self.ask_written(|checker, names| checker.asks_no_expression(written, names))
    }

    /// The instance type of the class whose member reads `this`, where it
    /// states no other, and its bases may be asked for ([`Self::is_told`]).
    fn class_of_this(&mut self, this: Node) -> Stated {
        let ast = self.ast;
        let member = self.get_this_container(this, false, false);
        let class = member.parent(ast);
        if class.is_nil() || !is_class_like(ast, class) || is_static(ast, member) {
            return Stated::None;
        }
        if is_function_like(ast, member) && get_this_parameter(ast, member).is_some() {
            return Stated::None;
        }
        if !self.type_resolutions.is_empty()
            && !self.ask_written(|checker, names| checker.asks_no_expression(class, names))
        {
            return Stated::Untold;
        }
        let symbol = self.get_symbol_of_declaration(class);
        Stated::Type(self.get_declared_type_of_symbol(symbol))
    }
}
