//! The ways of a condition's left operand that TypeScript's flow lacks
//! (PRF-033, D-1017), in `submilli` mode:
//!
//! - **a `??=` whose left side is falsy** (row
//!   `coalesce-assignment-narrowing`, O-205): the pin binds `if (a ??= b)`
//!   as `||=`, a left side that is not `null` or `undefined` to the true
//!   branch alone, though its value may be `0`, `""` or `false`, with `b`
//!   not run;
//! - **an `a && b` whose member a chain reads** (row
//!   `optional-chain-condition-narrowing`, O-206): `(a && b)?.c` in a
//!   condition reads the member of a falsy `a` that is there, though the
//!   pin gives that `a` the false branch alone.
//!
//! The binder adds a node for each (`FlowFlags::SUBMILLI_LEFT_WAY`), which
//! this module types: the left operand is falsy there, and neither `null`
//! nor `undefined`; no reference has a type where its stated type has no
//! such value (an object). So all that TypeScript narrows soundly stays:
//! `if (!(this.user ??= load())) throw …` leaves a `User`.
//!
//! And **the value of a `||=` or `??=` read elsewhere** than as the
//! condition of a branch itself (O-205: a `const` that holds it, a `case`
//! of a `switch (true)`, a comma's right, a returned expression, an
//! assertion's argument): the pin narrows by its right side alone, though
//! the value may be the left's, whose way no node has.
//! [`Checker::left_side_tells`] says where it narrows nothing.
//!
//! What it does not own: `&&=`, whose left side has the same fault in the
//! false branch (row `and-assignment-narrowing`, `Proposed`), and the note
//! of a read these widen (`walk_ends`).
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

use super::walk_ends::EndKind;
use crate::prelude::*;

/// Most operands of a chain of `&&` whose falsy values are told apart: past
/// them the references keep the types they have where the chain is falsy.
const OPERANDS: usize = 16;

/// Most property accesses of an operand whose stated type is read
/// (`a.b.c`): past them it may be of any value.
const ACCESSES: usize = 16;

/// The answers of [`Checker::may_have_left_way`] and
/// [`Checker::may_be_falsy_and_present`], once told.
#[derive(Debug, Default)]
pub(crate) struct LeftWays {
    /// By a `??=` or an `&&`: whether its value may be such a left operand.
    nodes: FxHashMap<Node, bool>,
    /// By an operand: whether it may be falsy and there.
    operands: FxHashMap<Node, bool>,
    /// By the name of a property access, the type stated for the property,
    /// once told.
    properties: FxHashMap<Node, Stated>,
    /// By the name of a property access, the part of the holder's type
    /// whose property was not told ([`Checker::property_is_told`]): asked
    /// first at the next walk.
    untold: FxHashMap<Node, TypeId>,
}

/// The type stated for what an operand reads, before any narrowing.
#[derive(Clone, Copy, Debug)]
enum Stated {
    Type(TypeId),
    /// None: the operand is no reference, or one whose type is not read.
    None,
    /// Not told yet: to ask for it here may make a cycle that TypeScript has
    /// not ([`Checker::is_told`]).
    Untold,
}

impl<'a> Checker<'a> {
    /// The type of the walk `f` at `data`, a way of a left operand that the
    /// pin's flow lacks (`Binder::add_left_way`): an end of the walk, as it
    /// lets through what TypeScript's narrowing leaves out. A walk that
    /// gives TypeScript's type meets no such way.
    #[inline(never)]
    pub(crate) fn type_at_left_way(&mut self, f: &mut FlowState<'a>, data: &FlowNode) -> FlowType {
        let none = FlowType {
            t: self.unreachable_never_type,
            incomplete: false,
        };
        if f.is_the_pins() || !self.has_left_way(data) {
            return none;
        }
        let met = f.ends.kept();
        let flow_type = self.get_type_at_flow_node(f, data.antecedent);
        if self.ty(flow_type.t).flags.intersects(TypeFlags::NEVER) {
            return flow_type;
        }
        let before = self.finalize_evolving_array_type(flow_type.t);
        let t = self.narrow_type_by_left_way(f, before, data);
        self.narrow_walk_ends(f, met, before, t);
        f.meet_end_at(data.node, EndKind::LeftOperand, t);
        if t == before {
            // (An array that evolves does past a way that tells nothing of
            // it, as past the pin's condition nodes.)
            return flow_type;
        }
        self.new_flow_type(t, flow_type.incomplete)
    }

    /// Whether the way of a left operand `data` is one a run may take: its
    /// value may be falsy and neither `null` nor `undefined`.
    pub fn has_left_way(&mut self, data: &FlowNode) -> bool {
        data.node.is_some() && self.may_have_left_way(data.node)
    }

    /// The type of the reference of `f`, a `t` before the condition node
    /// `flow`, whose data is `data`, past it: what the outcome of its
    /// condition leaves, or on a way of a left operand
    /// (`FlowFlags::SUBMILLI_LEFT_WAY`), where its node's outcome is no test
    /// of its own, what the left operand's does; `never` where no run takes
    /// that way.
    pub fn narrow_type_at_condition(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        flow: FlowNodeId,
        data: &FlowNode,
    ) -> TypeId {
        if data.flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
            return if self.has_left_way(data) {
                self.narrow_type_by_left_way(f, t, data)
            } else {
                self.never_type
            };
        }
        let assume_true = data.flags.intersects(FlowFlags::TRUE_CONDITION);
        f.enter_branch_of(self.ast, flow, data.node);
        let narrowed = self.narrow_type(f, t, data.node, assume_true);
        f.branch_of = Node::NIL;
        narrowed
    }

    /// The type of the reference of `f`, a `t` before it, on the way of a
    /// left operand `data` ([`Self::has_left_way`]).
    fn narrow_type_by_left_way(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        data: &FlowNode,
    ) -> TypeId {
        let left = data.node.left(self.ast);
        if data.flags.intersects(FlowFlags::FALSE_CONDITION) {
            self.narrow_type_by_truthiness(f, t, left, false)
        } else {
            self.type_of_present_falsy(f, t, left)
        }
    }

    /// The type of the reference of `f`, a `t` where `left`, the left
    /// operand of an `&&`, is falsy, where its value is there too: that of
    /// the first falsy operand, where `left` is a chain of `&&`.
    fn type_of_present_falsy(&mut self, f: &mut FlowState<'a>, t: TypeId, left: Node) -> TypeId {
        let Some(operands) = operands_of(self.ast, left) else {
            return t;
        };
        let mut rest = t;
        let mut held = Vec::with_capacity(operands.len());
        for operand in operands {
            // (A step of the walk each, as the pin's node of each is.)
            self.charge_loop_step(FlowFlags::CONDITION, 0);
            if self.may_be_falsy_and_present(operand) {
                let falsy = self.narrow_type(f, rest, operand, false);
                let mut present = self.narrow_type_by_optionality(f, falsy, operand, true);
                if self.optional_chain_contains_reference(operand, f.reference) {
                    present =
                        self.get_adjusted_type_with_facts(present, TypeFacts::NE_UNDEFINED_OR_NULL);
                }
                held.push(present);
            }
            rest = self.narrow_type(f, rest, operand, true);
        }
        self.get_union_type(&held)
    }

    /// Whether the value of `node`, a `??=` or an `&&`, may be that of its
    /// left operand where that is falsy but not `null` or `undefined`: kept
    /// by the node, for each walk past it.
    fn may_have_left_way(&mut self, node: Node) -> bool {
        if let Some(&known) = self.left_ways.nodes.get(&node) {
            return known;
        }
        let mut may = false;
        let mut is_told = true;
        match operands_of(self.ast, node.left(self.ast)) {
            Some(operands) => {
                for operand in operands {
                    (may, is_told) = self.present_falsy_of(operand);
                    if may {
                        break;
                    }
                }
            }
            None => may = true,
        }
        if is_told {
            self.left_ways.nodes.insert(node, may);
        }
        may
    }

    /// Whether `operand` may be `0`, `""`, `false` or another falsy value
    /// but `null` and `undefined`, by the type stated for what it reads; an
    /// operand that is no reference may be.
    fn may_be_falsy_and_present(&mut self, operand: Node) -> bool {
        self.present_falsy_of(operand).0
    }

    /// The answer of [`Self::may_be_falsy_and_present`], and whether it is
    /// told: then it is kept by the operand, for each walk past it; an
    /// operand not told yet may be told at a later walk.
    fn present_falsy_of(&mut self, operand: Node) -> (bool, bool) {
        if let Some(&known) = self.left_ways.operands.get(&operand) {
            return (known, true);
        }
        let may = match self.type_stated_of(operand) {
            Stated::Untold => return (true, false),
            Stated::None => true,
            Stated::Type(stated) => {
                let falsy = self.get_type_with_facts(stated, TypeFacts::FALSY);
                let present = self.get_type_with_facts(falsy, TypeFacts::NE_UNDEFINED_OR_NULL);
                !self.ty(present).flags.intersects(TypeFlags::NEVER)
            }
        };
        self.left_ways.operands.insert(operand, may);
        (may, true)
    }

    /// The type of the variable or the property that `operand` reads, before
    /// any narrowing, so that no flow walk is asked within another; none of
    /// any other expression.
    fn type_stated_of(&mut self, operand: Node) -> Stated {
        let ast = self.ast;
        let mut names = Vec::new();
        let mut at = skip_parentheses(ast, operand);
        while at.kind(ast) == SyntaxKind::PropertyAccessExpression {
            if names.len() >= ACCESSES {
                return Stated::None;
            }
            names.push(at.name(ast));
            at = skip_parentheses(ast, at.expression(ast));
        }
        let mut stated = match at.kind(ast) {
            SyntaxKind::Identifier => {
                let symbol = self.get_resolved_symbol(at);
                self.type_stated_of_symbol(symbol)
            }
            SyntaxKind::ThisKeyword => self.class_of_this(at),
            _ => return Stated::None,
        };
        for name in names.into_iter().rev() {
            let Stated::Type(of) = stated else {
                return stated;
            };
            if name.kind(ast) != SyntaxKind::Identifier {
                return Stated::None;
            }
            if let Some(&known) = self.left_ways.properties.get(&name) {
                stated = known;
                continue;
            }
            if !self.property_is_told(of, name) {
                return Stated::Untold;
            }
            let holder = self.get_non_nullable_type(of);
            let holder = self.get_apparent_type(holder);
            let property = self.get_property_of_type(holder, &name.text_name(ast));
            stated = self.type_stated_of_symbol(property);
            if !matches!(stated, Stated::Untold) {
                self.left_ways.properties.insert(name, stated);
            }
        }
        stated
    }

    /// The type of `symbol`, unless there is none or it is not told yet.
    fn type_stated_of_symbol(&mut self, symbol: SymbolId) -> Stated {
        if symbol.is_nil() || symbol == self.unknown_symbol {
            Stated::None
        } else if self.is_told(symbol) {
            Stated::Type(self.get_type_of_symbol(symbol))
        } else {
            Stated::Untold
        }
    }

    /// Whether the type of `symbol` may be asked here: not while another
    /// type is being resolved, whose question this walk may be part of,
    /// where it is neither known yet nor written as a type that asks for no
    /// expression's. To infer it could ask for the other in turn, a cycle
    /// that TypeScript, which does not ask, has not.
    fn is_told(&mut self, symbol: SymbolId) -> bool {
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
        if let Some(&part) = self.left_ways.untold.get(&name)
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
                self.left_ways.untold.insert(name, part);
                return false;
            }
        }
        true
    }

    /// [`Self::property_is_told`] of `part`, no union and no intersection.
    /// To ask for its members asks for a class's bases, whose expression may
    /// be what is being resolved (`class A extends mixed(size(1))`, of a
    /// `size` that reads a member of an `A`).
    fn property_of_part_is_told(&mut self, part: TypeId, name: Node) -> bool {
        let data = self.ty(part);
        let flags = data.flags;
        let resolved = data.object_flags.intersects(ObjectFlags::MEMBERS_RESOLVED);
        let symbol = data.symbol;
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            return false;
        }
        if !flags.intersects(TypeFlags::OBJECT) {
            // (A primitive's are the prelude's, each written.)
            return true;
        }
        if !resolved {
            if symbol.is_nil() {
                return false;
            }
            let Some(&declaration) = self.sym(symbol).declarations.first() else {
                return false;
            };
            // (The other declarations of an interface or a class are asked
            // with the first.)
            if !self.ask_written(|checker, names| checker.asks_no_expression(declaration, names)) {
                return false;
            }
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

    /// Whether the value of `node`, an assignment by `operator`, in the
    /// branch `assume_true` of a test, may be the left side's, so that the
    /// right side's test tells nothing there (O-205): that of a `||=` that
    /// is truthy and of a `??=`, but where `node` is the condition of a
    /// branch itself, whose left side has a way of its own. An end of the
    /// walk.
    #[inline(never)]
    pub(crate) fn left_side_tells(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        node: Node,
        operator: SyntaxKind,
        assume_true: bool,
    ) -> bool {
        if self.compiler_options.submilli_scope().is_none() || f.is_the_pins() {
            return false;
        }
        let tells = match operator {
            SyntaxKind::BarBarEqualsToken => assume_true,
            SyntaxKind::QuestionQuestionEqualsToken => assume_true || self.may_have_left_way(node),
            _ => false,
        };
        if !tells || f.branch_of == node {
            return false;
        }
        self.meet_test_end(f, t, (node, node.right(self.ast)), assume_true);
        true
    }
}

impl FlowState<'_> {
    /// The walk narrows by the condition `node` of the flow node `flow`:
    /// where that is the binder's node of a `||=` or `??=` itself, through
    /// parentheses and `!`, it is on the way past the right side, which has
    /// told (`Checker::left_side_tells`). A node the checker made of an
    /// expression (a returned one) has the ways of none.
    #[inline(never)]
    pub(crate) fn enter_branch_of(&mut self, ast: &Ast, flow: FlowNodeId, node: Node) {
        self.branch_of = Node::NIL;
        if node.is_nil() || flow.file_index() == SYNTHETIC_FLOW_FILE {
            return;
        }
        let mut at = node;
        loop {
            at = match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression => at.expression(ast),
                SyntaxKind::PrefixUnaryExpression
                    if at.operator(ast) == SyntaxKind::ExclamationToken =>
                {
                    at.operand(ast)
                }
                SyntaxKind::BinaryExpression => break,
                _ => return,
            };
        }
        self.branch_of = at;
    }

    /// Whether the walk gives TypeScript's own type of the reference, for a
    /// note.
    fn is_the_pins(&self) -> bool {
        self.is_second() && self.is_for_a_note()
    }
}

/// The operands of the chain of `&&` `left`, in order, itself where it is
/// none; `None` past [`OPERANDS`].
fn operands_of(ast: &Ast, left: Node) -> Option<Vec<Node>> {
    let mut operands = Vec::new();
    let mut at = skip_parentheses(ast, left);
    while at.kind(ast) == SyntaxKind::BinaryExpression
        && at.operator_token(ast).kind(ast) == SyntaxKind::AmpersandAmpersandToken
    {
        if operands.len() >= OPERANDS {
            return None;
        }
        operands.push(skip_parentheses(ast, at.right(ast)));
        at = skip_parentheses(ast, at.left(ast));
    }
    operands.push(at);
    operands.reverse();
    Some(operands)
}
