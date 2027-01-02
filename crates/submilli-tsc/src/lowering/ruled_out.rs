//! The values TypeScript rules out by the truth of a `!` (INT-161, D-1046).
//!
//! TypeScript types `!users[id]` `false`, as an element is an object, though
//! the element may be missing; and `!found` `true` past the callback that sets
//! `found`. So it types what follows from it narrower than the value may be:
//! `id && !users[id]` is a `false | ""`, `!users[id] && name` a `false`, and a
//! local of the first is `never` past a test of it.
//!
//! The expressions such a value reaches are lowered at the type TypeScript
//! gives them where that `!` is a `boolean`: one walk of the script, before
//! anything is lowered, finds each `!` whose operand may be another value than
//! its type's ([`Lowerer::note_ruled_out`]), and the type goes on from it, by
//! the checker's own functions, through the operators and into the locals; a
//! read of such a local is of what the checker's flow walk leaves of it there.
//! `Lowerer::expression_facts` gives these types to the lowering. The checker's
//! are as they were, and so is what the program is told.
//!
//! It goes on into a function that nothing but calls by its name take too: its
//! parameters and its result; and into the type argument inferred of an argument.
//! But a read that TypeScript types `never` goes to a place of a stated type as one:
//! it is of every type, and the back end carries what it is
//! ([`Lowerer::is_carried_to`]).
//!
//! Where it goes out of a generic function, its type goes on with an `unknown` for
//! each type parameter of that one, which nothing outside can name
//! ([`Lowerer::write_outside`]).
//!
//! Any other place (a member, an element, a method's parameter or result) keeps the
//! type the program or another expression gives it. The value is stored there as
//! it is, as JavaScript stores it, since the back end finds what it is where it is
//! used ([`RuledOut::untested`]); and an operator that takes a read of such a
//! place sees any boolean in it ([`RuledOut::views`]). Where the back end reads a
//! value by the type of its place ([`Lowerer::is_laid_out_by_type`]), or an operator
//! computes with it ([`RuledOut::taken`]), the value goes there as the `never` it
//! is to TypeScript ([`Lowerer::value_of_any_type`]), which is of every type; and
//! the library's own function gets a primitive it converts ([`Primitive`]). It is
//! tested, and throws a `TypeError`, only where JavaScript throws one or the back
//! end has no reading of it ([`Input::Tested`]).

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

use std::collections::VecDeque;

use rustc_hash::{FxHashMap, FxHashSet};
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Ident, Span, StmtId, Type, UnOp};

use super::dispatch::Temporary;
use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step, present};
use super::stale_reads::{comma_result, is_value_operator};
use crate::flow_walks::left_by_the_walk;
use crate::getter_reads::operator_type;
use crate::narrowing_rules::parts;
use crate::prelude::{
    AssignmentKind, Ast, Checker, ContextFlags, ExpressionFacts, MapperId, ModifierFlags, Node,
    NodeFlags, ObjectFlags, SignatureId, SignatureKind, SymbolFlags, SymbolId, SyntaxKind,
    TypeFacts, TypeFlags, TypeId, get_assignment_target_kind, is_const_type_reference,
};
use crate::type_parts::{HeldWalk, held_parts, holds_part};

/// Most members the type of an expression or of a slot has beside those TypeScript
/// gives it: one with more is an `unknown`, which any value is.
const MOST_MEMBERS: usize = 32;

/// The role of the temporary that holds a value TypeScript rules out, whatever
/// it is ([`Lowerer::value_of_any_type`]).
pub(super) const ANY_TEMPORARY: &str = "any";

/// The types the lowering gives in place of TypeScript's.
#[derive(Default)]
pub(super) struct RuledOut {
    /// Of each expression that may have a value TypeScript rules out.
    types: FxHashMap<Node, TypeId>,
    /// Of the slot of each local that holds such a value, by its declaration.
    slots: FxHashMap<Node, TypeId>,
    /// Of the result of each function of `called` that may give such a value.
    results: FxHashMap<Node, TypeId>,
    /// The functions nothing takes but the calls of them, where each is written
    /// or by its name, with those calls.
    called: FxHashMap<Node, Vec<Node>>,
    /// The parameter of a function of `called` each argument and default goes to.
    parameters: FxHashMap<Node, Node>,
    /// The parameters of those the back end follows each value TypeScript rules
    /// out into, from a read that may find none ([`Lowerer::is_followed_to`]).
    followed: FxHashSet<Node>,
    /// The signature of each call with a type argument inferred of such a value.
    signatures: FxHashMap<Node, SignatureId>,
    /// The type of each function with a wider result or parameter, by the
    /// function and by the declaration of its name.
    functions: FxHashMap<Node, TypeId>,
    /// The reads lowered at the type of their place and then seen as one of
    /// `types`, by a cast that tests nothing.
    views: FxHashSet<Node>,
    /// The read of `views` being lowered at the type of its place.
    viewing: Option<Node>,
    /// The expressions of `types` that what holds them takes at TypeScript's
    /// type ([`Place::Own`]), but while they are lowered.
    taken: FxHashSet<Node>,
    /// Those that go to their place as they are, though not of its type: the back
    /// end finds what each is where it is used.
    untested: FxHashSet<Node>,
}

/// How a place that the back end reads by its type takes a value that is not of it.
#[derive(Clone, Copy)]
enum Input {
    /// As the `never` the value is to TypeScript, of any type.
    Any,
    /// So, seen at the type of the place: an element is read by it.
    Receiver,
    /// Converted to this primitive, as JavaScript's own function converts it.
    Converted(Primitive),
    /// Tested, a `TypeError`: as JavaScript's own for what is called or iterated
    /// ([`Lowerer::is_used_by_kind`]) or has a member updated that may be absent; what is thrown is an `Error` (O-19), and the
    /// back end finds an element by a number or a name.
    Tested,
}

/// A primitive that a function of JavaScript's converts its argument to.
#[derive(Clone, Copy)]
enum Primitive {
    String,
    Number,
    Boolean,
}

/// The nodes of the script the walk asks about.
#[derive(Default)]
struct Script {
    /// The `!`s, `&&`s, `||`s, `??`s and conditionals, each after those in it.
    operators: Vec<Node>,
    /// The templates TypeScript types `never`, as a substitution of theirs is.
    templates: Vec<Node>,
    /// The reads of each local, by its declaration.
    reads: FxHashMap<Node, Vec<Node>>,
    /// The reads and calls of a type with `true` or `false` alone.
    literals: Vec<Node>,
    /// The functions with a body and no type parameters, but methods.
    functions: Vec<Node>,
    /// The names a literal's member (`{ f }`) or an `export { f }` reads.
    named: FxHashSet<String>,
}

/// The work of [`Lowerer::note_ruled_out`].
struct Spread {
    script: Script,
    /// The expressions whose type was given or changed.
    pending: Vec<Node>,
    /// Those of them whose value goes to a place, once no operator changes it.
    placed: VecDeque<Node>,
    /// What each local may hold beside TypeScript's type of it.
    extra: FxHashMap<Node, TypeId>,
    /// Whether a value is stored in a place of a type with the other boolean
    /// alone.
    has_escaped: bool,
    /// The objects and functions stored in places of types without them.
    escaped: Option<TypeId>,
}

/// Where the value of an expression goes.
enum Place {
    /// Where it is taken by what it is: an operator that gives it on or reads
    /// it whatever its type, a condition, an assertion.
    Any,
    /// The slot of the local or the parameter declared here, of the lowering's
    /// type.
    Slot(Node),
    /// The result of this function, of the lowering's type.
    Result(Node),
    /// A parameter of this call that is of the type argument inferred for this
    /// type parameter, which the value is one more source of.
    Inferred(Node, TypeId),
    /// A place of this type.
    Of(TypeId),
    /// An operand, taken at its own type.
    Own,
}

impl Lowerer<'_, '_> {
    /// Finds the expressions that may have a value TypeScript rules out, and
    /// the types they are lowered at (see the module documentation).
    pub(super) fn note_ruled_out(&mut self) {
        let mut spread = Spread {
            script: self.script_nodes(),
            pending: Vec::new(),
            placed: VecDeque::new(),
            extra: FxHashMap::default(),
            has_escaped: false,
            escaped: None,
        };
        let operators = std::mem::take(&mut spread.script.operators);
        for &node in &operators {
            if node.kind(self.ast) == SyntaxKind::PrefixUnaryExpression
                && self.may_negate_otherwise(node)
            {
                let boolean = self.checker.boolean_type;
                self.give(node, boolean, &mut spread);
            }
        }
        for node in std::mem::take(&mut spread.script.templates) {
            let string = self.checker.string_type;
            self.give(node, string, &mut spread);
        }
        if !spread.pending.is_empty() {
            self.note_called(&mut spread.script);
        }
        self.spread(&mut spread);
        for node in operators {
            for operand in operands(self.ast, node) {
                self.see_operand(operand, &mut spread);
            }
            self.see_a_missing_value(node, &mut spread);
        }
        self.spread(&mut spread);
        for node in std::mem::take(&mut spread.script.literals) {
            // (A package's may have escaped there.)
            if spread.has_escaped || self.is_declared_outside(node) {
                self.see_as_boolean(node, &mut spread);
            }
            if let Some(escaped) = spread.escaped
                && self.ruled_out.views.contains(&node)
            {
                self.give(node, escaped, &mut spread);
            }
        }
        self.spread(&mut spread);
        self.settle_places();
        self.type_functions();
        // (Asked above of values at TypeScript's types.)
        self.narrowing.answers.clear();
        self.missing_facts.forget_values();
        self.missing_facts.held_values.clear();
        self.missing_facts.decided_casts.clear();
    }

    /// Whether the read or the call `node` is of a declaration outside the script.
    fn is_declared_outside(&mut self, node: Node) -> bool {
        let Some(facts) = self.recorded_facts(node) else {
            return false;
        };
        let called = facts
            .signature
            .map(|signature| self.checker.sig(signature).declaration);
        let read = facts
            .symbol
            .map(|symbol| self.checker.sym(symbol).value_declaration);
        [called, read]
            .into_iter()
            .flatten()
            .any(|declaration| declaration.is_some() && !self.is_script_declaration(declaration))
    }

    /// Decides, of each expression given a type, how what holds it takes it.
    fn settle_places(&mut self) {
        let mut given: Vec<(Node, TypeId)> = self
            .ruled_out
            .types
            .iter()
            .map(|(&node, &ty)| (node, ty))
            .collect();
        // (An answer may depend on one before: in the order of the source.)
        given.sort_unstable_by_key(|&(node, _)| node);
        for (node, wide) in given {
            self.checker.begin_query();
            let (value, holder) = self.holder(node);
            let place = match self.place_taking(value, holder) {
                Place::Any => {
                    // (An object beside another kind, joined to a string, is of
                    // a union the back end writes no module of. The back end finds
                    // what one is that it follows the value of, or that may be an
                    // object to TypeScript. Any other is tested.)
                    if is_plus(self.ast, holder)
                        && self.holds_an_object(wide)
                        && !self.keeps(node, Carried::Stale)
                    {
                        let own = self.typescript_type(node);
                        let is_read = operands(self.ast, node).is_empty();
                        let is_found = !(is_read && self.is_typed_one_boolean(node))
                            && (self.is_followed_to(node)
                                || own.is_some_and(|own| self.holds_an_object(own)));
                        if is_found {
                            self.leave_operators_at_their_types(node);
                        } else {
                            self.ruled_out.taken.insert(node);
                        }
                    }
                    continue;
                }
                Place::Slot(_) | Place::Result(_) | Place::Inferred(..) => continue,
                Place::Of(place) if self.checker.is_type_assignable_to(wide, place) => continue,
                Place::Of(place) => Some(place),
                Place::Own => None,
            };
            // (What the back end reads by the type of its place takes no other.)
            let is_thrown = holder.kind(self.ast) == SyntaxKind::ThrowStatement;
            let is_input = place.is_some_and(|place| self.is_library_input(value, holder, place));
            let is_optional = is_input
                && place.is_some_and(|place| self.checker.get_non_nullable_type(place) != place);
            let is_carried = !is_thrown && !is_optional;
            let carried = if place.is_some() {
                Carried::Never
            } else {
                Carried::Stale
            };
            if is_carried && self.keeps(node, carried) {
                continue;
            }
            let Some(place) = place else {
                if !self.stays_an_operand(node, wide) {
                    self.ruled_out.taken.insert(node);
                }
                continue;
            };
            let is_untested = !is_thrown
                && !is_optional
                && (self.differs_by_followed_objects(node, wide, place)
                    || !is_input && self.is_laid_out_for_any((value, wide), holder, place));
            if is_untested {
                self.ruled_out.untested.insert(node);
            } else if is_carried {
                self.keeps(node, Carried::Stale);
            }
        }
    }

    /// Leaves the expression `node` at TypeScript's type, with what its value
    /// comes through, where all that is not of its type is of reads the back end
    /// carries the value of, those `carried` names. Of an operator typed `never`, the
    /// operands that are not are tested by it.
    fn keeps(&mut self, node: Node, carried: Carried) -> bool {
        let Some(kept) = self.kept(node, carried) else {
            return false;
        };
        for node in kept {
            self.ruled_out.types.remove(&node);
            self.ruled_out.views.remove(&node);
        }
        true
    }

    /// What [`Self::keeps`] leaves at TypeScript's type for `node`, where it does.
    fn kept(&self, node: Node, carried: Carried) -> Option<Vec<Node>> {
        let ast = self.ast;
        let (mut kept, mut pending) = (Vec::new(), vec![node]);
        while let Some(node) = pending.pop() {
            if !self.ruled_out.types.contains_key(&node) {
                continue;
            }
            kept.push(node);
            match node.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression => pending.push(node.expression(ast)),
                SyntaxKind::BinaryExpression
                    if node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
                {
                    pending.push(node.right(ast));
                }
                _ => {
                    let is_never = self.is_typed_never(node);
                    let mut parts = operands(ast, node);
                    // (A call of a type argument inferred of the value takes no
                    // other.)
                    let is_inferred = self.ruled_out.signatures.contains_key(&node);
                    let is_carried =
                        is_never || carried == Carried::Stale && self.is_stale_boolean(node);
                    if is_inferred || parts.is_empty() && !is_carried {
                        return None;
                    }
                    parts.retain(|&part| !is_never || self.is_typed_never(part));
                    pending.extend(parts);
                }
            }
        }
        Some(kept)
    }

    /// Whether `node` is a read TypeScript narrows to `true` or to `false`, of a
    /// place it types with both.
    fn is_stale_boolean(&self, node: Node) -> bool {
        let boolean = self.checker.boolean_type;
        self.ruled_out.views.contains(&node)
            && self.is_typed_one_boolean(node)
            && self
                .recorded_facts(node)
                .and_then(|facts| facts.declared)
                .is_some_and(|declared| declared == boolean)
    }

    /// The nodes of the script the walk asks about, in order.
    fn script_nodes(&mut self) -> Script {
        let ast = self.ast;
        let mut script = Script::default();
        // (An explicit stack: a source nests as deep as the parser allows.)
        let mut stack: Vec<Node> = self.modules.roots().collect();
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            match node.kind(ast) {
                SyntaxKind::PrefixUnaryExpression => {
                    if node.operator(ast) == SyntaxKind::ExclamationToken {
                        script.operators.push(node);
                    }
                }
                SyntaxKind::BinaryExpression | SyntaxKind::ConditionalExpression => {
                    if !operands(ast, node).is_empty() {
                        script.operators.push(node);
                    }
                }
                SyntaxKind::TemplateExpression if self.is_typed_never(node) => {
                    script.templates.push(node);
                }
                SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ArrowFunction
                    if node.body(ast).is_some() && node.type_parameters(ast).is_empty() =>
                {
                    script.functions.push(node);
                }
                SyntaxKind::ShorthandPropertyAssignment => {
                    script.named.insert(node.name(ast).text(ast).to_string());
                }
                SyntaxKind::ExportSpecifier => {
                    let name = present(node.property_name(ast)).unwrap_or(node.name(ast));
                    script.named.insert(name.text(ast).to_string());
                }
                SyntaxKind::Identifier
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::AwaitExpression => self.note_read(node, &mut script),
                _ => {}
            }
        }
        script.operators.reverse();
        script.literals.reverse();
        script
    }

    /// Whether a call of the function `node` gives its result as it is.
    fn gives_its_result(&self, node: Node) -> bool {
        let ast = self.ast;
        node.type_parameters(ast).is_empty()
            && !crate::ast::has_syntactic_modifier(ast, node, ModifierFlags::ASYNC)
            && (node.kind(ast) == SyntaxKind::ArrowFunction || node.asterisk_token(ast).is_nil())
    }

    /// Notes the functions nothing takes but the calls of them: what each gives
    /// goes to those calls, and what they pass to its parameters.
    fn note_called(&mut self, script: &mut Script) {
        let ast = self.ast;
        for function in std::mem::take(&mut script.functions) {
            let Some(calls) = self.calls_of(function, script) else {
                continue;
            };
            let parameters = function.parameters(ast);
            let is_direct = function.kind(ast) == SyntaxKind::FunctionDeclaration;
            let calls = if is_direct { calls } else { Vec::new() };
            let is_spread = |argument: &Node| argument.kind(ast) == SyntaxKind::SpreadElement;
            let passed = calls.iter().flat_map(|&call| {
                let arguments = call.arguments(ast).iter();
                let own = arguments.take_while(|argument| !is_spread(argument));
                parameters.iter().zip(own)
            });
            let defaults = parameters.iter().filter_map(|parameter| {
                present(parameter.initializer(ast)).map(|default| (parameter, default))
            });
            let taken = passed
                .chain(defaults)
                .filter(|&(parameter, _)| is_parameter_by_name(ast, parameter))
                .map(|(parameter, value)| (value, parameter));
            self.ruled_out.parameters.extend(taken);
            self.ruled_out.called.insert(function, calls);
        }
    }

    /// The calls of `function`, where nothing else takes it: the one it is
    /// written in, or those by the one name it has.
    fn calls_of(&mut self, function: Node, script: &Script) -> Option<Vec<Node>> {
        let ast = self.ast;
        let states_a_test = present(function.type_(ast))
            .is_some_and(|result| result.kind(ast) == SyntaxKind::TypePredicate);
        if states_a_test {
            return None;
        }
        let (value, holder) = self.holder(function);
        let declaration = match holder.kind(ast) {
            _ if function.kind(ast) == SyntaxKind::FunctionDeclaration => {
                let own = ModifierFlags::EXPORT | ModifierFlags::AMBIENT;
                if crate::ast::has_syntactic_modifier(ast, function, own) {
                    return None;
                }
                function
            }
            SyntaxKind::CallExpression => {
                return is_call_of(ast, value, holder).then(|| vec![holder]);
            }
            SyntaxKind::VariableDeclaration
                if holder.initializer(ast) == value
                    && holder.type_(ast).is_nil()
                    && self.is_local(holder) =>
            {
                let symbol = self.checker.get_symbol_of_declaration(holder);
                if !self.checker.is_constant_variable(symbol) {
                    return None;
                }
                holder
            }
            _ => return None,
        };
        let name = present(declaration.name(ast))?;
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        if self.checker.sym(symbol).declarations.len() != 1 || script.named.contains(name.text(ast))
        {
            return None;
        }
        let reads = script.reads.get(&declaration)?;
        let call_of = |&read: &Node| {
            let (value, holder) = self.holder(read);
            is_call_of(ast, value, holder).then_some(holder)
        };
        reads.iter().map(call_of).collect()
    }

    /// Gives each function with a wider result or parameter its type with
    /// those, which its name has too.
    fn type_functions(&mut self) {
        let ast = self.ast;
        let mut functions: Vec<Node> = self.ruled_out.results.keys().copied().collect();
        functions.extend(self.ruled_out.called.keys());
        functions.sort_unstable();
        functions.dedup();
        for function in functions {
            let own = self.checker.get_signature_from_declaration(function);
            let mut parameters = self.checker.sig(own).parameters.to_vec();
            let mut is_wider = self.ruled_out.results.contains_key(&function);
            for parameter in &mut parameters {
                if let Some(slot) = self.ruled_out_slot(*parameter) {
                    is_wider = true;
                    *parameter = self.checker.create_symbol_with_type(*parameter, slot);
                }
            }
            if !is_wider {
                continue;
            }
            let result = self.result_type(function);
            let wider = self.checker.clone_signature(own);
            let signature = self.checker.sig_mut(wider);
            signature.parameters = parameters.into();
            signature.resolved_return_type = result;
            let ty = self.checker.get_or_create_type_from_signature(wider);
            self.ruled_out.functions.insert(function, ty);
            let (_, holder) = self.holder(function);
            if holder.kind(ast) == SyntaxKind::VariableDeclaration
                && self.ruled_out.called.contains_key(&function)
            {
                self.ruled_out.functions.insert(holder, ty);
            }
        }
    }

    /// The type of `function` with its wider result and parameters.
    pub(super) fn wider_function(&self, function: Node) -> Option<TypeId> {
        self.ruled_out.functions.get(&function).copied()
    }

    fn note_read(&mut self, node: Node, script: &mut Script) {
        // (TypeScript takes `v &&= w` for a definite assignment too.)
        if get_assignment_target_kind(self.ast, node) == AssignmentKind::DEFINITE {
            let (target, holder) = self.holder(node);
            if !is_logical_target(self.ast, target, holder) {
                return;
            }
        }
        let Some(facts) = self.expression_facts(node) else {
            return;
        };
        if node.kind(self.ast) == SyntaxKind::Identifier
            && let Some(symbol) = facts.symbol
        {
            let declaration = self.checker.sym(symbol).value_declaration;
            if declaration.is_some() && declaration.name(self.ast) != node {
                script.reads.entry(declaration).or_default().push(node);
            }
        }
        if self
            .other_boolean(facts.declared.unwrap_or(facts.ty))
            .is_some()
        {
            script.literals.push(node);
        }
    }

    /// The boolean literal a type with the other one alone leaves out.
    fn other_boolean(&mut self, ty: TypeId) -> Option<TypeId> {
        let holds =
            |lowerer: &mut Self, literal| lowerer.checker.is_type_assignable_to(literal, ty);
        if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::ANY_OR_UNKNOWN)
        {
            return None;
        }
        let (yes, no) = (self.checker.true_type, self.checker.false_type);
        match (holds(self, yes), holds(self, no)) {
            (true, false) => Some(no),
            (false, true) => Some(yes),
            _ => None,
        }
    }

    /// Whether the `!` `node`, which TypeScript types `true` or `false`, may be
    /// the other: its operand may be another value than its type's.
    fn may_negate_otherwise(&mut self, node: Node) -> bool {
        let operand = node.operand(self.ast);
        self.is_typed_one_boolean(node)
            && !self.names_a_constant(operand)
            && self.may_be_another(operand)
    }

    /// Sees `operand`, of an operator whose value it may be, as a boolean where
    /// it is a read typed `true` or `false` that may be the other, or as what
    /// its place holds, where that is more.
    fn see_operand(&mut self, operand: Node, spread: &mut Spread) {
        let mut operand = comma_result(self.ast, operand);
        while is_assertion(self.ast, operand) {
            operand = comma_result(self.ast, operand.expression(self.ast));
        }
        if self.ruled_out.types.contains_key(&operand) || !operands(self.ast, operand).is_empty() {
            return;
        }
        if self.is_typed_one_boolean(operand)
            && !self.is_told_by_a_test(operand)
            && self.is_unproven_boolean(operand)
        {
            let boolean = self.checker.boolean_type;
            let place = self
                .recorded_facts(operand)
                .and_then(|facts| facts.declared)
                .unwrap_or(boolean);
            let seen = self.checker.get_union_type(&[place, boolean]);
            self.ruled_out.views.insert(operand);
            self.give(operand, seen, spread);
        } else if self.is_typed_never(operand) {
            self.see_past_a_test(operand, spread);
        }
    }

    /// Gives the operator `node` what a missing value in it makes of it, where
    /// TypeScript leaves the right operand out: the `undefined` of that one past
    /// a `true` or a `false`, whose read the lowering follows through such an
    /// operator, and that one's type past a value that may be a missing one and that
    /// TypeScript rules out, or types `never` past a check of it (`v?.[0] ?? 6`).
    fn see_a_missing_value(&mut self, node: Node, spread: &mut Spread) {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression {
            return;
        }
        let token = logical_operator(node.operator_token(ast).kind(ast));
        let (left, right) = (node.left(ast), node.right(ast));
        if token == SyntaxKind::CommaToken
            || !self.is_never_reached(token, self.typescript_type(left))
        {
            return;
        }
        if self.is_typed_one_boolean(left) && self.may_come_of_no_value(right) {
            let missing = self.checker.undefined_type;
            self.give(node, missing, spread);
        }
        let is_ruled_out = self.is_typed_never(left) || self.ruled_out_type(left).is_some();
        if token != SyntaxKind::AmpersandAmpersandToken
            && is_ruled_out
            && self.may_come_of_no_value(left)
            && let Some(right) = self.lowered_at(right)
        {
            self.give(node, right, spread);
        }
    }

    /// Sees the read `operand`, `never` past a test of a place of `true` or
    /// `false` alone, as the other, which that test leaves.
    fn see_past_a_test(&mut self, operand: Node, spread: &mut Spread) {
        let place = self
            .recorded_facts(operand)
            .and_then(|facts| facts.declared);
        let Some(place) = place else {
            return;
        };
        let flags = self.checker.ty(place).flags;
        if !flags.intersects(TypeFlags::BOOLEAN_LITERAL) || !self.is_unproven_boolean(operand) {
            return;
        }
        let Some(other) = self.other_boolean(place) else {
            return;
        };
        let left = self.left_by_the_walk(operand, other);
        self.give(operand, left, spread);
    }

    /// Whether `node`, typed `true` or `false`, reads a variable of either that
    /// nothing assigns: a test it is past tells which.
    fn is_told_by_a_test(&mut self, node: Node) -> bool {
        let Some(facts) = self.recorded_facts(node) else {
            return false;
        };
        let boolean = self.checker.boolean_type;
        node.kind(self.ast) == SyntaxKind::Identifier
            && facts
                .symbol
                .is_some_and(|symbol| !self.checker.is_symbol_assigned(symbol))
            && facts
                .declared
                .is_some_and(|declared| self.checker.is_type_assignable_to(boolean, declared))
    }

    /// Sees the read `node`, of a place of a type with one boolean alone, as of
    /// any, where the flow walk leaves the other there.
    fn see_as_boolean(&mut self, node: Node, spread: &mut Spread) {
        let Some(facts) = self.recorded_facts(node) else {
            return;
        };
        let is_slot = facts.symbol.is_some_and(|symbol| {
            let declaration = self.checker.sym(symbol).value_declaration;
            self.ruled_out.slots.contains_key(&declaration)
        });
        if is_slot || facts.narrowed_inside || self.ruled_out.types.contains_key(&node) {
            return;
        }
        let place = facts.declared.unwrap_or(facts.ty);
        let Some(other) = self.other_boolean(place) else {
            return;
        };
        if !self.is_seen_by_type(node, place) {
            return;
        }
        let left = self.left_by_the_walk(node, other);
        if self.checker.ty(left).flags.intersects(TypeFlags::NEVER) {
            return;
        }
        let (value, holder) = self.holder(node);
        let seen = if matches!(self.place_taking(value, holder), Place::Slot(_)) {
            // (A local holds whatever the place does: no value too, and an
            // object that went to one.)
            let missing = [self.checker.null_type, self.checker.undefined_type];
            let mut held = vec![facts.ty, left];
            held.extend(missing.into_iter().chain(spread.escaped));
            let held = self.checker.get_union_type(&held);
            self.bounded(held, Some(facts.ty))
        } else {
            self.checker.get_union_type(&[facts.ty, left])
        };
        self.ruled_out.views.insert(node);
        self.give(node, seen, spread);
    }

    /// Whether every value of `place` is truthy, or every one falsy.
    fn is_decided(&mut self, place: TypeId) -> bool {
        !self.checker.has_type_facts(place, TypeFacts::FALSY)
            || !self.checker.has_type_facts(place, TypeFacts::TRUTHY)
    }

    /// Whether what holds the read `node`, of a place of the type `place`,
    /// decides by its type: an operator, a condition or a local, of one that is
    /// always truthy, or always falsy. A `true` or a `false` alone is seen as a
    /// boolean where an operator takes it ([`Self::see_operand`]).
    fn is_seen_by_type(&mut self, node: Node, place: TypeId) -> bool {
        let flags = self.checker.ty(place).flags;
        if !self.is_decided(place) || flags.intersects(TypeFlags::BOOLEAN_LITERAL) {
            return false;
        }
        let (value, holder) = self.holder(node);
        matches!(
            self.place_taking(value, holder),
            Place::Any | Place::Slot(_)
        )
    }

    /// TypeScript's own type of the expression `node`.
    pub(super) fn typescript_type(&self, node: Node) -> Option<TypeId> {
        self.recorded_facts(node).map(|facts| facts.ty)
    }

    /// Whether TypeScript types the expression `node` `never`.
    fn is_typed_never(&self, node: Node) -> bool {
        self.typescript_type(node)
            .is_some_and(|ty| self.checker.ty(ty).flags.intersects(TypeFlags::NEVER))
    }

    /// Whether TypeScript types the expression `node` `true` or `false` alone.
    pub(super) fn is_typed_one_boolean(&self, node: Node) -> bool {
        self.typescript_type(node).is_some_and(|ty| {
            let flags = self.checker.ty(ty).flags;
            flags.intersects(TypeFlags::BOOLEAN_LITERAL)
        })
    }

    /// The type of the expression `node` as it is lowered.
    pub(super) fn lowered_at(&self, node: Node) -> Option<TypeId> {
        let node = skip_parentheses(self.ast, node);
        let given = self.ruled_out.types.get(&node).copied();
        given.or_else(|| self.typescript_type(node))
    }

    /// `ty`, of a place or an expression that TypeScript types `own`, or an
    /// `unknown` where it has more than [`MOST_MEMBERS`] beside that one's.
    fn bounded(&self, ty: TypeId, own: Option<TypeId>) -> TypeId {
        let count = |ty| members(self.checker, ty).len();
        let known = own.map_or(0, count);
        if count(ty) > known.saturating_add(MOST_MEMBERS) {
            self.checker.unknown_type
        } else {
            ty
        }
    }

    /// Gives the expression `node` the type `ty` with what it has.
    fn give(&mut self, node: Node, ty: TypeId, spread: &mut Spread) {
        let Some(own) = self.lowered_at(node) else {
            return;
        };
        let ty = self.checker.get_union_type(&[own, ty]);
        if ty == own || self.checker.is_type_assignable_to(ty, own) {
            return;
        }
        let ty = self.bounded(ty, self.typescript_type(node));
        self.ruled_out.types.insert(node, ty);
        let mut around = node.parent(self.ast);
        while around.kind(self.ast) == SyntaxKind::ParenthesizedExpression {
            self.ruled_out.types.insert(around, ty);
            around = around.parent(self.ast);
        }
        spread.pending.push(node);
    }

    /// Goes on from each expression given a type to the one its value goes to.
    fn spread(&mut self, spread: &mut Spread) {
        loop {
            let (node, is_whole) = match spread.pending.pop() {
                Some(node) => (node, false),
                None => match spread.placed.pop_front() {
                    Some(node) => (node, true),
                    None => return,
                },
            };
            let Some(ty) = self.lowered_at(node) else {
                continue;
            };
            self.checker.begin_query();
            let (value, holder) = self.holder(node);
            let place = self.place_taking(value, holder);
            if !is_whole && !matches!(place, Place::Any) {
                spread.placed.push_back(node);
                continue;
            }
            match place {
                Place::Any => self.go_through(node, ty, holder, spread),
                Place::Slot(declaration) => {
                    self.store(node, ty, declaration, spread);
                    if holder.kind(self.ast) == SyntaxKind::BinaryExpression {
                        self.give(holder, ty, spread);
                    }
                }
                Place::Result(function) => {
                    let known = self.result_type(function);
                    let result = self.checker.get_union_type(&[known, ty]);
                    if result != known {
                        self.ruled_out.results.insert(function, result);
                        let calls = self.ruled_out.called.get(&function).cloned();
                        for call in calls.unwrap_or_default() {
                            self.give(call, result, spread);
                        }
                    }
                }
                Place::Inferred(call, parameter) => {
                    // (An object the back end follows, it follows through the call.)
                    let own = self.typescript_type(node);
                    if !own.is_some_and(|own| self.differs_by_followed_objects(node, ty, own)) {
                        self.infer(call, parameter, ty, spread);
                    }
                }
                Place::Of(place) => {
                    spread.has_escaped |= self.holds_the_other_boolean(ty, place);
                    self.note_escaped(node, ty, place, spread);
                    if is_assignment(self.ast, holder) {
                        self.give(holder, ty, spread);
                    }
                }
                Place::Own => {
                    let own = self.typescript_type(node);
                    spread.has_escaped |=
                        own.is_some_and(|own| self.holds_the_other_boolean(ty, own));
                    if is_plus(self.ast, holder) {
                        self.add(holder, spread);
                    }
                }
            }
        }
    }

    /// Gives the `+` or the `+=` `node`, an operand of which may be another kind of
    /// value than TypeScript's, what it may be, whichever TypeScript says: a text
    /// where an operand is one or an object, a sum where neither is.
    fn add(&mut self, node: Node, spread: &mut Spread) {
        let (number, string) = (self.checker.number_type, self.checker.string_type);
        // (An operator on a `bigint` tests its operands: `is_used_by_kind`.)
        let bigint = self.checker.bigint_type;
        let own = self.typescript_type(node);
        if own.is_some_and(|own| self.checker.is_type_assignable_to(own, bigint)) {
            return;
        }
        let operands = [node.left(self.ast), node.right(self.ast)];
        let (mut is_text, mut is_sum) = (false, true);
        for operand in operands {
            let Some(ty) = self.lowered_at(operand) else {
                return;
            };
            let texts: Vec<bool> = members(self.checker, ty)
                .into_iter()
                .map(|member| {
                    self.holds_an_object(member)
                        || self.checker.is_type_assignable_to(member, string)
                })
                .collect();
            is_text |= texts.contains(&true);
            is_sum &= texts.contains(&false);
        }
        let sum = match (is_text, is_sum) {
            (true, false) => string,
            (false, _) => number,
            (true, true) => self.checker.get_union_type(&[number, string]),
        };
        self.give(node, sum, spread);
        if node.operator_token(self.ast).kind(self.ast) == SyntaxKind::PlusEqualsToken
            && let Place::Slot(declaration) = self.target_place(node)
        {
            self.store(node, sum, declaration, spread);
        }
    }

    /// Notes the objects and functions of `ty`, the type of the expression `node`,
    /// that `place` does not hold: any read of the script may find one.
    fn note_escaped(&mut self, node: Node, ty: TypeId, place: TypeId, spread: &mut Spread) {
        let mut objects = self.members_beside(ty, &[place]);
        objects.retain(|&member| self.holds_an_object(member));
        if !objects.is_empty() {
            self.write_outside(&mut objects, node, None);
            objects.extend(spread.escaped);
            let escaped = self.checker.get_union_type(&objects);
            spread.escaped = Some(self.bounded(escaped, None));
        }
    }

    /// Makes `types`, those of the value of the expression `node`, what they are
    /// written as at `place`, or anywhere in the script. A type parameter in scope of
    /// `node` and not there (a parameter that takes the value, or a variable, is of no
    /// `T` of the function that gives it) is the `unknown` it may be, and a class's
    /// `this` the class.
    fn write_outside(&mut self, types: &mut [TypeId], node: Node, place: Option<Node>) {
        // (The scopes are walked once, and where a type may name one alone.)
        if !types
            .iter()
            .any(|&ty| self.checker.could_contain_type_variables(ty))
        {
            return;
        }
        let mut left = self.checker.get_outer_type_parameters(node, true);
        if let Some(place) = place {
            let around = self.checker.get_outer_type_parameters(place, true);
            let around: FxHashSet<TypeId> = around.into_iter().collect();
            left.retain(|parameter| !around.contains(parameter));
        }
        if left.is_empty() {
            return;
        }
        let unknown = self.checker.unknown_type;
        let any_value = vec![unknown; left.len()];
        let of_any = self.checker.new_type_mapper(&left, &any_value);
        let written: Vec<TypeId> = left
            .iter()
            .map(|&parameter| {
                let class = self.class_of_this_type(parameter);
                class.map_or(unknown, |class| {
                    self.checker.instantiate_type(class, of_any)
                })
            })
            .collect();
        let mapper = self.checker.new_type_mapper(&left, &written);
        let left: FxHashSet<TypeId> = left.into_iter().collect();
        for ty in types {
            let Some(named) = names_of(self.checker, *ty, &left) else {
                continue;
            };
            if !named.is_certain {
                let outside = self.checker.instantiate_type(*ty, mapper);
                if self.checker.is_type_identical_to(*ty, outside) {
                    continue;
                }
            }
            *ty = if named.in_constraint {
                unknown
            } else {
                self.instantiated_outside(*ty, mapper)
            };
        }
    }

    /// `ty` with the type parameters out of scope as `mapper` writes them; an
    /// `unknown` where not every value of `ty` is of that (a function that takes a
    /// `T`), or where the checker's limit of an instantiation leaves an error in it.
    fn instantiated_outside(&mut self, ty: TypeId, mapper: MapperId) -> TypeId {
        let outside = self.checker.instantiate_type(ty, mapper);
        let is_whole = holds_part(self.checker, outside, |checker, part| {
            checker.is_error_type(part)
        }) == Some(false);
        if is_whole && self.checker.is_type_assignable_to(ty, outside) {
            outside
        } else {
            self.checker.unknown_type
        }
    }

    /// Whether a value of `ty` may be the boolean `place` leaves out.
    fn holds_the_other_boolean(&mut self, ty: TypeId, place: TypeId) -> bool {
        self.other_boolean(place)
            .is_some_and(|other| self.checker.is_type_assignable_to(other, ty))
    }

    /// Whether a value of `ty` is one of `place` but for being the boolean that
    /// leaves out.
    pub(super) fn is_of_the_other_boolean(&mut self, ty: TypeId, place: TypeId) -> bool {
        if self.checker.is_type_assignable_to(ty, place) {
            return false;
        }
        let Some(other) = self.other_boolean(place) else {
            return false;
        };
        let any = self.checker.get_union_type(&[place, other]);
        self.checker.is_type_assignable_to(ty, any)
    }

    /// Gives `holder`, which takes the value `node` of the type `ty` by what it
    /// is, its type with that one, where it gives the value on.
    fn go_through(&mut self, node: Node, ty: TypeId, holder: Node, spread: &mut Spread) {
        let ast = self.ast;
        match holder.kind(ast) {
            SyntaxKind::NonNullExpression => {
                let ty = self.checker.get_non_nullable_type(ty);
                self.give(holder, ty, spread);
            }
            SyntaxKind::SatisfiesExpression => self.give(holder, ty, spread),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                let is_constant = is_const_type_reference(ast, holder.type_(ast));
                let own = self.typescript_type(node);
                let target = self.typescript_type(holder);
                // (One to the type its operand has is no cast.)
                let passes = is_constant
                    || own.zip(target).is_some_and(|(own, target)| {
                        self.checker.is_type_assignable_to(own, target)
                            && self.checker.is_type_assignable_to(target, own)
                    })
                    || target.is_some_and(|target| self.is_of_the_other_boolean(ty, target));
                if passes {
                    self.give(holder, ty, spread);
                }
            }
            SyntaxKind::ConditionalExpression
                if skip_parentheses(ast, holder.condition(ast)) != node =>
            {
                self.give(holder, ty, spread);
            }
            SyntaxKind::PrefixUnaryExpression => {
                if self.is_typed_one_boolean(holder) {
                    let boolean = self.checker.boolean_type;
                    self.give(holder, boolean, spread);
                }
            }
            SyntaxKind::BinaryExpression => {
                let token = logical_operator(holder.operator_token(ast).kind(ast));
                let (left, right) = (holder.left(ast), holder.right(ast));
                if token == SyntaxKind::CommaToken {
                    if skip_parentheses(ast, right) == node {
                        self.give(holder, ty, spread);
                    }
                } else if let (Some(left), Some(right)) =
                    (self.lowered_at(left), self.lowered_at(right))
                    && let Some(mut ty) = operator_type(self.checker, token, left, right)
                {
                    // (TypeScript's type of it tells of no missing value.)
                    if self.is_never_reached(token, self.typescript_type(holder.left(ast)))
                        && self.may_come_of_no_value(holder.right(ast))
                    {
                        let missing = self.checker.undefined_type;
                        ty = self.checker.get_union_type(&[ty, missing]);
                    }
                    self.give(holder, ty, spread);
                }
            }
            _ => {}
        }
    }

    /// Whether the right operand of the operator `node` gives it no value to
    /// TypeScript, by its type of the left one.
    fn is_unreached_right(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression {
            return false;
        }
        let token = logical_operator(node.operator_token(ast).kind(ast));
        self.is_never_reached(token, self.typescript_type(node.left(ast)))
    }

    /// Whether a left operand of the type `left` never makes the logical operator
    /// `token` give its right one.
    fn is_never_reached(&mut self, token: SyntaxKind, left: Option<TypeId>) -> bool {
        let reaching = match token {
            SyntaxKind::AmpersandAmpersandToken => TypeFacts::TRUTHY,
            SyntaxKind::BarBarToken => TypeFacts::FALSY,
            _ => TypeFacts::EQ_UNDEFINED_OR_NULL,
        };
        left.is_some_and(|left| !self.checker.has_type_facts(left, reaching))
    }

    /// Stores the value `node` of the type `ty` in the local `declaration`:
    /// what TypeScript's type of the value leaves out is the slot's, and each
    /// read's where the flow walk leaves it.
    fn store(&mut self, node: Node, ty: TypeId, declaration: Node, spread: &mut Spread) {
        let Some(own) = self.typescript_type(node) else {
            return;
        };
        let mut kinds = members(self.checker, ty);
        kinds.retain(|&member| !self.checker.is_type_assignable_to(member, own));
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let declared = self.checker.get_type_of_symbol(symbol);
        // (As an assignment narrows a variable of a union: to the members of it.)
        if self.checker.ty(declared).flags.intersects(TypeFlags::UNION) {
            for member in &mut kinds {
                if self.checker.is_type_assignable_to(*member, declared) {
                    *member = self.checker.get_assignment_reduced_type(declared, *member);
                }
            }
        }
        self.write_outside(&mut kinds, node, Some(declaration));
        let known = spread.extra.get(&declaration).copied();
        if self.is_called_parameter(declaration) {
            if !self.is_followed_to(node) {
                self.ruled_out.followed.remove(&declaration);
            } else if known.is_none() {
                self.ruled_out.followed.insert(declaration);
            }
        }
        kinds.extend(known);
        let extra = self.checker.get_union_type(&kinds);
        let extra = self.bounded(extra, None);
        if known == Some(extra) {
            return;
        }
        spread.extra.insert(declaration, extra);
        // (An unannotated `let v;` holds any value.)
        if declared != self.checker.auto_type {
            let widened = self.checker.get_widened_literal_type(extra);
            let is_constant = self.checker.is_constant_variable(symbol);
            let held = if is_constant { extra } else { widened };
            let slot = self.checker.get_union_type(&[declared, held]);
            self.ruled_out.slots.insert(declaration, slot);
        }
        for read in spread
            .script
            .reads
            .get(&declaration)
            .cloned()
            .unwrap_or_default()
        {
            let left: Vec<TypeId> = members(self.checker, extra)
                .into_iter()
                .map(|member| self.left_by_the_walk(read, member))
                .collect();
            let left = self.checker.get_union_type(&left);
            self.give(read, left, spread);
        }
    }

    /// [`left_by_the_walk`], of a read with its recorded symbol.
    fn left_by_the_walk(&mut self, node: Node, member: TypeId) -> TypeId {
        let symbol = self.recorded_facts(node).and_then(|facts| facts.symbol);
        left_by_the_walk(self.checker, self.ast, (node, symbol), node, member)
    }

    /// Whether `declaration` declares a local, or a variable of the script, by
    /// name, whose slot the lowering may give a type of its own.
    fn is_local(&self, declaration: Node) -> bool {
        let ast = self.ast;
        declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
            && declaration.parent(ast).kind(ast) == SyntaxKind::VariableDeclarationList
            && !matches!(
                declaration.parent(ast).parent(ast).kind(ast),
                SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
            )
            && !crate::ast::get_combined_modifier_flags(ast, declaration)
                .intersects(ModifierFlags::EXPORT)
    }

    /// Whether `declaration` is a parameter by name of a function that is
    /// called alone.
    fn is_called_parameter(&self, declaration: Node) -> bool {
        let ast = self.ast;
        declaration.is_some()
            && is_parameter_by_name(ast, declaration)
            && self.ruled_out.called.contains_key(&declaration.parent(ast))
    }

    /// The expression `node` with the parentheses around it, and what holds it.
    pub(super) fn holder(&self, node: Node) -> (Node, Node) {
        let (mut value, mut holder) = (node, node.parent(self.ast));
        while holder.kind(self.ast) == SyntaxKind::ParenthesizedExpression {
            (value, holder) = (holder, holder.parent(self.ast));
        }
        (value, holder)
    }

    /// Where the value of the expression `value` goes, which `holder` holds: into
    /// the slot of a local or a parameter or the result of a function, which take
    /// the wider type, but where the back end carries it there.
    fn place_taking(&mut self, value: Node, holder: Node) -> Place {
        let place = self.place_holding(value, holder);
        let own = match place {
            // (A slot of no stated type is of what is stored in it.)
            Place::Slot(declaration) if !declaration.type_(self.ast).is_nil() => {
                let symbol = self.checker.get_symbol_of_declaration(declaration);
                self.checker.get_type_of_symbol(symbol)
            }
            Place::Result(function) => {
                let signature = self.checker.get_signature_from_declaration(function);
                self.checker.get_return_type_of_signature(signature)
            }
            _ => return place,
        };
        if self.is_carried_to(value, own) {
            Place::Of(own)
        } else {
            place
        }
    }

    /// Whether all of `value` that is not of its type is what TypeScript types
    /// `never`, which goes to a place of the type `place` as one, of every type, and
    /// the back end carries what it is; but for the boolean `place` leaves out, as
    /// which the place is read.
    fn is_carried_to(&mut self, value: Node, place: TypeId) -> bool {
        self.kept(value, Carried::Stale).is_some()
            && self.lowered_at(value).is_some_and(|wide| {
                !self.checker.is_type_assignable_to(wide, place)
                    && !self.holds_the_other_boolean(wide, place)
            })
    }

    /// The place `holder` puts the value of the expression `value` in, whatever
    /// the back end carries there.
    fn place_holding(&mut self, value: Node, holder: Node) -> Place {
        let ast = self.ast;
        if let Some(&parameter) = self.ruled_out.parameters.get(&value) {
            return Place::Slot(parameter);
        }
        match holder.kind(ast) {
            SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::ConditionalExpression
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::VoidExpression
            | SyntaxKind::ExpressionStatement
            | SyntaxKind::IfStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::ForStatement
            | SyntaxKind::SwitchStatement
            | SyntaxKind::CaseClause
            | SyntaxKind::TemplateSpan => Place::Any,
            SyntaxKind::PrefixUnaryExpression => {
                if holder.operator(ast) == SyntaxKind::ExclamationToken {
                    Place::Any
                } else {
                    Place::Own
                }
            }
            SyntaxKind::BinaryExpression => self.operand_place(value, holder),
            SyntaxKind::SpreadAssignment | SyntaxKind::SpreadElement => Place::Own,
            SyntaxKind::VariableDeclaration if self.is_local(holder) => Place::Slot(holder),
            SyntaxKind::ArrowFunction | SyntaxKind::ReturnStatement => {
                let Some(function) = self.function_of_result(holder) else {
                    return Place::Own;
                };
                let signature = self.checker.get_signature_from_declaration(function);
                let result = self.checker.get_return_type_of_signature(signature);
                // (An object the back end follows, it follows through a call of
                // a function whose result is stated.)
                if function.kind(ast) == SyntaxKind::FunctionDeclaration
                    && self.ruled_out.called.contains_key(&function)
                    && self.gives_its_result(function)
                    && (function.type_(ast).is_nil()
                        || !self.lowered_at(value).is_some_and(|wide| {
                            self.differs_by_followed_objects(value, wide, result)
                        }))
                {
                    return Place::Result(function);
                }
                self.place_at(result)
            }
            _ => {
                if holder.kind(ast) == SyntaxKind::CallExpression
                    && let Some(parameter) = self.inferred_parameter(value, holder)
                {
                    return Place::Inferred(holder, parameter);
                }
                let place = self
                    .checker
                    .get_contextual_type_exported(value, ContextFlags::SKIP_BINDING_PATTERNS);
                if place.is_nil() {
                    self.member_place(value, holder)
                } else {
                    self.place_at(place)
                }
            }
        }
    }

    /// The type parameter that is the type of the parameter `argument` of `call`
    /// goes to, where the call states no type arguments, and no parameter nor
    /// the result is of a type that holds one, but is one: what is inferred of the
    /// argument changes the type of no other, nor of a member.
    fn inferred_parameter(&mut self, argument: Node, call: Node) -> Option<TypeId> {
        let ast = self.ast;
        let signature = self.recorded_facts(call)?.signature?;
        let target = self.checker.sig(signature).target;
        if target.is_nil() || !call.type_arguments(ast).is_empty() {
            return None;
        }
        let parameters = self.checker.sig(target).parameters.clone();
        let own = self.checker.sig(target).type_parameters.clone();
        let is_rest = self.checker.has_effective_rest_parameter(target);
        let index = call.arguments(ast).iter().position(|own| own == argument)?;
        let is_one = |argument: Node| argument.kind(ast) != SyntaxKind::SpreadElement;
        if is_rest || !call.arguments(ast).iter().take(index).all(is_one) {
            return None;
        }
        let mut types = Vec::with_capacity(parameters.len());
        for &parameter in parameters.iter() {
            let ty = self.checker.get_type_of_symbol(parameter);
            if !own.contains(&ty) && self.checker.could_contain_type_variables(ty) {
                return None;
            }
            types.push(ty);
        }
        let parameter = types.get(index).copied()?;
        let is_free = own.contains(&parameter)
            && self
                .checker
                .get_constraint_of_type_parameter(parameter)
                .is_nil();
        is_free.then_some(parameter)
    }

    /// Infers the type argument of `call` for its type parameter `parameter` of a
    /// value of the type `ty` too.
    fn infer(&mut self, call: Node, parameter: TypeId, ty: TypeId, spread: &mut Spread) {
        let Some(signature) = self.resolved_signature(call) else {
            return;
        };
        let target = self.checker.sig(signature).target;
        let Some(own) = self.checker.resolved_type_arguments(signature) else {
            return;
        };
        let mut arguments = own.to_vec();
        let parameters = self.checker.sig(target).type_parameters.clone();
        for (argument, &own) in arguments.iter_mut().zip(parameters.iter()) {
            if own == parameter && !self.checker.is_type_assignable_to(ty, *argument) {
                *argument = self.checker.get_union_type(&[*argument, ty]);
            }
        }
        if arguments.as_slice() == own.as_ref() {
            return;
        }
        let wider = self
            .checker
            .get_signature_instantiation(target, &arguments, &[], 0);
        self.ruled_out.signatures.insert(call, wider);
        // (An object that holds one stays of TypeScript's type: what it holds is
        // carried as it is.)
        let result = self.checker.get_return_type_of_signature(target);
        if !self.checker.ty(result).flags.intersects(TypeFlags::OBJECT) {
            let result = self.checker.get_return_type_of_signature(wider);
            // (The call gives that, no read of a place.)
            self.ruled_out.views.remove(&call);
            self.give(call, result, spread);
        }
    }

    /// Whether `holder` holds a member of an object or an array literal, or a
    /// parameter's default.
    fn is_member(&self, holder: Node) -> bool {
        matches!(
            holder.kind(self.ast),
            SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::Parameter
        )
    }

    /// Whether `holder` calls `value` or a method of it, or takes what it iterates
    /// over: JavaScript throws a `TypeError` for a value of another kind.
    fn is_run(&self, value: Node, holder: Node) -> bool {
        let ast = self.ast;
        match holder.kind(ast) {
            SyntaxKind::SpreadElement | SyntaxKind::ForOfStatement => true,
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::BindingElement => {
                holder.name(ast).kind(ast) == SyntaxKind::ArrayBindingPattern
            }
            SyntaxKind::BinaryExpression => {
                holder.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && holder.right(ast) == value
                    && skip_parentheses(ast, holder.left(ast)).kind(ast)
                        == SyntaxKind::ArrayLiteralExpression
            }
            SyntaxKind::NewExpression | SyntaxKind::CallExpression => {
                holder.expression(ast) == value
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let (member, around) = self.holder(holder);
                holder.expression(ast) == value && is_call_of(ast, member, around)
            }
            _ => false,
        }
    }

    /// Whether the back end takes `value` in `holder`, at a place of the type
    /// `place`, for a value of that type's own kind: what it runs
    /// ([`Self::is_run`]), a function or an iterable that the library's function
    /// takes, an operand of a `bigint`'s operator.
    fn is_used_by_kind(&mut self, value: Node, holder: Node, place: TypeId) -> bool {
        let is_operand = matches!(
            holder.kind(self.ast),
            SyntaxKind::BinaryExpression
                | SyntaxKind::PrefixUnaryExpression
                | SyntaxKind::PostfixUnaryExpression
        );
        let bigint = self.checker.bigint_type;
        self.is_run(value, holder)
            || is_operand
                && matches!(self.place_taking(value, holder), Place::Own)
                && self.checker.is_type_assignable_to(place, bigint)
            || !self.is_primitive(place)
                && self
                    .library_parameter(value, holder)
                    .is_some_and(|parameter| {
                        let flags = self.checker.ty(parameter).flags;
                        !flags.intersects(TypeFlags::TYPE_PARAMETER)
                    })
                && members(self.checker, place)
                    .into_iter()
                    .any(|member| !self.is_open_object(member))
    }

    /// Whether `value` is an argument of the library's function `holder` calls,
    /// or a member of a literal that is one, of the type `place` of one kind of
    /// primitive that the function states: the back end reads it as that. One of
    /// a type argument (`words.includes(value)`) is read for what it is.
    fn is_library_input(&mut self, value: Node, holder: Node, place: TypeId) -> bool {
        self.is_primitive(place)
            && self
                .library_parameter(value, holder)
                .is_some_and(|parameter| {
                    if !self.checker.could_contain_type_variables(parameter) {
                        return true;
                    }
                    // (`flat`'s depth is a type parameter bounded by `number`.)
                    let bound = self.checker.get_base_constraint_of_type(parameter);
                    !bound.is_nil()
                        && !self.checker.could_contain_type_variables(bound)
                        && self.is_primitive(bound)
                })
    }

    /// Whether the library's function that `holder` calls with `value` throws a
    /// `TypeError` at any value but a string, where every other one converts it.
    fn takes_strings_only(&mut self, value: Node, holder: Node) -> bool {
        let ast = self.ast;
        let (_, call) = self.outside_literals(value, holder);
        let Some(signature) = self.resolved_signature(call) else {
            return false;
        };
        let method = self.checker.sig(signature).declaration;
        if method.is_nil() || method.kind(ast) != SyntaxKind::MethodSignature {
            return false;
        }
        let name = method.name(ast);
        if name.is_nil() || name.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let interface = method.parent(ast);
        let is_of = |name: &str| {
            interface.kind(ast) == SyntaxKind::InterfaceDeclaration
                && interface.name(ast).text(ast) == name
        };
        match name.text(ast) {
            "escape" => is_of("RegExpConstructor"),
            "fromBase64" | "fromHex" => is_of("Uint8ArrayConstructor"),
            _ => false,
        }
    }

    /// The type that the library's function `holder` calls states of the parameter
    /// that takes `value`, or the literal it is a member of.
    fn library_parameter(&mut self, value: Node, holder: Node) -> Option<TypeId> {
        let ast = self.ast;
        let (argument, call) = self.outside_literals(value, holder);
        if !matches!(
            call.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        ) {
            return None;
        }
        if argument != value {
            let flags = ContextFlags::SKIP_BINDING_PATTERNS;
            let stated = self.checker.get_contextual_type_exported(value, flags);
            if stated.is_nil() {
                return None;
            }
        }
        let signature = self.resolved_signature(call)?;
        let (declaration, target) = {
            let signature = self.checker.sig(signature);
            (signature.declaration, signature.target)
        };
        if declaration.is_nil() || self.is_script_declaration(declaration) {
            return None;
        }
        let stated = if target.is_nil() { signature } else { target };
        let index = call.arguments(ast).iter().position(|own| own == argument)?;
        // (The last one is a rest parameter's, of an array of the type argument.)
        let parameters = &self.checker.sig(stated).parameters;
        let parameter = *parameters.get(index).or(parameters.last())?;
        Some(self.checker.get_type_of_symbol(parameter))
    }

    /// `value` and what holds it, or the literal it is a member of and what holds
    /// that.
    fn outside_literals(&self, value: Node, holder: Node) -> (Node, Node) {
        let (mut value, mut holder) = (value, holder);
        while matches!(
            holder.kind(self.ast),
            SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::ShorthandPropertyAssignment
        ) {
            (value, holder) = self.holder(holder);
        }
        (value, holder)
    }

    /// Whether the values of `ty` but a missing one are of one kind of primitive
    /// (all strings, all numbers), which the back end takes an argument for.
    fn is_primitive(&mut self, ty: TypeId) -> bool {
        let ty = self.checker.get_non_nullable_type(ty);
        [
            self.checker.string_type,
            self.checker.number_type,
            self.checker.boolean_type,
            self.checker.bigint_type,
        ]
        .into_iter()
        .any(|primitive| self.checker.is_type_assignable_to(ty, primitive))
    }

    /// Leaves the expression `node`, with the parentheses around it, at
    /// TypeScript's type.
    fn leave_at_its_type(&mut self, node: Node) {
        self.ruled_out.types.remove(&node);
        let mut around = node.parent(self.ast);
        while around.kind(self.ast) == SyntaxKind::ParenthesizedExpression {
            self.ruled_out.types.remove(&around);
            around = around.parent(self.ast);
        }
    }

    /// Leaves the expression `node` at TypeScript's type, and each operator that
    /// gives it an object. (One of booleans alone, or that the one around it tests,
    /// keeps the wider type: its truth is told by that.)
    fn leave_operators_at_their_types(&mut self, node: Node) {
        self.leave_at_its_type(node);
        let mut pending = operands(self.ast, node);
        while let Some(node) = pending.pop() {
            let node = skip_parentheses(self.ast, node);
            let parts = operands(self.ast, node);
            let (value, holder) = self.holder(node);
            let is_tested = holder.kind(self.ast) == SyntaxKind::BinaryExpression
                && holder.left(self.ast) == value;
            let gives_an_object = self
                .lowered_at(node)
                .is_some_and(|wide| self.holds_an_object(wide));
            if !parts.is_empty() && gives_an_object && !is_tested {
                self.leave_at_its_type(node);
                pending.extend(parts);
            }
        }
    }

    /// Whether the operand `node` of the type `wide`, a local or an operator, is
    /// left at TypeScript's type, untested, as the back end finds what it is:
    /// where all it may be beside is an object, or it is an object to TypeScript,
    /// whose members are read, which any value but a missing one has. (One called,
    /// by itself or by a member, or iterated is tested: JavaScript throws a
    /// `TypeError` for another. So is one of a class's instance that is there, whose
    /// fields the back end reads of that class alone, I-1677.)
    fn stays_an_operand(&mut self, node: Node, wide: TypeId) -> bool {
        let ast = self.ast;
        let Some(own) = self.typescript_type(node) else {
            return false;
        };
        let is_name = node.kind(ast) == SyntaxKind::Identifier;
        let (value, holder) = self.holder(node);
        if self.is_run(value, holder) || !is_name && operands(ast, node).is_empty() {
            return false;
        }
        let present = self.checker.get_non_nullable_type(own);
        let missing = TypeFacts::EQ_UNDEFINED_OR_NULL;
        let present_types = members(self.checker, present);
        // (The missing value of a read is followed to its use, which a test of it
        // here would stop at.)
        let is_of_a_class = present_types.iter().any(|&member| self.is_instance(member))
            && !self.may_come_of_no_value(node);
        let is_object = !is_of_a_class
            && present_types
                .into_iter()
                .all(|member| self.is_open_object(member))
            && (own != present
                || self.is_unreached_right(node)
                || !self.checker.has_type_facts(wide, missing));
        let stays = is_object || self.differs_by_followed_objects(node, wide, own);
        if stays {
            self.leave_at_its_type(node);
        }
        stays
    }

    /// Whether each value of `wide`, the type of `node`, that is not one of `place`
    /// is an object or a function, but for the boolean `place` leaves out, and the
    /// back end finds what it is of any place, as it follows a read that may find
    /// no value to it.
    fn differs_by_followed_objects(&mut self, node: Node, wide: TypeId, place: TypeId) -> bool {
        let mut taken = vec![place];
        let others = self.members_beside(wide, &taken);
        taken.extend(self.other_boolean(place));
        let objects = self.members_beside(wide, &taken);
        (others.is_empty() || !objects.is_empty())
            && self.are_objects(&objects)
            && self.is_followed_to(node)
    }

    /// The members of `wide` that are of none of the types `taken`.
    fn members_beside(&mut self, wide: TypeId, taken: &[TypeId]) -> Vec<TypeId> {
        let mut members = members(self.checker, wide);
        members.retain(|&member| {
            !taken
                .iter()
                .any(|&ty| self.checker.is_type_assignable_to(member, ty))
        });
        members
    }

    /// Whether the value of the expression `node` may come of a read that finds
    /// none, which the back end follows it from: also into the parameter of a
    /// function called by its name, where each argument's does.
    fn is_followed_to(&mut self, node: Node) -> bool {
        let mut pending = vec![node];
        while let Some(node) = pending.pop() {
            let node = skip_parentheses(self.ast, node);
            let declaration = self
                .recorded_facts(node)
                .filter(|_| node.kind(self.ast) == SyntaxKind::Identifier)
                .and_then(|facts| facts.symbol)
                .map(|symbol| self.checker.sym(symbol).value_declaration);
            if declaration.is_some_and(|declaration| self.ruled_out.followed.contains(&declaration))
            {
                return true;
            }
            pending.extend(operands(self.ast, node));
        }
        self.may_come_of_no_value(node)
    }

    /// Whether the place of the type `place` that `value`, of the type `wide`, goes
    /// to in `holder` holds any value, which the back end then finds what it is
    /// where it is used: any place but one it lays out by its type, or that one for
    /// objects it finds the members of by name, of a value that is truthy as they
    /// are. (A function written where a string or a number goes is tested: the
    /// library's methods of those run on its text.)
    fn is_laid_out_for_any(
        &mut self,
        (value, wide): (Node, TypeId),
        holder: Node,
        place: TypeId,
    ) -> bool {
        let others = self.members_beside(wide, &[place]);
        let place = self.checker.get_non_nullable_type(place);
        if !self.is_laid_out_by_type(value, holder) {
            let boolean = self.checker.boolean_type;
            return !self.is_primitive(place)
                || self.checker.is_type_assignable_to(place, boolean)
                || !others.iter().any(|&ty| self.is_function(ty))
                || !self.gives_a_function(value);
        }
        members(self.checker, place)
            .into_iter()
            .all(|member| self.is_open_object(member))
            && others
                .iter()
                .all(|&other| !self.checker.has_type_facts(other, TypeFacts::FALSY))
    }

    /// Whether the end of a function whose end TypeScript finds is not reached
    /// follows the `switch` `statement`, which has a clause for each value it knows
    /// of and no `default`: past them there is nothing to go on with.
    pub(super) fn ends_without_a_result(&mut self, statement: Node) -> bool {
        let ast = self.ast;
        let clauses = statement.case_block(ast).clauses(ast).nodes(ast);
        clauses
            .iter()
            .all(|clause| clause.kind(ast) == SyntaxKind::CaseClause)
            && self.checker.is_exhaustive_switch_statement(statement)
            && function_ended_by(self.ast, statement)
                .is_some_and(|function| !self.checker.function_has_implicit_return(function))
    }

    /// Whether the discriminant `node` of a `switch` may match none of the clauses
    /// of all the values TypeScript knows of, and go on past them.
    pub(super) fn may_match_no_clause(&self, node: Node) -> bool {
        let node = skip_parentheses(self.ast, node);
        self.ruled_out.types.contains_key(&node) && !self.ruled_out.taken.contains(&node)
    }

    /// Whether an operand `node` may give is a function to TypeScript.
    fn gives_a_function(&mut self, node: Node) -> bool {
        let mut pending = vec![node];
        while let Some(node) = pending.pop() {
            let node = skip_parentheses(self.ast, node);
            let parts = operands(self.ast, node);
            let own = self.typescript_type(node);
            if parts.is_empty() && own.is_some_and(|own| self.is_function(own)) {
                return true;
            }
            pending.extend(parts);
        }
        false
    }

    /// Whether `ty` is of functions.
    fn is_function(&mut self, ty: TypeId) -> bool {
        self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT)
            && !self
                .checker
                .get_signatures_of_type_exported(ty, SignatureKind::CALL)
                .is_empty()
    }

    /// Whether `ty` is of objects of the program's own types, whose members the back
    /// end finds by name: no array, no function, no object of the library's.
    fn is_open_object(&mut self, ty: TypeId) -> bool {
        let symbol = self.checker.ty(ty).symbol;
        self.are_objects(&[ty])
            && !self.is_function(ty)
            && !self.checker.is_array_type_exported(ty)
            && !self.checker.is_tuple_type_exported(ty)
            && symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .declarations
                .iter()
                .all(|&declaration| self.is_script_declaration(declaration))
    }

    /// Whether `ty` is of a class's instances, whose fields the back end finds by
    /// their class.
    fn is_instance(&self, ty: TypeId) -> bool {
        let symbol = self.checker.ty(ty).symbol;
        symbol.is_some()
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS)
    }

    /// Whether every type of `types` is an object's or a function's, that no
    /// primitive is of (as one is of `{}`).
    fn are_objects(&mut self, types: &[TypeId]) -> bool {
        let objects = TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE;
        let primitives = [
            self.checker.string_type,
            self.checker.number_type,
            self.checker.boolean_type,
            self.checker.bigint_type,
        ];
        types.iter().all(|&ty| {
            self.checker.ty(ty).flags.intersects(objects)
                && !primitives
                    .iter()
                    .any(|&primitive| self.checker.is_type_assignable_to(primitive, ty))
        })
    }

    /// Whether the back end lays the place `holder` puts a value in out by its
    /// type: a parameter or the result of a function or a static method it calls
    /// by its name, the result of a method of one kind of value, a parameter that
    /// takes its default, a static field or a variable of a module, a call's type
    /// argument.
    fn is_laid_out_by_type(&mut self, value: Node, holder: Node) -> bool {
        let ast = self.ast;
        if holder.kind(ast) == SyntaxKind::Parameter {
            return true;
        }
        let (_, around) = self.outside_literals(value, holder);
        if around != holder {
            return self.is_generic_call(around);
        }
        let is_called_by_name = |declaration: Node| {
            declaration.is_some()
                && (declaration.kind(ast) == SyntaxKind::FunctionDeclaration
                    || crate::ast::is_static(ast, declaration))
        };
        match holder.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                let signature = self.resolved_signature(holder);
                let is_by_name = signature.is_some_and(|signature| {
                    is_called_by_name(self.checker.sig(signature).declaration)
                        && !self.is_rest_argument(value, holder, signature)
                });
                is_by_name || self.is_generic_call(holder)
            }
            SyntaxKind::ReturnStatement => {
                self.function_of_result(holder).is_some_and(|function| {
                    is_called_by_name(function) || self.is_method_of_one_kind(function)
                })
            }
            SyntaxKind::PropertyDeclaration => crate::ast::is_static(ast, holder),
            SyntaxKind::VariableDeclaration => true,
            SyntaxKind::BinaryExpression => {
                let target = skip_parentheses(ast, holder.left(ast));
                let symbol = self.recorded_facts(target).and_then(|facts| facts.symbol);
                target.kind(ast) == SyntaxKind::Identifier
                    || symbol.is_some_and(|symbol| {
                        is_called_by_name(self.checker.sym(symbol).value_declaration)
                    })
            }
            _ => false,
        }
    }

    /// Whether `function` is a method of a class whose result the back end lays out
    /// by its type: one of strings, of numbers, of functions, of an array. (One of
    /// several kinds, or of objects whose members it finds by name, it asks.)
    fn is_method_of_one_kind(&mut self, function: Node) -> bool {
        if function.kind(self.ast) != SyntaxKind::MethodDeclaration
            || !crate::ast::is_class_like(self.ast, function.parent(self.ast))
        {
            return false;
        }
        let result = self.result_type(function);
        let present = self.checker.get_non_nullable_type(result);
        let boolean = self.checker.boolean_type;
        self.is_primitive(present) && !self.checker.is_type_assignable_to(present, boolean)
            || matches!(members(self.checker, present).as_slice(), &[one] if !self.is_open_object(one))
    }

    /// Whether the argument `value` of `call` goes to a rest parameter, an array.
    fn is_rest_argument(&mut self, value: Node, call: Node, signature: SignatureId) -> bool {
        let count = self.checker.sig(signature).parameters.len();
        let mut arguments = call.arguments(self.ast).iter();
        self.checker.has_effective_rest_parameter(signature)
            && arguments
                .position(|argument| argument == value)
                .is_some_and(|index| index.saturating_add(1) >= count)
    }

    /// Whether `node` is a call of a function with type parameters. (An object's
    /// constructor takes any value.)
    fn is_generic_call(&mut self, node: Node) -> bool {
        node.kind(self.ast) == SyntaxKind::CallExpression
            && self.resolved_signature(node).is_some_and(|signature| {
                let target = self.checker.sig(signature).target;
                target.is_some() && !self.checker.sig(target).type_parameters.is_empty()
            })
    }

    /// Whether a value of `ty` may be an object or a function.
    fn holds_an_object(&self, ty: TypeId) -> bool {
        let objects = TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE | TypeFlags::ANY_OR_UNKNOWN;
        members(self.checker, ty)
            .into_iter()
            .any(|member| self.checker.ty(member).flags.intersects(objects))
    }

    /// The place of `value` in `holder`, where nothing states its type: of a
    /// member of a literal, or of a `yield`, the value's own, widened as
    /// TypeScript widens it there.
    fn member_place(&mut self, value: Node, holder: Node) -> Place {
        let is_member =
            self.is_member(holder) || holder.kind(self.ast) == SyntaxKind::YieldExpression;
        match self.typescript_type(value) {
            // (An operator TypeScript types `never` makes a member of what it
            // gives.)
            Some(own)
                if is_member
                    && holder.kind(self.ast) != SyntaxKind::Parameter
                    && self.checker.ty(own).flags.intersects(TypeFlags::NEVER)
                    && is_value_operator(self.ast, comma_result(self.ast, value)) =>
            {
                Place::Any
            }
            Some(own) if is_member => {
                let is_constant = self.checker.is_const_context(value);
                Place::Of(if is_constant {
                    own
                } else {
                    self.checker.get_widened_literal_type(own)
                })
            }
            _ => Place::Own,
        }
    }

    /// A place of the type `ty`, which may take any value.
    fn place_at(&self, ty: TypeId) -> Place {
        let any = TypeFlags::ANY_OR_UNKNOWN | TypeFlags::VOID;
        if self.checker.ty(ty).flags.intersects(any) {
            Place::Any
        } else {
            Place::Of(ty)
        }
    }

    /// The function whose body `holder` is, or ends with it, of one with a
    /// result.
    fn function_of_result(&self, holder: Node) -> Option<Node> {
        let ast = self.ast;
        let function = if holder.kind(ast) == SyntaxKind::ArrowFunction {
            holder
        } else {
            crate::ast::get_containing_function(ast, holder)
        };
        (function.is_some() && function.kind(ast) != SyntaxKind::Constructor).then_some(function)
    }

    /// The type the result of `function` is lowered at.
    pub(super) fn result_type(&mut self, function: Node) -> TypeId {
        if let Some(&wide) = self.ruled_out.results.get(&function) {
            return wide;
        }
        let signature = self.checker.get_signature_from_declaration(function);
        self.checker.get_return_type_of_signature(signature)
    }

    /// The place of the operand `value` of the binary operator `holder`.
    fn operand_place(&mut self, value: Node, holder: Node) -> Place {
        let ast = self.ast;
        match holder.operator_token(ast).kind(ast) {
            SyntaxKind::AmpersandAmpersandToken
            | SyntaxKind::BarBarToken
            | SyntaxKind::QuestionQuestionToken
            | SyntaxKind::CommaToken
            | SyntaxKind::EqualsEqualsToken
            | SyntaxKind::EqualsEqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken
            | SyntaxKind::ExclamationEqualsEqualsToken => Place::Any,
            SyntaxKind::InstanceOfKeyword if holder.left(ast) == value => Place::Any,
            _ if is_logical_target(ast, value, holder) => Place::Any,
            SyntaxKind::PlusToken | SyntaxKind::PlusEqualsToken
                if self.is_joined(value, holder) =>
            {
                Place::Any
            }
            SyntaxKind::EqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken
                if holder.right(ast) == value =>
            {
                self.target_place(holder)
            }
            _ => Place::Own,
        }
    }

    /// The place the assignment `node` writes.
    fn target_place(&mut self, node: Node) -> Place {
        let target = skip_parentheses(self.ast, node.left(self.ast));
        let facts = self.recorded_facts(target);
        let declaration = facts
            .filter(|_| target.kind(self.ast) == SyntaxKind::Identifier)
            .and_then(|facts| facts.symbol)
            .map(|symbol| self.checker.sym(symbol).value_declaration);
        match (declaration, facts) {
            (Some(declaration), _)
                if self.is_local(declaration) || self.is_called_parameter(declaration) =>
            {
                Place::Slot(declaration)
            }
            (_, Some(facts)) => self.place_at(facts.declared.unwrap_or(facts.ty)),
            _ => Place::Own,
        }
    }

    /// The expression `node` as its place takes it, of the narrower type `place`
    /// ([`Self::narrower_place`]): cast to that, tested, a boolean as any.
    pub(super) fn lower_at_its_place(&mut self, node: Node, place: TypeId) -> Step<(ExprId, Type)> {
        let inner = skip_parentheses(self.ast, node);
        let is_taken = self.ruled_out.taken.remove(&inner);
        let lowered = self.reach(|lowerer| lowerer.lower_expression_noted(node));
        if is_taken {
            self.ruled_out.taken.insert(inner);
        }
        let (lowered, reached) = lowered?;
        match self.input_taking(inner, place) {
            Input::Any => {
                self.sink(node, reached, 2)?;
                return Ok((self.value_of_any_type(node, lowered.0)?, Type::Never));
            }
            Input::Receiver => {
                self.sink(node, reached, 4)?;
                self.enter(node)?;
                let value = self.value_of_any_type(node, lowered.0);
                self.leave();
                let target = self.lower_type_at(place, node)?;
                let seen = self.held_at(node, value?, (&target, &target))?;
                return Ok((seen, target));
            }
            Input::Converted(primitive) => {
                return self.converted_input(node, (lowered.0, reached), (place, primitive));
            }
            Input::Tested => {}
        }
        let target = self.lower_type_at(place, node)?;
        self.sink(node, reached, 1)?;
        let value = self.tested_as_type(node, lowered, target)?;
        let ty = self.expression_type(value)?;
        Ok((value, ty))
    }

    /// The value `lowered` of the expression `node`, a level above it, tested to be of the type
    /// `target`, which its own is not.
    pub(super) fn tested_as_type(
        &mut self,
        node: Node,
        lowered: (ExprId, Type),
        target: Type,
    ) -> Step<ExprId> {
        let tested = super::stale_reads::tested_as(&target);
        let value = lowered.0;
        let (cast, _) = self.cast_to(node, lowered, target, Some(tested))?;
        if cast != value {
            // (A missing value is not of its type either: it comes through, as
            // through the operator that gives it.)
            self.externals.wider_values.insert(value);
            self.missing_facts.wider_values.insert(value);
        }
        Ok(cast)
    }

    /// How the place of the type `place` takes the value of the expression `node`
    /// that is not of it.
    fn input_taking(&mut self, node: Node, place: TypeId) -> Input {
        let ast = self.ast;
        let (value, holder) = self.holder(node);
        let is_key = holder.kind(ast) == SyntaxKind::ElementAccessExpression
            && holder.argument_expression(ast) == value;
        if is_key || holder.kind(ast) == SyntaxKind::ThrowStatement {
            return Input::Tested;
        }
        if self.is_used_by_kind(value, holder, place) {
            return Input::Tested;
        }
        if matches!(
            holder.kind(ast),
            SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression
        ) {
            // (`x.n += 1` fails in JavaScript at a boolean's member; a read of a
            // member that may be absent would throw its own error first.)
            let updates = get_assignment_target_kind(ast, holder) == AssignmentKind::COMPOUND;
            return if updates && self.read_may_miss(holder) {
                Input::Tested
            } else {
                Input::Receiver
            };
        }
        // (A name of any type: `true in xs` asks for the member "true".)
        if holder.kind(ast) == SyntaxKind::BinaryExpression
            && holder.operator_token(ast).kind(ast) == SyntaxKind::InKeyword
            && holder.left(ast) == value
        {
            return Input::Converted(Primitive::String);
        }
        if !self.is_library_input(value, holder, place) {
            return Input::Any;
        }
        if self.takes_strings_only(value, holder) {
            return Input::Tested;
        }
        let present = self.checker.get_non_nullable_type(place);
        let primitives = [
            (self.checker.string_type, Primitive::String),
            (self.checker.number_type, Primitive::Number),
            (self.checker.boolean_type, Primitive::Boolean),
        ];
        // (No other value converts to a bigint without an error.)
        primitives
            .into_iter()
            .find(|&(primitive, _)| self.checker.is_type_assignable_to(present, primitive))
            .map_or(Input::Tested, |(_, primitive)| Input::Converted(primitive))
    }

    /// The value `value` of the expression `node`, `reached` levels deep, converted
    /// to `primitive` as JavaScript's own function converts its
    /// argument: but for the `undefined` that a place of the type `place` takes as
    /// no argument.
    fn converted_input(
        &mut self,
        node: Node,
        (value, reached): (ExprId, u32),
        (place, primitive): (TypeId, Primitive),
    ) -> Step<(ExprId, Type)> {
        let missing = self.checker.undefined_type;
        let takes_none = self.checker.is_type_assignable_to(missing, place);
        let levels = match primitive {
            Primitive::String | Primitive::Number if !takes_none => 1,
            _ => 2,
        };
        self.sink(node, reached, levels)?;
        if !takes_none {
            return self.convert_to_primitive(node, value, primitive);
        }
        // (So is a missing value one.)
        self.missing_facts.taken.insert(value);
        let span = self.span(node)?;
        let name = self.temporary(ANY_TEMPORARY, span);
        let held = Temporary {
            name: name.clone(),
            ty: Type::Never,
        };
        self.enter(node)?;
        let built = self.input_or_none(node, (name, value), (&held, primitive));
        self.leave();
        let (stmt, result, ty) = built?;
        let sequence = TypedExprKind::Sequence {
            stmts: vec![stmt],
            result,
        };
        Ok((self.push_expr(sequence, span, ty.clone())?, ty))
    }

    /// The declaration of the temporary `name` that holds the value `value` of the
    /// expression `node`, and what [`Self::converted_input`] gives of it, `held`,
    /// with its type.
    fn input_or_none(
        &mut self,
        node: Node,
        (name, value): (Ident, ExprId),
        (held, primitive): (&Temporary, Primitive),
    ) -> Step<(StmtId, ExprId, Type)> {
        let span = self.span(node)?;
        let stmt = self.push_stmt(
            TypedStmtKind::Const {
                name,
                ty: Type::Unknown,
                value,
                doc: None,
            },
            span,
        )?;
        self.enter(node)?;
        let parts = self
            .equals_absent(
                node,
                span,
                (TypedExprKind::Undefined, Type::Undefined),
                &mut |lowerer| lowerer.read_temporary(span, held),
            )
            .and_then(|cond| {
                let then_ = self.push_expr(TypedExprKind::Undefined, span, Type::Undefined)?;
                self.enter(node)?;
                let read = self.read_temporary(span, held);
                self.leave();
                let (else_, ty) = self.convert_to_primitive(node, read?, primitive)?;
                Ok((cond, then_, else_, ty))
            });
        self.leave();
        let (cond, then_, else_, ty) = parts?;
        let ty = Type::union(vec![ty, Type::Undefined]);
        let result = TypedExprKind::Ternary { cond, then_, else_ };
        Ok((stmt, self.push_expr(result, span, ty.clone())?, ty))
    }

    /// `value`, of the expression `node`, converted to `primitive` a level above
    /// it, or two for a boolean.
    fn convert_to_primitive(
        &mut self,
        node: Node,
        value: ExprId,
        primitive: Primitive,
    ) -> Step<(ExprId, Type)> {
        let span = self.span(node)?;
        let unary = |op, operand| TypedExprKind::Unary { op, operand };
        match primitive {
            Primitive::String => Ok((self.convert_to_string(node, value)?, Type::String)),
            Primitive::Number => {
                let number = self.push_expr(unary(UnOp::Pos, value), span, Type::Number)?;
                Ok((number, Type::Number))
            }
            Primitive::Boolean => {
                let falsy = self.push_expr(unary(UnOp::Not, value), span, Type::Boolean)?;
                let truth = self.push_expr(unary(UnOp::Not, falsy), span, Type::Boolean)?;
                Ok((truth, Type::Boolean))
            }
        }
    }

    /// Whether the value of the expression `node` goes to its place as a value of
    /// any type ([`Self::value_of_any_type`]).
    pub(super) fn is_of_any_type(&mut self, node: Node) -> bool {
        let inner = skip_parentheses(self.ast, node);
        self.narrower_place(inner)
            .is_some_and(|place| matches!(self.input_taking(inner, place), Input::Any))
    }

    /// The value `value` of the expression `node`, two levels above it, as the
    /// `never` it is to TypeScript, which rules it out: held in a temporary
    /// that holds any value, and read at `never`. A `never` is of every type, so
    /// each place takes what the value is, as it takes a read that TypeScript
    /// types so.
    pub(super) fn value_of_any_type(&mut self, node: Node, value: ExprId) -> Step<ExprId> {
        self.held_at(node, value, (&Type::Unknown, &Type::Never))
    }

    /// The value `value` of the expression `node`, two levels above it, held in a
    /// temporary of the type `slot` and read at `read`.
    fn held_at(&mut self, node: Node, value: ExprId, (slot, read): (&Type, &Type)) -> Step<ExprId> {
        let span = self.span(node)?;
        self.enter(node)?;
        let held = self.held_in_any(value, (span, span), (slot, read));
        self.leave();
        let (_, held) = held?;
        self.push_expr(held, span, read.clone())
    }

    /// The value `value` at `span`, held in a temporary of the type `slot` and read at `read`,
    /// unpushed, with the declaration of the temporary, its name at `named`, and the read of it.
    pub(super) fn held_in_any(
        &mut self,
        value: ExprId,
        (span, named): (Span, Span),
        (slot, read): (&Type, &Type),
    ) -> Step<((StmtId, ExprId), TypedExprKind)> {
        let name = self.temporary(ANY_TEMPORARY, named);
        let stmt = self.push_stmt(
            TypedStmtKind::Const {
                name: name.clone(),
                ty: slot.clone(),
                value,
                doc: None,
            },
            span,
        )?;
        let ty = read.clone();
        let result = self.read_temporary(span, &Temporary { name, ty })?;
        let stmts = vec![stmt];
        Ok(((stmt, result), TypedExprKind::Sequence { stmts, result }))
    }

    /// The type of the place the value of the expression `node` goes to, where
    /// a value TypeScript rules out leaves that of the expression wider.
    pub(super) fn narrower_place(&mut self, node: Node) -> Option<TypeId> {
        let node = skip_parentheses(self.ast, node);
        let wide = self.ruled_out.types.get(&node).copied()?;
        if self.ruled_out.untested.contains(&node) {
            return None;
        }
        let (value, holder) = self.holder(node);
        let place = match self.place_taking(value, holder) {
            Place::Any if self.ruled_out.taken.contains(&node) => self.typescript_type(node)?,
            Place::Any | Place::Slot(_) | Place::Result(_) | Place::Inferred(..) => return None,
            Place::Of(place) => place,
            Place::Own => self.typescript_type(node)?,
        };
        self.checker.begin_query();
        (!self.checker.is_type_assignable_to(wide, place)).then_some(place)
    }

    /// Whether the read `node` is seen at a wider type than that of its place
    /// ([`RuledOut::views`]).
    pub(super) fn is_viewed(&self, node: Node) -> bool {
        self.ruled_out.views.contains(&node)
    }

    /// The read `node`, one of [`RuledOut::views`], seen at its wider type.
    pub(super) fn lower_viewed(&mut self, node: Node) -> Step<(ExprId, Type)> {
        self.enter(node)?;
        let around = self.ruled_out.viewing.replace(node);
        let lowered = self.lower_expression_kind(node);
        self.ruled_out.viewing = around;
        self.leave();
        let lowered = lowered?;
        let seen = self.recorded_type(node)?;
        self.cast_to(node, lowered, seen, None)
    }

    /// `value` of the expression `node` cast to `target`, tested as `check`.
    fn cast_to(
        &mut self,
        node: Node,
        (value, ty): (ExprId, Type),
        target: Type,
        check: Option<Type>,
    ) -> Step<(ExprId, Type)> {
        if ty == target || ty == Type::Error {
            return Ok((value, ty));
        }
        let span = self.span(node)?;
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value,
                check: check.map(Box::new),
                target_ty: target.clone(),
            },
            span,
            target.clone(),
        )?;
        self.externals.casts.insert(cast);
        Ok((cast, target))
    }

    /// Makes TypeScript's facts `facts` of the expression `node` those it is
    /// lowered by.
    pub(super) fn set_ruled_out(&self, node: Node, facts: &mut ExpressionFacts) {
        if let Some(&signature) = self.ruled_out.signatures.get(&node) {
            facts.signature = Some(signature);
        }
        let slot = facts.symbol.and_then(|symbol| self.ruled_out_slot(symbol));
        if slot.is_some() {
            facts.declared = slot;
        }
        if node.kind(self.ast) == SyntaxKind::Identifier
            && let Some(symbol) = facts.symbol
            && let Some(&function) = self
                .ruled_out
                .functions
                .get(&self.checker.sym(symbol).value_declaration)
        {
            (facts.ty, facts.declared) = (function, facts.declared.and(Some(function)));
        }
        let Some(&wide) = self.ruled_out.types.get(&node) else {
            return;
        };
        if self.ruled_out.taken.contains(&node) {
            return;
        }
        if self.ruled_out.viewing == Some(node) {
            facts.ty = facts.declared.unwrap_or(facts.ty);
        } else {
            facts.ty = wide;
        }
    }

    /// The type of the expression `node`, where it may have a value TypeScript
    /// rules out.
    pub(super) fn ruled_out_type(&self, node: Node) -> Option<TypeId> {
        let node = skip_parentheses(self.ast, node);
        self.ruled_out.types.get(&node).copied()
    }

    /// The type of the slot of the local `symbol`, where it holds a value
    /// TypeScript rules out.
    fn ruled_out_slot(&self, symbol: SymbolId) -> Option<TypeId> {
        let declaration = self.checker.sym(symbol).value_declaration;
        let slot = self.ruled_out.slots.get(&declaration);
        slot.or_else(|| self.ruled_out.functions.get(&declaration))
            .copied()
    }

    /// Whether the operand `value` of the `+` `holder` is joined to a string,
    /// whatever it is: the other one is a string.
    fn is_joined(&mut self, value: Node, holder: Node) -> bool {
        let (left, right) = (holder.left(self.ast), holder.right(self.ast));
        let other = if left == value { right } else { left };
        let string = self.checker.string_type;
        self.lowered_at(other).is_some_and(|ty| {
            !self.checker.ty(ty).flags.intersects(TypeFlags::NEVER)
                && self.checker.is_type_assignable_to(ty, string)
        })
    }

    /// Whether TypeScript types the expression `node` `never`, by a read of a
    /// local that may hold a value it rules out.
    pub(super) fn is_ruled_out_never(&self, node: Node) -> bool {
        let mut pending = vec![skip_parentheses(self.ast, node)];
        while let Some(node) = pending.pop() {
            let Some(facts) = self.recorded_facts(node) else {
                continue;
            };
            if !self.checker.ty(facts.ty).flags.intersects(TypeFlags::NEVER) {
                continue;
            }
            let slot = facts.symbol.and_then(|symbol| self.ruled_out_slot(symbol));
            if slot.is_some() {
                return true;
            }
            let parts = operands(self.ast, node).into_iter();
            pending.extend(parts.map(|part| skip_parentheses(self.ast, part)));
        }
        false
    }

    /// Whether the slot of the variable `symbol` holds a value TypeScript rules
    /// out.
    pub(super) fn has_wider_slot(&self, symbol: SymbolId) -> bool {
        self.ruled_out_slot(symbol).is_some()
    }

    /// The type the slot of the variable `symbol` is lowered at.
    pub(super) fn slot_type(&mut self, symbol: SymbolId) -> TypeId {
        match self.ruled_out_slot(symbol) {
            Some(slot) => slot,
            None => {
                let ty = self.checker.get_type_of_symbol(symbol);
                if self.is_rest_parameter(symbol) {
                    self.rest_base(ty)
                } else {
                    ty
                }
            }
        }
    }

    /// Whether the variable `symbol` is a rest parameter.
    fn is_rest_parameter(&self, symbol: SymbolId) -> bool {
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some()
            && declaration.kind(self.ast) == SyntaxKind::Parameter
            && declaration.dot_dot_dot_token(self.ast).is_some()
    }
}

/// How a type names one of some type parameters.
#[derive(Clone, Copy, Default)]
struct Named {
    /// Whether a part of it is one. Else it may name one: it has a type operator the
    /// checker has not evaluated, whose operands are not walked, or more parts than
    /// are walked.
    is_certain: bool,
    /// Whether the constraint of a generic function in it does, or may: the function
    /// goes to no type of another constraint.
    in_constraint: bool,
}

/// How `ty` names one of `parameters`, if it may. Its parts are [`held_parts`]' and
/// those that its signatures alone name ([`types_of_signatures`]), without those that
/// hold no type variable: a union of literals is not walked.
fn names_of(
    checker: &mut Checker<'_>,
    ty: TypeId,
    parameters: &FxHashSet<TypeId>,
) -> Option<Named> {
    let mut named: Option<Named> = None;
    let mut seen: FxHashSet<(TypeId, bool)> = FxHashSet::default();
    let mut pending = vec![(ty, false)];
    let mut walk = HeldWalk {
        pending: Vec::new(),
        reached: 0,
    };
    while let Some((ty, in_constraint)) = pending.pop() {
        if !checker.could_contain_type_variables(ty) || !seen.insert((ty, in_constraint)) {
            continue;
        }
        let flags = checker.ty(ty).flags;
        let is_certain = parameters.contains(&ty);
        let is_operator = flags.intersects(TypeFlags::INSTANTIABLE)
            && !flags.intersects(TypeFlags::TYPE_PARAMETER)
            || checker.is_generic_mapped_type(ty);
        if is_certain || is_operator {
            let named = named.get_or_insert_default();
            named.is_certain |= is_certain;
            named.in_constraint |= in_constraint;
        } else if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            let members = checker.ty(ty).types().iter();
            pending.extend(members.map(|&member| (member, in_constraint)));
        } else {
            if held_parts(checker, ty, &mut walk).is_none() {
                named.get_or_insert_default().in_constraint = true;
                break;
            }
            let held = std::mem::take(&mut walk.pending);
            pending.extend(held.into_iter().map(|part| (part, in_constraint)));
            if checker
                .ty(ty)
                .object_flags
                .intersects(ObjectFlags::ANONYMOUS)
            {
                for (part, is_own) in types_of_signatures(checker, ty) {
                    pending.push((part, in_constraint || is_own));
                }
            }
        }
    }
    named
}

/// The types that the signatures of the object type `ty` name beside their parameters
/// and returns, each with whether it is the constraint of a type parameter: what a
/// type predicate tells (`x is T`), and the constraint and the default of a type
/// parameter (`<U extends T = T>`).
pub(super) fn types_of_signatures(checker: &mut Checker<'_>, ty: TypeId) -> Vec<(TypeId, bool)> {
    let mut types = Vec::new();
    for kind in [SignatureKind::CALL, SignatureKind::CONSTRUCT] {
        for &signature in checker.get_signatures_of_type(ty, kind).iter() {
            let predicate = checker.get_type_predicate_of_signature_exported(signature);
            if !predicate.is_nil() {
                types.push((checker.pred(predicate).type_(), false));
            }
            for parameter in checker.sig(signature).type_parameters.clone() {
                let constraint = checker.get_constraint_of_type_parameter_exported(parameter);
                let default = checker.get_default_from_type_parameter_exported(parameter);
                types.extend([(constraint, true), (default, false)]);
            }
        }
    }
    types.retain(|(ty, _)| !ty.is_nil());
    types
}

/// The members of the union `ty`, or `ty` itself.
fn members(checker: &Checker<'_>, ty: TypeId) -> Vec<TypeId> {
    let mut members = parts(checker, ty);
    if members.is_empty() {
        members.push(ty);
    }
    members
}

/// The reads whose value the back end carries at TypeScript's type of them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Carried {
    /// What TypeScript types `never`, which is of every type: a place takes any
    /// read as one.
    Never,
    /// That, and a stale read of a boolean.
    Stale,
}

/// The function whose end follows the statement `node`, where nothing else of it
/// that runs does.
fn function_ended_by(ast: &Ast, node: Node) -> Option<Node> {
    let mut node = node;
    loop {
        let holder = node.parent(ast);
        let is_last = match holder.kind(ast) {
            SyntaxKind::Block | SyntaxKind::CaseClause | SyntaxKind::DefaultClause => {
                let mut run = holder.statements(ast).iter().filter(|&statement| {
                    !matches!(
                        statement.kind(ast),
                        SyntaxKind::EmptyStatement
                            | SyntaxKind::DebuggerStatement
                            | SyntaxKind::EnumDeclaration
                            | SyntaxKind::FunctionDeclaration
                            | SyntaxKind::InterfaceDeclaration
                            | SyntaxKind::TypeAliasDeclaration
                    )
                });
                run.next_back() == Some(node)
            }
            SyntaxKind::CaseBlock => holder.clauses(ast).nodes(ast).last() == Some(node),
            SyntaxKind::IfStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::LabeledStatement
            | SyntaxKind::SwitchStatement
            | SyntaxKind::TryStatement
            | SyntaxKind::CatchClause => true,
            _ => {
                let is_body = node.kind(ast) == SyntaxKind::Block
                    && holder.is_some()
                    && crate::ast::is_function_like(ast, holder);
                return is_body.then_some(holder);
            }
        };
        if !is_last {
            return None;
        }
        node = holder;
    }
}

/// Whether the expression `node` is `x!`, `x as T`, `<T>x` or `x satisfies T`.
fn is_assertion(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::SatisfiesExpression
    )
}

/// Whether `holder` is a call of the value `value`.
fn is_call_of(ast: &Ast, value: Node, holder: Node) -> bool {
    holder.kind(ast) == SyntaxKind::CallExpression && holder.expression(ast) == value
}

/// Whether `declaration` is a parameter that takes one argument by a name.
fn is_parameter_by_name(ast: &Ast, declaration: Node) -> bool {
    declaration.kind(ast) == SyntaxKind::Parameter
        && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
        && declaration.dot_dot_dot_token(ast).is_nil()
        && !crate::ast::is_this_parameter(ast, declaration)
}

/// The operator the assignment operator `token` computes its value by, of
/// `&&=`, `||=` and `??=`; any other `token` itself.
fn logical_operator(token: SyntaxKind) -> SyntaxKind {
    match token {
        SyntaxKind::AmpersandAmpersandEqualsToken => SyntaxKind::AmpersandAmpersandToken,
        SyntaxKind::BarBarEqualsToken => SyntaxKind::BarBarToken,
        SyntaxKind::QuestionQuestionEqualsToken => SyntaxKind::QuestionQuestionToken,
        _ => token,
    }
}

/// Whether `value` is the target of the `&&=`, `||=` or `??=` `holder`, which
/// reads it.
fn is_logical_target(ast: &Ast, value: Node, holder: Node) -> bool {
    holder.kind(ast) == SyntaxKind::BinaryExpression && holder.left(ast) == value && {
        let token = holder.operator_token(ast).kind(ast);
        logical_operator(token) != token
    }
}

/// Whether `node` is an assignment by `=`, `&&=`, `||=` or `??=`.
fn is_assignment(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::BinaryExpression
        && matches!(
            node.operator_token(ast).kind(ast),
            SyntaxKind::EqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken
        )
}

/// Whether `node` is a `+` or a `+=`.
fn is_plus(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::BinaryExpression
        && matches!(
            node.operator_token(ast).kind(ast),
            SyntaxKind::PlusToken | SyntaxKind::PlusEqualsToken
        )
}

/// The operands the value of the `&&`, `||`, `??` or conditional `node` may be;
/// none of any other node.
fn operands(ast: &Ast, node: Node) -> Vec<Node> {
    match node.kind(ast) {
        SyntaxKind::ConditionalExpression => vec![node.when_true(ast), node.when_false(ast)],
        SyntaxKind::BinaryExpression
            if matches!(
                node.operator_token(ast).kind(ast),
                SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
            ) =>
        {
            vec![node.left(ast), node.right(ast)]
        }
        _ => Vec::new(),
    }
}
