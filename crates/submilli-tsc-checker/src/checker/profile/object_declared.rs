//! What a variable of no written type holds by its declaration (row
//! `empty-object-type`, O-26; PRF-412, D-2021).
//!
//! TypeScript widens the type of `const v = {}`, which the row then refuses at `object`.
//! Two types of a declaration keep a trace of a literal, or none where there was one:
//!
//! - a rest of an object pattern, `const { a, ...q } = { a: 1, b: h.n ?? {} }`, whose
//!   members keep the types they have in the literal, unwidened: `q.b` is of the own type
//!   of the `{}` that is written, and may be the `h.n`;
//! - a union that keeps `object` and drops a literal's type, `const x = c ? (h.n ??= {}) :
//!   oo`.
//!
//! So such a variable is told as one of its assignments is (`object_places`): by the
//! value that is declared, at the type that tells its parts apart, and the steps that the
//! pattern takes to the variable.
//!
//! What it does not own: a parameter, whose value its callers give, and the variable that
//! has a type written.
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

use super::object_places::Telling;
use super::object_uses::Part;
use super::pattern_values::Step;
use crate::prelude::*;

impl Checker<'_> {
    /// Whether the variable that `name` reads is told by its declaration
    /// ([`Checker::declaration_that_tells`]), and its type does not say already what is wrong.
    /// The initializer's own site compares its value with the type it gives the variable. So
    /// where that type has an `object` and no literal's (`const x = c ? n : oo`), a number has
    /// its error at the declaration, and a read of `x` is no second one. A `for…of`'s
    /// variable has no such site, and is always told.
    pub(super) fn is_told_by_its_declaration(&mut self, name: Node) -> bool {
        let ast = self.ast;
        let Some(declaration) = self.declaration_that_tells(name) else {
            return false;
        };
        if loop_of(ast, get_root_declaration(ast, declaration)).is_some() {
            return true;
        }
        self.declares_a_literal(declaration)
    }

    /// Whether the type of the variable that `declaration` declares has a literal's of no
    /// member, which says nothing of a number: of one that has none, the initializer or the
    /// default has its error at its own site.
    fn declares_a_literal(&mut self, declaration: Node) -> bool {
        self.type_of_a_declaration(declaration).is_none_or(|own| {
            self.any_part(own, |c, part, _| c.is_of_an_empty_literal(part), false)
        })
    }

    /// The declaration of the variable that `name` reads, where that has no written type
    /// and declares a value: a `for…of`'s, an initializer's or a part of one that a pattern
    /// takes. None of one that its assignments tell.
    pub(super) fn declaration_that_tells(&self, name: Node) -> Option<Node> {
        let ast = self.ast;
        let links = self.symbol_node_links.try_get(name)?;
        let variable = links.resolved_symbol;
        if variable.is_nil()
            || !self.sym(variable).flags.intersects(SymbolFlags::VARIABLE)
            || self.reads_automatic_variable(name)
        {
            return None;
        }
        let declaration = self.sym(variable).value_declaration;
        if declaration.is_nil()
            || !matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
            )
        {
            return None;
        }
        let root = get_root_declaration(ast, declaration);
        (root.kind(ast) == SyntaxKind::VariableDeclaration
            && root.type_(ast).is_nil()
            && (root.initializer(ast).is_some() || loop_of(ast, root).is_some()))
        .then_some(declaration)
    }

    /// The type of what `declaration`, a variable's or a part of its pattern, gives, told as
    /// `telling`; none of a pattern's within one where the bound leaves it untold.
    pub(super) fn declaration_told(
        &mut self,
        declaration: Node,
        depth: usize,
        telling: Telling,
    ) -> Option<TypeId> {
        let told = depth
            .checked_sub(1)
            .and_then(|depth| self.find_declaration_told(declaration, depth, telling))
            .filter(|told| told.is_some());
        if told.is_some() {
            return told;
        }
        if depth == 0 {
            self.note_cut_short();
        }
        let own = self.type_of_a_declaration(declaration)?;
        Some(self.widened_with_its_rests(own))
    }

    /// The pin's type of the variable that `declaration` declares; none of a pattern's.
    fn type_of_a_declaration(&mut self, declaration: Node) -> Option<TypeId> {
        let symbol = self.get_symbol_of_declaration(declaration);
        symbol.is_some().then(|| self.get_type_of_symbol(symbol))
    }

    /// See [`Checker::declaration_told`]; none where the pin's type is to tell it.
    fn find_declaration_told(
        &mut self,
        declaration: Node,
        depth: usize,
        telling: Telling,
    ) -> Option<TypeId> {
        let ast = self.ast;
        if declaration.kind(ast) == SyntaxKind::VariableDeclaration {
            if let Some(loop_) = loop_of(ast, declaration) {
                let each = self.told_around(telling, &Part::Element(None));
                let looped = loop_.expression(ast);
                let told = self.value_told(looped, depth, each);
                return self.elements_spread(told);
            }
            return Some(self.value_told(declaration.initializer(ast), depth, telling));
        }
        let pattern = declaration.parent(ast);
        let around = pattern.parent(ast);
        let is_a_rest = declaration.dot_dot_dot_token(ast).is_some();
        if pattern.kind(ast) == SyntaxKind::ObjectBindingPattern && is_a_rest {
            let whole = self.declaration_told(around, depth, telling.of_a_copy())?;
            let others: Vec<Node> = pattern
                .elements(ast)
                .iter()
                .filter(|&element| element != declaration)
                .map(|element| element.property_name_or_name(ast))
                .collect();
            return Some(self.get_rest_type(whole, &others, declaration.symbol(ast)));
        }
        let (part, step) = if pattern.kind(ast) == SyntaxKind::ObjectBindingPattern {
            let name = self.name_of_a_key(declaration.property_name_or_name(ast))?;
            (Part::Member(Some(name.clone())), Step::Member(Some(name)))
        } else {
            let mut elements = pattern.elements(ast).iter();
            let position = elements.position(|element| element == declaration)?;
            if is_a_rest {
                (Part::Element(None), Step::Rest(position))
            } else {
                (Part::Element(Some(position)), Step::Element(position))
            }
        };
        let outside = if is_a_rest {
            telling.of_a_copy()
        } else {
            self.told_around(telling, &part)
        };
        let whole = self.declaration_told(around, depth, outside)?;
        let given = self.part_of_type(whole, &[step]);
        let default = declaration.initializer(ast);
        if given.is_nil() || default.is_nil() {
            return Some(given);
        }
        let given = self.get_type_with_facts(given, TypeFacts::NE_UNDEFINED);
        if !self.declares_a_literal(declaration) {
            return Some(given);
        }
        let default = self.value_told(default, depth, telling);
        Some(self.told_apart(&[given, default], telling))
    }

    fn value_told(&mut self, value: Node, depth: usize, telling: Telling) -> TypeId {
        let told = self.type_apart(value, depth, telling);
        told.unwrap_or_else(|| self.type_of_value(value))
    }
}

/// The `for…of` whose variable `declaration` declares.
fn loop_of(ast: &Ast, declaration: Node) -> Option<Node> {
    let loop_ = declaration.parent(ast).parent(ast);
    (loop_.is_some() && loop_.kind(ast) == SyntaxKind::ForOfStatement).then_some(loop_)
}
