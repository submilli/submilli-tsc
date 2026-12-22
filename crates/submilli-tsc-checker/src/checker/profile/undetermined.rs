//! Row `evolving-variable-fallback` (the operator's O-186; PRF-027,
//! D-986): the reads of a variable TypeScript types by its assignments
//! (its `autoType`: a `let` of no annotation and of no initializer, or of
//! `null` or `undefined`) that the flow walk cannot type.
//!
//! The walk of such a read starts in another function than the variable's
//! (`function g() { return b; }` after `b = 1`), or another function
//! assigns the variable and any call may change it (row
//! `narrowing-across-calls`, whose refusal leaves the variable no type).
//! TypeScript reports TS7034 and TS7005 and reads an `any`; at the receiver
//! of `x.length`, `x.push(…)`, `x.unshift(…)` and `x[k] = …`, where the
//! variable may hold an evolving array, it reads the `any` with no error,
//! and at `x!` an `any` too, or the types assigned on some ways alone; and
//! an exported variable read off its module's namespace (`ns.x`, `ns["x"]`)
//! is an `any` with no error. In
//! `submilli` mode each is `unknown`, which every value has, narrowed by the
//! tests of the read's own function.
//!
//! What it does not own: the left operand of `x ??= v`, `x ||= v` and `x
//! &&= v`, which TypeScript takes at its declared type, an `any` that row
//! `any-ban` rejects where the expression's value is used (D-880); a
//! variable that nothing assigns after its declaration, whose one value is
//! known, and an array declared empty (row `no-evolving-any`,
//! `hook_undetermined_evolving`); a `var`, which the syntax gate rejects
//! and whose assignments the pin does not mark: its reads keep
//! TypeScript's errors.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin; each call of its hooks in the pin's code is
//! marked and listed in `docs/interventions.md`; Go: none.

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

use super::RefusedNarrowing;
use crate::prelude::*;

impl Checker<'_> {
    /// The type at the start of the flow walk of `x!`, a variable of the
    /// evolving type `declared`, where the pin's is `undefined`: in
    /// `submilli` mode, where the walk starts in another function than the
    /// variable's (`in_another_function`), the evolving marker `autoType`,
    /// which says that the walk found no value.
    pub(crate) fn hook_automatic_non_null_start(
        &self,
        declared: TypeId,
        in_another_function: bool,
    ) -> TypeId {
        if self.compiler_options.submilli_scope().is_some()
            && in_another_function
            && declared == self.auto_type
        {
            return self.auto_type;
        }
        self.undefined_type
    }

    /// The type of the read `node` of the variable `symbol` whose declared
    /// type is `declared` and whose type by the flow walk from
    /// `flow_container` is `walked`: in `submilli` mode, of a `let`
    /// TypeScript types by its assignments that something assigns after its
    /// declaration, where the walk cannot type it (`walked` is the evolving
    /// marker) `unknown`, as the tests between the function's start and the
    /// read narrow it, and where row `narrowing-across-calls` leaves the
    /// read no narrowing (`refused`) `unknown` alone. `None` for any other
    /// read, and in `pin` mode.
    pub(crate) fn hook_undetermined_variable(
        &mut self,
        node: Node,
        symbol: SymbolId,
        (declared, walked): (TypeId, TypeId),
        refused: Option<RefusedNarrowing>,
        flow_container: Node,
    ) -> Option<TypeId> {
        self.compiler_options.submilli_scope()?;
        if declared != self.auto_type {
            return None;
        }
        // The walk met its start with no assignment on some way: the
        // evolving marker, or, where a test (`if (x)`) or a `!` of the read's
        // own function made another type of it, a plain `any`. (An assigned
        // value of a plain `any` is taken for one too, in another function
        // than the variable's: the ban has rejected its expression, and the
        // read is `unknown` beside that error.)
        if refused.is_none()
            && walked != self.auto_type
            && (!self.is_type_any(walked) || self.is_error_type(walked))
        {
            return None;
        }
        let declaration = self.undetermined_declaration(symbol)?;
        if refused.is_none()
            && walked != self.auto_type
            && self.get_control_flow_container(declaration) == flow_container
        {
            // (In the variable's own function the walk starts at its
            // declaration's value, so an `any` is an assigned one's.)
            return None;
        }
        self.refused_narrowings
            .insert(node, RefusedNarrowing::Undetermined { declaration });
        let unknown = self.unknown_type;
        if refused.is_some() {
            return Some(unknown);
        }
        Some(self.get_flow_type_of_reference_ex(
            node,
            unknown,
            unknown,
            flow_container,
            FlowNodeId::NIL,
        ))
    }

    /// The type of the read `node` of the member `prop` whose type is
    /// `stated`, where that is the evolving marker: a module's variable read
    /// off its namespace (`ns.b`), which no walk types; in `submilli` mode
    /// `unknown`, where the row owns the variable. `stated` otherwise (a
    /// class's property that its constructor's assignments type), and in
    /// `pin` mode.
    pub(crate) fn hook_undetermined_member(
        &mut self,
        node: Node,
        prop: SymbolId,
        stated: TypeId,
    ) -> TypeId {
        if stated != self.auto_type
            || prop.is_nil()
            || self.compiler_options.submilli_scope().is_none()
        {
            return stated;
        }
        let Some(declaration) = self.undetermined_declaration(prop) else {
            return stated;
        };
        if node.is_some() {
            self.refused_narrowings
                .insert(node, RefusedNarrowing::Undetermined { declaration });
        }
        self.unknown_type
    }

    /// [`Checker::hook_undetermined_member`] of the member that a key of the
    /// type `index` names of `object`: by the member's own type, since the
    /// flow walk of an element access has run in `stated`, where a test
    /// (`if (ns["b"])`) made a plain `any` of the marker. (A key of several
    /// names keeps the `any`, which row `any-ban` rejects.)
    pub(crate) fn hook_undetermined_element(
        &mut self,
        (object, index): (TypeId, TypeId),
        node: Node,
        stated: TypeId,
    ) -> TypeId {
        if self.compiler_options.submilli_scope().is_none()
            || (stated != self.any_type && stated != self.auto_type)
            || !self.is_type_usable_as_property_name(index)
        {
            return stated;
        }
        let name = self.get_property_name_from_type_as_name(index);
        let prop = self.get_property_of_type(object, &name);
        if prop.is_nil() || self.get_type_of_symbol(prop) != self.auto_type {
            return stated;
        }
        let marker = self.auto_type;
        let read = self.hook_undetermined_member(node, prop, marker);
        if read == marker { stated } else { read }
    }

    /// The declaration of the variable `symbol` names (an import's binding
    /// reads the variable it names), where it is a `let` that something
    /// assigns after its declaration.
    fn undetermined_declaration(&mut self, symbol: SymbolId) -> Option<Node> {
        let variable = if self.sym(symbol).flags.intersects(SymbolFlags::ALIAS) {
            self.resolve_alias(symbol)
        } else {
            symbol
        };
        let declaration = self.sym(variable).value_declaration;
        (is_variable_declaration(self.ast, declaration)
            && get_combined_node_flags(self.ast, declaration).intersects(NodeFlags::LET)
            && self.is_symbol_assigned(variable))
        .then_some(declaration)
    }
}
