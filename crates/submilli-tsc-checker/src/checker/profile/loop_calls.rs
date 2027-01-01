//! The type of a `const` in a loop whose value is a conditional of calls, asked
//! for while the type of a variable is being found (row `loop-call-circularity`,
//! O-1150; PRF-481, D-2156): `const page = k ? listA(cursor) :
//! listB(cursor);` in a loop that then writes `cursor = page.next`.
//!
//! TypeScript takes the type of a plain call, `const page = listA(cursor)`,
//! from the function's result and checks no argument for it
//! (`getQuickTypeOfExpression`). For a conditional it checks each way in
//! full, so the type of the argument `cursor` asks for the type of `page`,
//! which asks for that of `cursor`: TS7022. Here the conditional has the union
//! of its ways' types, where TypeScript has such a quick type of each. That is
//! the type its check gives, from the same parts by the same union; the check
//! of the statement still checks the condition and every call.
//!
//! It is asked only where a circle can be: with the type of another variable,
//! or of this one, still to be found. Elsewhere the pin's check gives the type,
//! in the pin's order.
//!
//! What it does not own: a variable that is no `const`, a pattern (`const {
//! next } = …`), and the operators `||` and `??`, which keep TypeScript's
//! error.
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

use super::walk_ends::enclosing_loop;
use crate::prelude::*;

/// A step of the walk over the ways of a conditional.
enum Step {
    /// The type of an expression is to be found.
    Type(Node),
    /// The types of a conditional's two ways are found: they are joined.
    Join,
}

impl Checker<'_> {
    /// Row `loop-call-circularity`: the type of the variable that
    /// `declaration` declares, where it is a `const` in a loop, of a conditional
    /// of calls, asked for while the type of a variable is being found.
    /// None where a way has no quick type, or its callee asks for the variable.
    pub(crate) fn hook_loop_call_circularity(&mut self, declaration: Node) -> Option<TypeId> {
        if self.type_resolutions.is_empty()
            || self.compiler_options.submilli_scope().is_none()
            || !is_variable_declaration(self.ast, declaration)
            || !is_var_const(self.ast, declaration)
            || declaration.type_(self.ast).is_some()
        {
            return None;
        }
        let initializer = declaration.initializer(self.ast);
        if initializer.is_nil()
            || !is_conditional_expression(self.ast, skip_parentheses(self.ast, initializer))
            || enclosing_loop(self.ast, declaration).is_nil()
        {
            return None;
        }
        let of_a_variable = TypeSystemPropertyName::TYPE;
        if !(self.type_resolutions.iter()).any(|r| r.property_name == of_a_variable) {
            return None;
        }
        // While the callees are typed the declaration is on the stack of the
        // types being found, so a callee that asks for the variable again is
        // answered by TypeScript's own way, which reports the circle. (The
        // stack has this entry of a parameter's declaration alone otherwise.)
        let asked = TypeSystemEntity::Node(declaration);
        if self.type_resolutions.iter().any(|r| r.target == asked)
            || !self.push_type_resolution(asked, TypeSystemPropertyName::INITIALIZER_IS_UNDEFINED)
        {
            return None;
        }
        let quick = self.quick_type_from_a_known_point(initializer);
        if !self.pop_type_resolution() {
            return None;
        }
        Some(self.widen_type_for_variable_like_declaration(quick?, declaration, true))
    }

    /// The type of `initializer` by its ways, with the analyses of loops under
    /// way set aside, as `checkExpressionCachedEx` does for a type that is
    /// kept: in those a callee's own variable may have the type of the loop's
    /// first turn alone (`source.open(source)` with `source = page.next`). From
    /// a known point such a callee asks for the `const` again.
    fn quick_type_from_a_known_point(&mut self, initializer: Node) -> Option<TypeId> {
        let loops = std::mem::take(&mut self.flow_loop_stack);
        let types = std::mem::take(&mut self.flow_type_cache);
        let question = self.start_flow_question();
        let quick = self.quick_type_of_ways(initializer);
        self.restore_flow_question(question);
        self.flow_type_cache = types;
        self.flow_loop_stack = loops;
        quick
    }

    /// The type of `expression`, whose ways (of a conditional, and of one that
    /// is its way) each have a quick type: joined as
    /// `checkConditionalExpression` joins them.
    fn quick_type_of_ways(&mut self, expression: Node) -> Option<TypeId> {
        let mut steps = vec![Step::Type(expression)];
        let mut found: Vec<TypeId> = Vec::new();
        while let Some(step) = steps.pop() {
            let t = match step {
                Step::Type(way) => {
                    let way = skip_parentheses(self.ast, way);
                    if is_conditional_expression(self.ast, way) {
                        steps.push(Step::Join);
                        steps.push(Step::Type(way.when_false(self.ast)));
                        steps.push(Step::Type(way.when_true(self.ast)));
                        continue;
                    }
                    let quick = self.get_quick_type_of_expression(way);
                    if quick.is_nil() {
                        return None;
                    }
                    quick
                }
                Step::Join => {
                    let when_false = found.pop()?;
                    let when_true = found.pop()?;
                    self.get_union_type_ex(
                        &[when_true, when_false],
                        UnionReduction::SUBTYPE,
                        None,
                        TypeId::NIL,
                    )
                }
            };
            found.push(t);
        }
        found.pop()
    }
}
