//! Whether an object that the program makes for a variable is one that it names by that variable
//! alone (PRF-426, D-2082): of `const c = { x: (o = []) }; const d = c; c.x = (b = []);` the
//! assignment to `c.x` is not the last one, as `d.x = (o = [])` may follow.
//!
//! An assignment to a member ends what the literal gave it only where no other name of the object
//! may give it more. Here each value that a variable is given is read for the objects that are made
//! there, and each use of the variable's name for what goes on from it: a use that is more than the
//! way to a member (`f(c)`, `{ c }`, `c.m()`, a cast) names the object again.
//!
//! What it does not own: what the other name does with the object. It may do anything.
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

use super::joint_types::Part;
use super::shared_parts::{Way, rests};
use super::written_values::{cast_value, past_transparent};
use crate::prelude::*;

/// Most values of a variable, and parts of them, that are read for the objects made there.
const VALUES: usize = 4096;

impl Checker<'_> {
    /// Whether the objects on the `way` to a member of the variable that `declaration` declares
    /// are named by that variable alone.
    pub(super) fn is_named_by_it_alone(&mut self, declaration: Node, way: &[Option<Part>]) -> bool {
        let others = match self
            .strict_check
            .assigned_members
            .other_names
            .get(&declaration)
        {
            Some(known) => known.clone(),
            None => {
                let found = self.find_other_names(declaration).map(Rc::new);
                let known = &mut self.strict_check.assigned_members.other_names;
                known.insert(declaration, found.clone());
                found
            }
        };
        let is_around = |other: &Way| {
            rests(way, other).is_some_and(|(left, beyond)| !left.is_empty() && beyond.is_empty())
        };
        others.is_some_and(|others| !others.iter().any(is_around))
    }

    /// The ways to the values of the variable, or to parts of them, that something else names, or
    /// may; none where that is not told.
    fn find_other_names(&mut self, declaration: Node) -> Option<FxHashSet<Way>> {
        let ast = self.ast;
        let name = declaration.name(ast);
        let scope = get_enclosing_block_scope_container(ast, declaration);
        let is_a_script_s = scope.is_nil()
            || scope.kind(ast) == SyntaxKind::SourceFile && !is_external_module(ast, scope);
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || name.kind(ast) != SyntaxKind::Identifier
            || is_a_script_s
            || get_combined_modifier_flags(ast, declaration).intersects(ModifierFlags::EXPORT)
        {
            return None;
        }
        // (A `for…of`'s variable has no initializer: it names what the loop goes over.)
        let value = declaration.initializer(ast);
        let is_a_step = matches!(
            declaration.parent(ast).parent(ast).kind(ast),
            SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
        );
        if is_a_step {
            return None;
        }
        let mut found = FxHashSet::default();
        if value.is_some() {
            self.named_within_a_value(value, Way::new(), &mut found)?;
        }
        let symbol = self.get_symbol_of_declaration(declaration);
        for used in self.named_within(scope, &name.text_name(ast)) {
            if used == name || is_in_a_type(ast, used) {
                continue;
            }
            if is_expression_node(ast, used) && self.get_resolved_symbol(used) != symbol {
                continue;
            }
            self.named_by_a_use(used, &mut found)?;
        }
        Some(found)
    }

    /// Adds to `found` the ways to the parts of `value`, which is at `way`, that are not surely
    /// objects made there for it alone.
    fn named_within_a_value(
        &mut self,
        value: Node,
        way: Way,
        found: &mut FxHashSet<Way>,
    ) -> Option<()> {
        let ast = self.ast;
        let mut pending = vec![(value, way)];
        while let Some((value, way)) = pending.pop() {
            if found.len() >= VALUES {
                return None;
            }
            let mut value = past_transparent(ast, value);
            while let Some(inner) = cast_value(ast, value) {
                value = past_transparent(ast, inner);
            }
            let within = |part: Option<Part>| way.iter().cloned().chain([part]).collect::<Way>();
            match value.kind(ast) {
                SyntaxKind::ObjectLiteralExpression => {
                    for property in value.properties(ast) {
                        match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => {
                                let part = self.name_it_writes(property).map(Part::Member);
                                pending.push((property.initializer(ast), within(part)));
                            }
                            // (The parts of what is spread are the other's too.)
                            SyntaxKind::SpreadAssignment => {
                                found.insert(within(None));
                            }
                            SyntaxKind::ShorthandPropertyAssignment => {
                                let part = self.name_it_writes(property).map(Part::Member);
                                found.insert(within(part));
                            }
                            // (Its body has the object as `this`, by a read of the member.)
                            SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                                found.insert(way.clone());
                            }
                            // (A call of it is a use of the name.)
                            _ => {}
                        }
                    }
                }
                SyntaxKind::ArrayLiteralExpression => {
                    for element in value.elements(ast) {
                        if element.kind(ast) == SyntaxKind::SpreadElement {
                            found.insert(within(Some(Part::Element)));
                        } else {
                            pending.push((element, within(Some(Part::Element))));
                        }
                    }
                }
                _ => {
                    found.insert(way);
                }
            }
        }
        Some(())
    }

    /// Adds to `found` the ways to the parts of the variable that the program names where its name
    /// `used` stands: what the accesses that start there lead to, or the receiver of a call.
    fn named_by_a_use(&mut self, used: Node, found: &mut FxHashSet<Way>) -> Option<()> {
        let ast = self.ast;
        let mut way = Way::new();
        let mut at = used;
        loop {
            let around = at.parent(ast);
            match around.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::SatisfiesExpression => {}
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                    if around.expression(ast) == at =>
                {
                    way.push(self.part_accessed(around));
                }
                SyntaxKind::BinaryExpression
                    if around.left(ast) == at
                        && around.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
                {
                    // (Its own value is the object too: `const d = (c.v = { … });`.)
                    if !is_a_statement(ast, around) {
                        found.insert(way.clone());
                    }
                    return self.named_within_a_value(around.right(ast), way, found);
                }
                SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression
                    if get_invoked_expression(ast, around) == at =>
                {
                    way.pop();
                    break;
                }
                _ => break,
            }
            at = around;
        }
        if found.len() >= VALUES {
            return None;
        }
        found.insert(way);
        Some(())
    }
}

/// Whether the identifier `name` stands in a type (`typeof c`), and reads nothing.
fn is_in_a_type(ast: &Ast, name: Node) -> bool {
    let mut around = name.parent(ast);
    while around.is_some() && around.kind(ast) == SyntaxKind::QualifiedName {
        around = around.parent(ast);
    }
    around.is_some()
        && matches!(
            around.kind(ast),
            SyntaxKind::TypeQuery | SyntaxKind::TypeReference
        )
}

/// Whether the value of the assignment `assignment` is no more than a statement's.
fn is_a_statement(ast: &Ast, assignment: Node) -> bool {
    let mut around = assignment.parent(ast);
    while around.is_some() && around.kind(ast) == SyntaxKind::ParenthesizedExpression {
        around = around.parent(ast);
    }
    around.is_some() && around.kind(ast) == SyntaxKind::ExpressionStatement
}
