//! Why a check that a program makes does not hold where a value may be `null`
//! or `undefined` all the same (DIA-008): the runtime's narrowing hints of a
//! closure and of a write.
//!
//! The pin's message says that the value may be `null`, and its repairs are to
//! check it. Where the program has checked it, the reader is told why that
//! check does not count at the read:
//!
//! - the read is in a function, and the check is around the function: it may
//!   run after the variable is assigned again, or after the property has
//!   another value;
//! - the value is assigned between the check and the read. The assignment is a
//!   related location.
//!
//! Each is asked of the checker's own flow walk: what it leaves of the read's
//! type where the function is made, or before the assignment, and that nothing
//! in the function itself gives it another value. The assignment
//! is looked for from the read back to the first join of the flow graph: past
//! one, which way assigned the value is not said.

use submilli_front_end::compiler_error::CompilerFailure;

use super::Hinter;
use super::rank::count;
use crate::ast::{
    is_function_expression_or_arrow_function,
    is_object_literal_or_class_expression_method_or_accessor, skip_parentheses,
};
use crate::diagnostic::{Help, Related};
use crate::flow_walks::left_at;
use crate::prelude::{FlowFlags, FlowNodeId, Node, SyntaxKind, TypeFlags, TypeId};
use crate::quoting::code;

/// The most flow nodes read back from a read.
const STEPS: usize = 256;

/// The most functions around a read whose places are asked.
const FUNCTIONS: usize = 8;

/// The work of one question to the checker's flow walk, beside the nodes it
/// may walk.
const WALK: u64 = 512;

/// The bytes of a program that hold a flow node, at least.
const NODE: u64 = 8;

/// The members of a union that a flow node filters for one unit of work, as
/// the checker's own walk weighs them.
const MEMBERS: u64 = 16;

impl Hinter<'_, '_, '_, '_> {
    /// Why what is known of `node`, a read of a value that may be `null` or
    /// `undefined`, before an assignment or outside the function does not hold
    /// there; and the related location of the assignment.
    pub(super) fn earlier_check(
        &mut self,
        node: Node,
        related: &mut Vec<Related>,
    ) -> Result<Option<Help>, CompilerFailure> {
        let ast = self.ast;
        let read = skip_parentheses(ast, node);
        // (A read whose narrowing a row refused has the row's note.)
        if self.checker.refused_narrowings.contains_key(&read) || !self.is_narrowable(read) {
            return Ok(None);
        }
        let root = crate::ast::get_source_file_of_node(ast, read);
        let (Some(ty), Some(name)) = (self.recorded_type(read), self.short_source(root, read))
        else {
            return Ok(None);
        };
        let declared = self
            .declared_type(read)
            .filter(|&declared| self.may_be_nullish(declared))
            .unwrap_or(ty);
        let container = self.checker.get_control_flow_container(read);
        let name = code(&name);
        if let Some((assigned, before)) = self.last_assignment(read) {
            if self.known_at(read, before, container, declared).is_none() {
                return Ok(None);
            }
            if let Some(span) = self.span_of(assigned)? {
                related.push(Related {
                    span,
                    message: format!("{name} may have another value from here on"),
                });
            }
            return Ok(Some(Help::Note {
                text: format!(
                    "what {name} is known to be before an assignment (by a check, or by an earlier one) does not hold after it: check {name} after the assignment"
                ),
            }));
        }
        let known = self.known_at(read, read.flow_node(ast), container, declared);
        if known.is_none_or(|functions| functions == 0) {
            return Ok(None);
        }
        let why = if read.kind(ast) == SyntaxKind::Identifier {
            "it may run after the variable is assigned again"
        } else {
            "TypeScript takes a property in a function by the type it is declared with"
        };
        // (A write needs the variable itself.)
        let repair = if crate::ast::is_assignment_target(ast, read) {
            format!("check {name} in the function itself, around the write")
        } else {
            format!(
                "read {name} into a `const` before the function and use that here, or check {name} in the function itself"
            )
        };
        Ok(Some(Help::Note {
            text: format!(
                "what {name} is known to be outside this function (by a check, or by an assignment) does not hold in it, as {why}: {repair}"
            ),
        }))
    }

    /// The assignment of `read`, or of what it is read of, on the only way to
    /// it, and the flow node before it.
    fn last_assignment(&mut self, read: Node) -> Option<(Node, FlowNodeId)> {
        let ast = self.ast;
        let mut flow = read.flow_node(ast);
        for _ in 0..STEPS {
            if flow.is_nil() || !self.facts.charge(1) {
                return None;
            }
            let data = flow.get_flow(ast);
            let (flags, at, before) = (data.flags, data.node, data.antecedent);
            // (Its writes are a `switch`'s, which a row's note names.)
            if flags.intersects(FlowFlags::SUBMILLI_CASE_WRITES) {
                return None;
            }
            if flags.intersects(FlowFlags::ASSIGNMENT) {
                self.checker.begin_query();
                if self.checker.is_matching_reference(read, at)
                    || self.checker.contains_matching_reference(read, at)
                {
                    return Some((at, before));
                }
            } else if !flags.intersects(
                FlowFlags::CONDITION
                    | FlowFlags::CALL
                    | FlowFlags::ARRAY_MUTATION
                    | FlowFlags::SWITCH_CLAUSE,
            ) {
                return None;
            }
            flow = before;
        }
        None
    }

    /// The type that the variable or the property `read` is declared with,
    /// which the assignment narrows (`x = null`).
    pub(super) fn declared_type(&mut self, read: Node) -> Option<TypeId> {
        let ast = self.ast;
        let name = if read.kind(ast) == SyntaxKind::PropertyAccessExpression {
            read.name(ast)
        } else {
            read
        };
        let symbol = self.checker.get_symbol_at_location(name, true);
        (!symbol.is_nil()).then(|| self.checker.get_type_of_symbol(symbol))
    }

    /// How many functions out from `container`, that of the flow node `flow`,
    /// the value of `read`, declared with `declared`, is known to be neither
    /// `null` nor `undefined`, where nothing between there and `flow` gives it
    /// another; `None` where it is known nowhere.
    fn known_at(
        &mut self,
        read: Node,
        flow: FlowNodeId,
        container: Node,
        declared: TypeId,
    ) -> Option<usize> {
        let ast = self.ast;
        // The ends of the functions passed.
        let mut passed: Vec<(FlowNodeId, Node)> = Vec::new();
        let (mut flow, mut container) = (flow, container);
        for functions in 0..=FUNCTIONS {
            if self.is_known_from(read, flow, container, declared) {
                // (From `never`, the walk leaves what the function itself gives
                // it, by an assignment on any way there.)
                let never = self.checker.never_type;
                for &(flow, container) in &passed {
                    let given = self.left_from(read, flow, container, (declared, never))?;
                    if !self.checker.ty(given).flags.intersects(TypeFlags::NEVER) {
                        return None;
                    }
                }
                return Some(functions);
            }
            // (A declared function is there before any check around it.)
            if container.is_nil()
                || !(is_function_expression_or_arrow_function(ast, container)
                    || is_object_literal_or_class_expression_method_or_accessor(ast, container))
            {
                return None;
            }
            passed.push((flow, container));
            flow = container.flow_node(ast);
            container = self.checker.get_control_flow_container(container);
        }
        None
    }

    /// What the checker's walk from `flow`, back to the start of `container`,
    /// leaves of `read`, of the types it is declared with and has at that
    /// start; `None` where the walk is not made.
    fn left_from(
        &mut self,
        read: Node,
        flow: FlowNodeId,
        container: Node,
        types: (TypeId, TypeId),
    ) -> Option<TypeId> {
        if flow.is_nil() || container.is_nil() {
            return None;
        }
        let walked = read.pos(self.ast).saturating_sub(container.pos(self.ast));
        let walked = u64::try_from(walked).unwrap_or(0);
        let nodes = walked.checked_div(NODE).unwrap_or(0);
        // (Each condition filters the members of the type.)
        let weight = self
            .union_size(types.0)
            .checked_div(MEMBERS)
            .unwrap_or(0)
            .saturating_add(1);
        if !self
            .facts
            .charge(nodes.saturating_add(WALK).saturating_mul(weight))
        {
            return None;
        }
        Some(left_at(self.checker, read, flow, container, types))
    }

    /// Whether the value of `read`, declared with `declared`, is known at
    /// `flow`, from the start of `container`, to be neither `null` nor
    /// `undefined`.
    fn is_known_from(
        &mut self,
        read: Node,
        flow: FlowNodeId,
        container: Node,
        declared: TypeId,
    ) -> bool {
        let left = self.left_from(read, flow, container, (declared, declared));
        // (A place no value reaches is checked of nothing.)
        left.is_some_and(|left| {
            !self.checker.ty(left).flags.intersects(TypeFlags::NEVER) && !self.may_be_nullish(left)
        })
    }

    /// The count of the members of `ty`, one of a type that is no union.
    pub(super) fn union_size(&self, ty: TypeId) -> u64 {
        let data = self.checker.ty(ty);
        if data.flags.intersects(TypeFlags::UNION) {
            count(data.types().len())
        } else {
            1
        }
    }

    fn may_be_nullish(&mut self, ty: TypeId) -> bool {
        self.facts.spend(self.union_size(ty));
        self.checker.maybe_type_of_kind(ty, TypeFlags::NULLABLE)
    }
}
