//! What of its own assignments a call of a function leaves for a later one (PRF-463, I-4047;
//! D-2180): of `c.x = (o = []); o.push(1); c.x = (b = []);` a read of `c.x` where the function
//! starts again meets the second alone, as the first is over wherever the function ends.
//!
//! An assignment is left where the flow leads from it to an end of the function: a `return`, a
//! `throw` or the end of its body. A function may be called again before that too, or be left by an
//! error, in what it calls itself: an array that a place holds is taken to be there at each call
//! of more than a few methods of the library ([`STAYS_WITHIN`]), wherever the program may call a
//! function that no call is written of, and at the other expressions that JavaScript may leave by an
//! error ([`is_an_end`], [`Checker::may_be_unset`]).
//!
//! What it does not own: the walk of the flow ([`super::met_values`]), and which assignments there
//! are ([`super::assigned_members`]).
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

use super::met_values::Given;
use super::pattern_values::is_pattern;
use super::read_once::names_a_member;
use super::written_values::past_transparent;
use crate::prelude::*;

/// The library's types whose methods call nothing but what they are given, and give no error.
const STAYS_WITHIN: [&str; 7] = [
    "Array",
    "ReadonlyArray",
    "Map",
    "ReadonlyMap",
    "Set",
    "ReadonlySet",
    "Console",
];

/// The names of the members that the language, or the library, calls where no call is written.
const CALLED_UNSEEN: [&str; 5] = ["toString", "toLocaleString", "valueOf", "toJSON", "then"];

/// The method of an array that gives an error where its first argument is no position of it.
const AT_A_POSITION: &str = "with";

/// The member that gives an array as many elements.
const LENGTH: &str = "length";

/// Most functions that are asked where they are called from, for one variable.
const FUNCTIONS: usize = 32;

/// Which ends of a function are asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Ends {
    /// Those that the program writes.
    Written,
    /// Each place too where the function may be called again, or be left by an error.
    Any,
}

/// The nodes of the flow at the ends of a function; none where they are not told.
type FlowsAtEnds = Option<Rc<[FlowNodeId]>>;

impl Checker<'_> {
    /// Those of the places of `given`, which assign what the function `inside` reads, that a later
    /// call of it may meet, as `ends` has it.
    pub(super) fn left_at_the_ends(
        &mut self,
        inside: Node,
        given: &Given,
        ends: Ends,
    ) -> FxHashSet<Node> {
        let ast = self.ast;
        let all = || given.places.iter().copied().collect();
        let Some(flows) = self.ends_of_a_function(inside, ends) else {
            return all();
        };
        let Some(mut left) = self.walk_from_the_ends(inside, &flows, given) else {
            return all();
        };
        // (The flow at an end is the one before what is written there.)
        left.extend(given.places.iter().copied().filter(|&place| {
            let end = find_ancestor(ast, place, |around| {
                around == inside || is_an_end(ast, around, ends)
            });
            end.is_some() && end != inside
        }));
        left
    }

    /// See [`Checker::left_at_the_ends`], found once for each function.
    fn ends_of_a_function(&mut self, inside: Node, ends: Ends) -> FlowsAtEnds {
        let key = (inside, ends);
        if let Some(known) = self.strict_check.assigned_members.ends.get(&key) {
            return known.clone();
        }
        let found = self.find_ends_of_a_function(inside, ends).map(Rc::from);
        let known = &mut self.strict_check.assigned_members.ends;
        known.insert(key, found.clone());
        found
    }

    /// See [`Checker::ends_of_a_function`].
    fn find_ends_of_a_function(&mut self, inside: Node, ends: Ends) -> Option<Vec<FlowNodeId>> {
        let ast = self.ast;
        if !is_function_like(ast, inside) {
            return None;
        }
        let body = inside.body(ast);
        if body.is_nil() || body.kind(ast) != SyntaxKind::Block {
            return None;
        }
        let waits = get_function_flags(ast, inside)
            .intersects(FunctionFlags::ASYNC | FunctionFlags::GENERATOR);
        if ends == Ends::Any && (waits || self.member_targets().calls_unseen) {
            return None;
        }
        let mut flows = vec![inside.end_flow_node(ast)];
        let mut pending = vec![body];
        if ends == Ends::Any {
            pending.extend(inside.parameters(ast).iter());
        }
        let mut unset: FxHashMap<SymbolId, bool> = FxHashMap::default();
        while let Some(node) = pending.pop() {
            if self.out_of_work() {
                return None;
            }
            if is_class_like(ast, node) {
                return None;
            }
            let is_apart = is_function_like(ast, node)
                && get_immediately_invoked_function_expression(ast, node).is_nil();
            if is_apart {
                continue;
            }
            let is_one = is_an_end(ast, node, ends) && !self.stays_within(node)
                || ends == Ends::Any
                    && node.kind(ast) == SyntaxKind::Identifier
                    && self.may_be_unset(inside, node, &mut unset);
            if is_one {
                flows.push(flow_at(ast, node)?);
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        flows.retain(|flow| flow.is_some());
        Some(flows)
    }

    /// Whether the name `used`, in the function `inside`, may be read before its variable, of around
    /// that function, has a value, which is an error: `known` says it of those asked before.
    fn may_be_unset(
        &mut self,
        inside: Node,
        used: Node,
        known: &mut FxHashMap<SymbolId, bool>,
    ) -> bool {
        let ast = self.ast;
        // (`{ late }` reads the variable that it names.)
        let is_shorthand = used.parent(ast).kind(ast) == SyntaxKind::ShorthandPropertyAssignment;
        if !is_shorthand && (names_a_member(ast, used) || !is_expression_node(ast, used)) {
            return false;
        }
        let variable = self.get_resolved_symbol(used);
        if let Some(&known) = known.get(&variable) {
            return known;
        }
        let of_a_block = SymbolFlags::BLOCK_SCOPED_VARIABLE | SymbolFlags::CLASS;
        let declaration = self.sym(variable).value_declaration;
        let may_be = self.sym(variable).flags.intersects(of_a_block)
            && declaration.is_some()
            && find_ancestor(ast, declaration, |around| around == inside).is_nil()
            && get_source_file_of_node(ast, declaration) == get_source_file_of_node(ast, inside)
            && self.may_start_before(inside, declaration);
        known.insert(variable, may_be);
        may_be
    }

    /// Whether `function` may run before the declaration `declaration`, which is around it, has:
    /// where it is written before that, or it, or what it is in, is a function declaration that is
    /// named before that.
    fn may_start_before(&mut self, function: Node, declaration: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![function];
        let mut met: FxHashSet<Node> = FxHashSet::default();
        while let Some(at) = pending.pop() {
            if self.out_of_work() {
                return true;
            }
            // (The closest function declaration that is not around the variable too.)
            let started = find_ancestor(ast, at, |around| {
                around.kind(ast) == SyntaxKind::FunctionDeclaration
            });
            let is_within = started.is_some()
                && find_ancestor(ast, declaration, |around| around == started).is_nil();
            if !is_within {
                if at.pos(ast) < declaration.end(ast) {
                    return true;
                }
                continue;
            }
            if !met.insert(started) {
                continue;
            }
            let name = started.name(ast);
            if met.len() > FUNCTIONS || name.is_nil() {
                return true;
            }
            let uses =
                self.named_within(get_source_file_of_node(ast, started), &name.text_name(ast));
            pending.extend(uses.into_iter().filter(|&used| used != name));
        }
        false
    }

    /// Whether `node`, which may be an end, calls a method of [`STAYS_WITHIN`] that is given no
    /// function, loops over an array or spreads one, computes no `bigint`, or makes an array of a
    /// length that is written out.
    fn stays_within(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) == SyntaxKind::ForOfStatement {
            let over = self.type_of_value(node.expression(ast));
            return over.is_some()
                && self.is_array_like_type(over)
                && self.writes_no_length(node.initializer(ast));
        }
        if matches!(
            node.kind(ast),
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression
        ) {
            return self.writes_no_length(node.operand(ast));
        }
        if node.kind(ast) == SyntaxKind::SpreadElement {
            let spread = self.type_of_value(node.expression(ast));
            return spread.is_some() && self.is_array_like_type(spread);
        }
        if node.kind(ast) == SyntaxKind::BinaryExpression {
            let operator = node.operator_token(ast).kind(ast);
            if is_assignment_operator(operator) {
                let gives_a_length = operator == SyntaxKind::EqualsToken
                    && is_a_length(ast, past_transparent(ast, node.right(ast)))
                    && !is_pattern(ast, past_transparent(ast, node.left(ast)));
                if !gives_a_length && !self.writes_no_length(node.left(ast)) {
                    return false;
                }
                if operator == SyntaxKind::EqualsToken {
                    return true;
                }
            }
            let own = self.type_of_value(node);
            return own.is_some() && !self.ty(own).flags.intersects(TypeFlags::BIG_INT_LIKE);
        }
        if node.kind(ast) != SyntaxKind::CallExpression {
            return false;
        }
        let owner = self
            .method_of_the_library(node)
            .and_then(|method| self.names_of_a_librarys(method))
            .filter(|&(_, name)| name != AT_A_POSITION)
            .map(|(owner, _)| owner);
        if !owner.is_some_and(|owner| STAYS_WITHIN.contains(&owner)) {
            return false;
        }
        let arguments: Vec<Node> = node.arguments(ast).iter().collect();
        arguments.into_iter().all(|argument| {
            let ty = self.type_of_value(argument);
            ty.is_some()
                && self.union_members(ty).into_iter().all(|member| {
                    let called = self.get_signatures_of_type(member, SignatureKind::CALL);
                    called.is_empty()
                })
        })
    }
}

impl Checker<'_> {
    /// Whether the target `target` of an assignment, or each of a pattern's, is no `length` of an
    /// array: a key that is not written out is one where it is no number's.
    fn writes_no_length(&mut self, target: Node) -> bool {
        let ast = self.ast;
        lengths_written(ast, target).into_iter().all(|access| {
            if access.kind(ast) != SyntaxKind::ElementAccessExpression {
                return false;
            }
            let key = past_transparent(ast, access.argument_expression(ast));
            if is_string_literal_like(ast, key) {
                return false;
            }
            let (of, key) = (
                self.type_of_value(access.expression(ast)),
                self.type_of_value(key),
            );
            let is_a_number = key.is_some() && {
                let keys = self.union_members(key);
                (keys.into_iter()).all(|key| self.ty(key).flags.intersects(TypeFlags::NUMBER_LIKE))
            };
            is_a_number
                || of.is_some()
                    && (self.union_members(of).into_iter()).all(|member| {
                        let is_told = TypeFlags::OBJECT | TypeFlags::PRIMITIVE;
                        self.ty(member).flags.intersects(is_told)
                            && !self.is_array_like_type(member)
                    })
        })
    }
}

/// Whether `value` is a number that an array may be of the length of.
fn is_a_length(ast: &Ast, value: Node) -> bool {
    value.kind(ast) == SyntaxKind::NumericLiteral && value.text(ast).parse::<u32>().is_ok()
}

/// Whether the function around `node` may end there, or be called again, as `ends` has it.
fn is_an_end(ast: &Ast, node: Node, ends: Ends) -> bool {
    match node.kind(ast) {
        SyntaxKind::ReturnStatement | SyntaxKind::ThrowStatement => true,
        SyntaxKind::CallExpression
        | SyntaxKind::NewExpression
        | SyntaxKind::TaggedTemplateExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::SpreadElement
        | SyntaxKind::ForOfStatement => ends == Ends::Any,
        // (A cast may leave out `undefined`, as `!` does.)
        SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
            ends == Ends::Any && !is_const_assertion(ast, node)
        }
        // (An array of no such length.)
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
            ends == Ends::Any
                && matches!(
                    node.operator(ast),
                    SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
                )
                && !lengths_written(ast, node.operand(ast)).is_empty()
        }
        SyntaxKind::BinaryExpression => {
            ends == Ends::Any
                && match node.operator_token(ast).kind(ast) {
                    // (A `bigint` by zero, to a negative power, or too long.)
                    SyntaxKind::SlashToken
                    | SyntaxKind::SlashEqualsToken
                    | SyntaxKind::PercentToken
                    | SyntaxKind::PercentEqualsToken
                    | SyntaxKind::AsteriskAsteriskToken
                    | SyntaxKind::AsteriskAsteriskEqualsToken
                    | SyntaxKind::LessThanLessThanToken
                    | SyntaxKind::LessThanLessThanEqualsToken => true,
                    operator => {
                        is_assignment_operator(operator)
                            && !lengths_written(ast, node.left(ast)).is_empty()
                    }
                }
        }
        _ => false,
    }
}

/// What the target `target` of an assignment, or each of a pattern's, accesses that may be the
/// `length` of an array: by that name, or by a key that is not written out.
fn lengths_written(ast: &Ast, target: Node) -> Vec<Node> {
    let mut found = Vec::new();
    let mut pending = vec![target];
    while let Some(target) = pending.pop() {
        let target = past_transparent(ast, target);
        match target.kind(ast) {
            SyntaxKind::PropertyAccessExpression if target.name(ast).text(ast) == LENGTH => {
                found.push(target);
            }
            SyntaxKind::ElementAccessExpression => {
                let key = past_transparent(ast, target.argument_expression(ast));
                let is_another = key.kind(ast) == SyntaxKind::NumericLiteral
                    || is_string_literal_like(ast, key) && key.text(ast) != LENGTH;
                if !is_another {
                    found.push(target);
                }
            }
            SyntaxKind::ArrayLiteralExpression => pending.extend(target.elements(ast).iter()),
            SyntaxKind::ObjectLiteralExpression => pending.extend(target.properties(ast).iter()),
            SyntaxKind::PropertyAssignment => pending.push(target.initializer(ast)),
            SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment => {
                pending.push(target.expression(ast));
            }
            // (One with a default.)
            SyntaxKind::BinaryExpression => pending.push(target.left(ast)),
            _ => {}
        }
    }
    found
}

/// The flow where `node` starts to run; none where no part of it has one.
fn flow_at(ast: &Ast, node: Node) -> Option<FlowNodeId> {
    let mut at = node;
    loop {
        let flow = at.flow_node(ast);
        if flow.is_some() {
            return Some(flow);
        }
        at = match at.kind(ast) {
            SyntaxKind::TaggedTemplateExpression => at.tag(ast),
            SyntaxKind::BinaryExpression => at.left(ast),
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                at.operand(ast)
            }
            SyntaxKind::SpreadElement
            | SyntaxKind::TypeAssertionExpression
            | SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => at.expression(ast),
            _ => return None,
        };
    }
}

/// Whether `node` declares a member that a program calls where no call is written: an accessor, or
/// one that the language or the library asks for by its name.
pub(super) fn is_called_unseen(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => true,
        SyntaxKind::MethodDeclaration
        | SyntaxKind::PropertyDeclaration
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::ShorthandPropertyAssignment => {
            let name = node.name(ast);
            match name.kind(ast) {
                SyntaxKind::ComputedPropertyName => true,
                SyntaxKind::Identifier => CALLED_UNSEEN.contains(&name.text(ast)),
                _ => is_string_literal_like(ast, name) && CALLED_UNSEEN.contains(&name.text(ast)),
            }
        }
        _ => false,
    }
}
