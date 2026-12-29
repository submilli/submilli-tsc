//! Generic function values (INT-038, D-322): a value whose type is a
//! function type with type parameters of its own, the contract's
//! `Type::Function` with its `generics` (`docs/runtime-contract.md` §14.2).
//!
//! - **Where.** Such a type is written wherever it is: the whole type of
//!   a value (INT-038), and inside another type (a member's, an
//!   element's, a union's member, a parameter's or a result's of a
//!   function type), in a declaration, a type argument or a runtime test
//!   (INT-049, D-328). A value that holds one inside its type flows as it
//!   is where its slot holds the same type parameters there; any other
//!   such flow is row `generic-value-conversions`' (G1, G2, G4; STC0036),
//!   which [`Lowerer::check_nested_generic_flow`] refuses as a defence
//!   where the rule's walk does not reach it (I-234).
//! - **Names.** Its type parameters are written by fresh names
//!   (`fresh_type_variable_name`), so that they differ from every type
//!   parameter in scope, as the contract asks; each checker type keeps one
//!   lowering (`types`' memo of its own), so every use of a type writes
//!   the same names. What is lowered under those names is lowered with
//!   memos of its own ([`Lowerer::with_named_type_parameters`]), as a
//!   declaration that renames a lifted type parameter is (`declarations`).
//! - **Calls.** A call of such a value passes the type arguments the
//!   checker resolved the call at (`CallClosure.type_args`).
//! - **Conversions.** Where the value flows to a plain function type (the
//!   type the checker reads the expression against, its contextual type,
//!   `getContextualType`, or where it has none the type of what holds the
//!   value, which TypeScript may have reduced to a plain one:
//!   `generic_conversions::slot_type`, which the rule of row
//!   `generic-value-conversions` reads too), the relation instantiates its
//!   signature in the context of the target's (`compareSignaturesRelated`'s
//!   `instantiateSignatureInContextOf`): the tree's
//!   `InstantiateFunction`, at those type arguments, of the target's type
//!   (of the signature's function type at an interface of one call
//!   signature; at the member the relation relates the value to in a union
//!   of function types, INT-048). At a generic function type whose type
//!   parameters are the value's by position, with the same bounds, the
//!   value is passed as it is (`<T>(x: T) => T` at `<U>(x: U) => U`). A
//!   branch of a conditional callee is instantiated at the call's type
//!   arguments, a cast is its operand's conversion, and the right operand
//!   of an `=` whose value is read is converted where it is written
//!   (`assignments`), INT-048. The forms of row `generic-value-conversions`
//!   (another generic type, several signatures) are the rule's (STC0036),
//!   and a value that holds a generic function inside its type flows as
//!   it is (INT-049).
//! - **Overload sets.** The value of a package's overloaded function with a
//!   generic signature is received as one of its signatures:
//!   `overload_sets`.

use rustc_hash::FxHashMap;
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, GenericParameters, Type};

use super::held_generics::{HeldGenerics, held_generics};
use super::overload_sets::function_types;
use super::script::{Lowerer, Step, Stop};
use super::types::{Lowered, Outside, Walk};
use super::variadic_uses::TypeArgumentSite;
use crate::generic_conversions::{FlowPlace, RootConversion, Walked};
use crate::prelude::{Node, SignatureId, SignatureKind, TypeData, TypeFlags, TypeId};
use crate::sources::literal_text;

/// The memos and names put aside while the type parameters of a generic
/// signature are written by their names ([`Lowerer::with_named_type_parameters`]).
struct PutAside {
    lowered_types: FxHashMap<TypeId, Result<Type, Outside>>,
    lowered_labels: FxHashMap<TypeId, Vec<crate::prelude::SymbolId>>,
    synthesized_by_type: FxHashMap<TypeId, usize>,
    /// Each type parameter named, with the name it had before.
    names: Vec<(TypeId, Option<String>)>,
}

/// Where a value of a generic function type flows, as the checker reads
/// the expression ([`Lowerer::conversion_of`]).
pub(super) enum Conversion {
    /// To no function type (`unknown`, an object type, a type parameter):
    /// the value is passed as it is, or nowhere (a callee, an operand).
    None,
    /// To a plain function type: instantiated at these type arguments, of
    /// the target's type.
    Instantiate { type_args: Vec<Type>, target: Type },
    /// To a generic function type of the same type parameters by
    /// position: the value is passed as it is.
    Same,
    /// To a function type the value is not assignable to, in a program
    /// whose error the tree is unfit to run with: a placeholder.
    Placeholder,
    /// At a flow the lowering does not recognize (D-339): refused.
    Unrecognized,
    /// To a union of function types the value fits more than once:
    /// refused (INT-047).
    Ambiguous(TypeId),
    /// To a function type that has no lowering, or a form of row
    /// `generic-value-conversions` (which its rule reports first): refused,
    /// a defence.
    Refused(TypeId),
}

impl Lowerer<'_, '_> {
    /// The generic function type of `signature`, the one call signature
    /// of a generic function type wherever it is (`structures`): its
    /// type parameters by fresh names with their bounds, and the function
    /// type of its parameters and result written by them.
    pub(super) fn lower_generic_function_type(
        &mut self,
        signature: SignatureId,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let type_parameters: Vec<TypeId> = self
            .checker
            .sig(signature)
            .type_parameters
            .iter()
            .copied()
            .collect();
        let names: Vec<String> = type_parameters
            .iter()
            .map(|parameter| self.own_type_parameter_name(*parameter))
            .collect();
        self.with_named_type_parameters(&type_parameters, &names, |lowerer| {
            let mut generics = GenericParameters {
                names: names.clone(),
                ..GenericParameters::default()
            };
            // The bounds are a level below the type, as its parameters are.
            let below = depth.saturating_add(1);
            for (parameter, name) in type_parameters.iter().zip(&names) {
                let bound = lowerer.checker.get_constraint_of_type_parameter(*parameter);
                if bound.is_some() {
                    let lowered = lowerer.lower_type_within(bound, below, walk)?;
                    generics.constraints.insert(name.clone(), lowered);
                }
                // (Its default, as a declaration's, CD-036.)
                let default = lowerer.checker.get_default_from_type_parameter(*parameter);
                if default.is_some() {
                    let lowered = lowerer.lower_type_within(default, below, walk)?;
                    generics.defaults.insert(name.clone(), lowered);
                }
            }
            lowerer.lower_function_type_with(signature, generics, depth, walk)
        })
    }

    /// The name of the type parameter `parameter` of a generic function
    /// type or a generic closure: its own where the script declares it and
    /// no other type parameter of that name, and no name given before is it
    /// (I-676, `kept_type_parameter_name`: a declaration a model reads keeps
    /// the source's `<T>(item: T) => T`, as upstream's front end writes it);
    /// else its own with a suffix no type parameter or type variable of the
    /// script has. One per type parameter, so that every lowering of a type
    /// that binds it writes it so (a generic closure's own type and its
    /// parameters' slots, each lowered with memos of its own, INT-049), as
    /// the checker's types are one; a fresh one where it is bound around
    /// the place already. (A function type lowered outside the
    /// declaration's scope and read from the memo inside it, `typeof k` in
    /// `k<T>`'s body, still writes the kept name there: its own binder,
    /// which shadows the declaration's safely; a closure's binder, which
    /// the validator holds to names not in scope, is named here.)
    pub(super) fn own_type_parameter_name(&mut self, parameter: TypeId) -> String {
        // A type parameter bound around this place already (two contextual
        // generic closures, one inside the other, share their contextual
        // signature's, `assignContextualParameterTypes`, I-231) is named
        // afresh, so that the inner binds no name in scope.
        // So is one a higher-order call's instance writes as a type around
        // this place (`higher_order`), whose name may be bound there.
        if self.renamed_type_parameters.contains_key(&parameter)
            || self
                .instance_mapping
                .iter()
                .any(|(mapped, _)| *mapped == parameter)
        {
            return self.new_type_parameter_name(parameter);
        }
        if let Some(name) = self.generic_parameter_names.get(&parameter) {
            // A kept source name (`kept_type_parameter_name`), given where
            // its declaration's scope is not around the place, is named
            // afresh where it is.
            let kept = self.kept_name_around_place(parameter, name);
            return if kept {
                self.new_type_parameter_name(parameter)
            } else {
                name.clone()
            };
        }
        let name = match self.kept_type_parameter_name(parameter) {
            Some(own) => own,
            None => self.new_type_parameter_name(parameter),
        };
        self.generic_parameter_names.insert(parameter, name.clone());
        name
    }

    /// [`Self::own_type_parameter_name`]'s own name of `parameter`, where
    /// it keeps it: the script's one type parameter declaration of the name
    /// declares it, so no other type parameter of the script (whose uses a
    /// type the lowering writes may hold, and which may be bound around the
    /// place, as a generic function's own) is written by it, and no name
    /// given before (`generated_names`: another instance of the declaration,
    /// as one bound around it in `type F<U> = <T>(x: T, u: U) => F<T>`, or
    /// a fresh name) is it. The name is then given. (A package's type
    /// parameter bound around it, an inherited method's own, may shadow the
    /// kept name, but the script's type names no package type parameter.)
    fn kept_type_parameter_name(&mut self, parameter: TypeId) -> Option<String> {
        let symbol = self.checker.ty(parameter).symbol;
        if symbol.is_nil() {
            return None;
        }
        let declaration = self.checker.sym(symbol).declarations.first().copied()?;
        // Not where its declaration's scope is around the place: a
        // function's, a method's or a class's own is written by its source
        // name in its body, so a generic closure there typed by it
        // (`const h: typeof k = (y) => y` in `k<T>`) would bind the name
        // inside its own binder (INT-142's rust review, round 3).
        if self.declared_around_place(declaration) {
            return None;
        }
        let own = literal_text(self.ast.names.text(&self.checker.sym(symbol).name));
        let declared_once = self
            .script_names()
            .declarations
            .get(&own)
            .is_some_and(|only| *only == Some(declaration));
        if !declared_once || self.generated_names.contains(&own) {
            return None;
        }
        self.generated_names.insert(own.clone());
        Some(own)
    }

    /// Whether `name`, given to `parameter`, is its source name and its
    /// declaration's scope is around the place
    /// ([`Self::declared_around_place`]).
    fn kept_name_around_place(&self, parameter: TypeId, name: &str) -> bool {
        let symbol = self.checker.ty(parameter).symbol;
        if symbol.is_nil() {
            return false;
        }
        let data = self.checker.sym(symbol);
        let Some(declaration) = data.declarations.first().copied() else {
            return false;
        };
        literal_text(self.ast.names.text(&data.name)) == name
            && self.declared_around_place(declaration)
    }

    /// Whether the type parameter `declaration`'s owner (a function, a
    /// method, a class) holds the place the lowering is at: the top-level
    /// function or class member whose body it lowers, or the class whose
    /// static field or block it lowers. Its type parameters are bound
    /// there by their source names. (A closure's own are bound around it
    /// by `renamed_type_parameters`; a function type's or a signature's,
    /// which have no body, hold no place.) The class arm is reached by no
    /// form the lowering takes yet: a class's own type parameter is a
    /// generic function type's only in its construct signature (`typeof
    /// C`, refused), and a class inside a generic function or method is
    /// refused (row `nested-classes`, EXT-001); it is kept for that row.
    fn declared_around_place(&self, declaration: Node) -> bool {
        let owner = declaration.parent(self.ast);
        let (from, to) = (owner.pos(self.ast), owner.end(self.ast));
        let holds = |place: Node| from <= place.pos(self.ast) && place.end(self.ast) <= to;
        self.current_function.is_some_and(holds)
            || self
                .class_context
                .as_ref()
                .is_some_and(|context| holds(context.declaration))
    }

    /// [`Self::own_type_parameter_name`]'s fresh name.
    fn new_type_parameter_name(&mut self, parameter: TypeId) -> String {
        let symbol = self.checker.ty(parameter).symbol;
        let own = if symbol.is_nil() {
            "T".to_string()
        } else {
            literal_text(self.ast.names.text(&self.checker.sym(symbol).name))
        };
        self.fresh_type_variable_name(&own, &rustc_hash::FxHashSet::default())
    }

    /// What `step` gives with each of `parameters` written by its name of
    /// `names`, and with memos of its own: what is lowered there names
    /// them so, which is no lowering of the same types elsewhere, and a
    /// type lowered elsewhere names them by no such name (an alias
    /// synthesized for a type that names no type parameter is the same in
    /// both, [`Lowerer::put_synthesized_aside`]).
    pub(super) fn with_named_type_parameters<R>(
        &mut self,
        parameters: &[TypeId],
        names: &[String],
        step: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let aside = PutAside {
            lowered_types: std::mem::take(&mut self.lowered_types),
            lowered_labels: std::mem::take(&mut self.lowered_labels),
            synthesized_by_type: self.put_synthesized_aside(),
            names: parameters
                .iter()
                .zip(names)
                .map(|(parameter, name)| {
                    let before = self
                        .renamed_type_parameters
                        .insert(*parameter, name.clone());
                    (*parameter, before)
                })
                .collect(),
        };
        let result = step(self);
        for (parameter, before) in aside.names.into_iter().rev() {
            match before {
                Some(name) => {
                    self.renamed_type_parameters.insert(parameter, name);
                }
                None => {
                    self.renamed_type_parameters.remove(&parameter);
                }
            }
        }
        self.lowered_types = aside.lowered_types;
        self.lowered_labels = aside.lowered_labels;
        self.take_synthesized_back(aside.synthesized_by_type);
        result
    }

    /// The expression `node`, lowered to `value` of the generic function
    /// type `ty`, where it flows: the conversion the checker makes there
    /// ([`Conversion`]).
    /// `reached` is how many levels below the current one the value's
    /// lowering entered: an `InstantiateFunction` takes the value's level
    /// and puts it a level below. `walked_since` is the mark of the value's
    /// own walk (`kept_mark`), where it is lowered here: a placeholder in
    /// its place takes back what that walk kept (a closure's side tables
    /// name no closure the tree holds then).
    pub(super) fn convert_generic_value(
        &mut self,
        node: Node,
        (value, ty): (ExprId, Type),
        reached: u32,
        walked_since: Option<usize>,
    ) -> Step<(ExprId, Type)> {
        match self.conversion_of(node, &ty)? {
            // A value passed as it is to a member of a union (a union
            // callee's argument, a write through a union receiver) reaches
            // that member's own slot, which may be a plain function type:
            // refused (D-339's fail-safe, INT-050's review, round 8).
            Conversion::None | Conversion::Same if self.reaches_union_member_slot(node) => {
                Err(self.refuse_at_union_member(node))
            }
            Conversion::None | Conversion::Same => {
                self.check_inferred_result(node, &ty)?;
                Ok((value, ty))
            }
            Conversion::Instantiate { type_args, target } => {
                self.push_instantiation(node, (value, reached), type_args, target)
            }
            Conversion::Placeholder => {
                if let Some(mark) = walked_since {
                    self.discard_since(mark);
                }
                self.expression_placeholder(node)
            }
            Conversion::Unrecognized => Err(self.refuse_unrecognized(node)),
            Conversion::Ambiguous(slot) => {
                let construct = format!(
                    "a conversion of a value of the generic function type `{}` to the union type `{}`, more than one member of which it fits",
                    self.recorded_text(node),
                    self.type_text(slot),
                );
                let note = "JavaScript passes the function itself, which the callee may call through each member it fits, at other types: the lowering converts a generic function value to one instance, and a value TypeScript instantiates at other type arguments at each member it fits has none that is what the program means until generic values run with their type arguments (row `generic-value-conversions`, owner INT-047); convert it to one member first, by a typed `const`".to_string();
                Err(self.refuse_with_note(node, &construct, note))
            }
            Conversion::Refused(slot) => {
                let construct = format!(
                    "a conversion of a value of the generic function type `{}` to the type `{}`",
                    self.recorded_text(node),
                    self.type_text(slot),
                );
                Err(self.refuse(node, &construct))
            }
        }
    }

    /// How the value of the expression `node`, of a generic function type
    /// or an overload set's (`overload_sets`), flows at its root where it
    /// is, as the rule of row `generic-value-conversions` reads it
    /// (`generic_conversions::root_conversion`).
    pub(super) fn root_conversion_of(&mut self, node: Node) -> RootConversion {
        // (An argument packed into a member of a rest parameter's union
        // flows into that member's element, where TypeScript's relation of
        // the arguments' tuple to the member instantiates it, I-412.)
        // (Taken: the call notes it again where it packs it again.)
        match self.packed_argument_slots.remove(&node) {
            Some(slot) => {
                self.checker.begin_query();
                crate::generic_conversions::root_conversion_at(
                    self.checker,
                    self.ast,
                    &mut self.argument_positions,
                    (node, slot),
                )
            }
            None => crate::generic_conversions::root_conversion(
                self.checker,
                self.ast,
                &mut self.argument_positions,
                node,
            ),
        }
    }

    /// The `InstantiateFunction` of `value`, which the expression `node`
    /// is and whose lowering entered `reached` levels below the current
    /// one, at `type_args`, of the type `target`.
    pub(super) fn push_instantiation(
        &mut self,
        node: Node,
        (value, reached): (ExprId, u32),
        type_args: Vec<Type>,
        target: Type,
    ) -> Step<(ExprId, Type)> {
        self.sink(node, reached, 1)?;
        let span = self.span(node)?;
        let id = self.push_expr(
            TypedExprKind::InstantiateFunction { value, type_args },
            span,
            target.clone(),
        )?;
        Ok((id, target))
    }

    /// Where the expression `node`, of the generic function type `ty`,
    /// flows, as the rule of row `generic-value-conversions` reads it too
    /// (`generic_conversions::root_conversion`): a branch of a conditional
    /// callee at the call's type arguments ([`Self::instance_at_call`]),
    /// the right operand of an `=` whose value is read where its write
    /// converts it (`assignments`), and any other value where the relation
    /// relates it to its slot.
    fn conversion_of(&mut self, node: Node, ty: &Type) -> Step<Conversion> {
        if let Some((type_args, instance)) = self.callee_instances.get(&node).cloned() {
            return self.instance_at_call(node, &type_args, instance);
        }
        if self.deferred_conversions.contains(&node) {
            return Ok(Conversion::None);
        }
        let root = self.root_conversion_of(node);
        // An operand TypeScript leaves out of its operator's type, or a part
        // of it, flows to no slot of that type.
        if !matches!(root, RootConversion::None) && self.is_part_of_left_out(node) {
            return Ok(Conversion::None);
        }
        match root {
            // Passed as it is, or nowhere, only at a flow the lowering
            // recognizes (D-339): at any other, refused.
            RootConversion::None => Ok(
                match crate::generic_conversions::flow_place(self.checker, self.ast, node) {
                    FlowPlace::Nowhere
                    | FlowPlace::Parts
                    | FlowPlace::Whole
                    | FlowPlace::Slot(_) => Conversion::None,
                    FlowPlace::SpreadArgument | FlowPlace::Unrecognized(_) => {
                        Conversion::Unrecognized
                    }
                },
            ),
            RootConversion::Instantiate { member, signature } => {
                let Some(source) = self.sole_call_signature(node) else {
                    return Ok(Conversion::Refused(member));
                };
                if !self.root_walk_is_clean(node) {
                    return Ok(Conversion::Refused(member));
                }
                self.instantiation(node, source, (member, signature))
            }
            RootConversion::Same { member } => {
                if !self.root_walk_is_clean(node) {
                    return Ok(Conversion::Refused(member));
                }
                self.same_bounds(node, ty, member)
            }
            // The rule reports the form at the node (STC0036), which the
            // lowering makes a placeholder before it gets here: a defence.
            RootConversion::Rejected(rejection) => Ok(Conversion::Refused(rejection.slot())),
            // A flow the checker rejected (its error): no conversion the
            // tree could hold.
            // (Where the error is reported, the value is a placeholder of
            // the tree unfit to run, and no error of the lowering's, INT-026.)
            RootConversion::Unrelated { slot } => Ok(if self.covering().has_errors() {
                Conversion::Placeholder
            } else {
                Conversion::Refused(slot)
            }),
            // A union of function types the value fits more than once: the
            // one instance it is at each (I-412), else none is what the
            // program means (INT-047).
            RootConversion::Ambiguous { slot } => self.common_instantiation(node, slot),
        }
    }

    /// That the value of the expression `node`, of the lowered type `ty`,
    /// holds no generic function type that a slot it flows to receives as
    /// a plain function type, or as a generic one of other type parameters
    /// by position, nor receives one so from the slot's side. The
    /// fail-safe default (D-339, the operator's): a value that may hold a
    /// generic function type ([`Self::may_hold_generic`], which says yes
    /// where it cannot tell) is written as it is only at a flow the
    /// lowering recognizes (`generic_conversions::flow_place`) and finds
    /// no form of the row at; at any other flow it is refused, never
    /// written as a flow that would run with no type arguments.
    ///
    /// The recognized flows: nowhere a function it holds could be called
    /// through another type (a statement, a condition, an operand of an
    /// operator that gives a number, a string or a boolean, a receiver, a
    /// callee); a composite of a contextual type, whose parts are asked
    /// each at its own slot; a spread argument's elements, one by one at
    /// their parameters and through their bounds; and a slot
    /// (`generic_conversions::slot_type`), where the tree's own types
    /// (`held_generics`, the validator's reading, so that the lowering
    /// writes no tree the validator rejects) and the rule's walk of the
    /// checker's types find no form of row `generic-value-conversions`
    /// (G1, G2), which its rule reports first where it reaches it (STC0036
    /// covers the node), and the walk was not cut short by its depth or
    /// budget, nor met a flow the checker does not relate (I-234, D-329).
    /// Each refusal is a defence, owner INT-047 (D-342).
    pub(super) fn check_nested_generic_flow(&mut self, node: Node, ty: &Type) -> Step<()> {
        // A value of plain data (no function type, nothing named or built
        // from a type parameter) holds no function to call wrongly.
        if is_plain_data(ty) {
            return Ok(());
        }
        // An operand TypeScript leaves out of its operator's type flows to no
        // slot of that type, nor does a part of it.
        if self.is_part_of_left_out(node) {
            return Ok(());
        }
        let may_hold = match self.expression_facts(node).map(|facts| facts.ty) {
            Some(own) => self.value_may_hold_generic(ty, own),
            None => self.may_hold_generic(ty),
        };
        // (As a generic value at a member of a union, above.)
        if may_hold && self.reaches_union_member_slot(node) {
            return Err(self.refuse_at_union_member(node));
        }
        let place = crate::generic_conversions::flow_place(self.checker, self.ast, node);
        // A spread argument's elements are received one by one (its
        // operand in parentheses too).
        if place == FlowPlace::SpreadArgument {
            let spread = crate::generic_conversions::spread_parent(self.ast, node);
            return match crate::generic_conversions::SpreadCall::of(self.checker, self.ast, spread)
            {
                Some(call) => self.check_spread_argument(node, &call),
                None if may_hold => Err(self.refuse_unrecognized(node)),
                None => Ok(()),
            };
        }
        let slot = match place {
            FlowPlace::Slot(slot) => Some(slot),
            // (A composite's lowered type is the tree's, which the
            // validator reads at its slot.)
            FlowPlace::Parts => crate::generic_conversions::slot_type(self.checker, self.ast, node),
            FlowPlace::Nowhere
            | FlowPlace::Whole
            | FlowPlace::SpreadArgument
            | FlowPlace::Unrecognized(_) => None,
        };
        let bounded = crate::generic_conversions::argument_bounds(
            self.checker,
            self.ast,
            &mut self.rule_memo,
            node,
        )
        .map(|through| through.bounded);
        // A defence: a value of an object type of a generic call signature
        // beside properties (an interface, no generic function type the
        // rule's root reads) at a slot, or through a bound, of plain call
        // signatures only is called there with no type arguments (INT-050's
        // review, round 12; owner INT-047).
        if let Some(own) = crate::generic_conversions::value_type_of(self.checker, self.ast, node)
            && !crate::generic_conversions::is_generic_function_type(self.checker, own)
            && crate::generic_conversions::has_generic_call_signature(self.checker, own)
        {
            for receiving in [slot, bounded].into_iter().flatten() {
                if crate::generic_conversions::has_plain_call_signatures_only(
                    self.checker,
                    receiving,
                ) {
                    return Err(self.refuse_unconverted(node, receiving));
                }
            }
        }
        let holds_function = submilli_front_end::type_size::any_node(ty, &|part| {
            matches!(part, Type::Function { .. })
        });
        // Whether a slot's lowered type may hold a generic function type,
        // which it may pass into a plain parameter of the value's, whatever
        // the value's own type is (an interface's too).
        let mut slot_may_hold = false;
        self.check_inferred_result(node, ty)?;
        for slot in [slot, bounded].into_iter().flatten() {
            let lowered = match self.lower_type(slot) {
                Ok(Some(lowered)) => lowered,
                // A slot of no lowering is that place's refusal.
                Ok(None) => continue,
                // A slot past the type limits (a bounded type only this
                // check builds may be): the rule's walk of the checker's
                // types decides.
                Err(_) => {
                    slot_may_hold = true;
                    continue;
                }
            };
            if holds_function && held_generics(ty, &lowered) != HeldGenerics::Converted {
                return Err(self.refuse_unconverted(node, slot));
            }
            slot_may_hold = slot_may_hold || self.value_may_hold_generic(&lowered, slot);
        }
        if !slot_may_hold && !may_hold {
            return Ok(());
        }
        // The rule's walk, which reads the checker's types (an interface's
        // members too): clean only at a recognized flow it walked or knows
        // clean; a form it found is refused (STC0036 covers that one), as
        // an undecided one is.
        let has_errors = self.covering().has_errors();
        let walked = crate::generic_conversions::flow_outcome(
            self.checker,
            self.ast,
            &mut self.rule_memo,
            (node, has_errors),
        );
        match walked {
            Walked::Clean => Ok(()),
            Walked::Found(rejection) => Err(self.refuse_unconverted(node, rejection.slot())),
            Walked::Cut => Err(match slot.or(bounded) {
                Some(slot) => self.refuse_unconverted(node, slot),
                None => self.refuse_unrecognized(node),
            }),
        }
    }

    /// That the value of `node`, of the lowered type `ty`, where a function
    /// that declares no result returns it, holds no generic function type
    /// that the function's inferred result holds as a plain one: TypeScript
    /// reduces the result to another returned value's plain function type,
    /// whatever the context of a call in place asks (`(() => { … })()`,
    /// whose contextual type is the value's slot).
    fn check_inferred_result(&mut self, node: Node, ty: &Type) -> Step<()> {
        let result = crate::generic_conversions::inferred_result_of(self.checker, self.ast, node);
        if let Some(result) = result
            && let Ok(Some(lowered)) = self.lower_type(result)
            && held_generics(ty, &lowered) != HeldGenerics::Converted
        {
            return Err(self.refuse_unconverted(node, result));
        }
        Ok(())
    }

    /// The refusal at `node` of a value that may hold a generic function
    /// type at a flow the lowering does not recognize (D-339): the flow is
    /// named by the kind of the expression or statement it flows into.
    fn refuse_unrecognized(&mut self, node: Node) -> Stop {
        let mut parent = node.parent(self.ast);
        while crate::generic_conversions::is_value_wrapper(self.ast, parent) {
            parent = parent.parent(self.ast);
        }
        let construct = format!(
            "a value of the type `{}`, which may hold a generic function, flowing into {}",
            self.recorded_text(node),
            super::kind_phrase(parent.kind(self.ast)),
        );
        self.refuse(node, &construct)
    }

    /// Whether every value of the checker's type `t` is a primitive: its
    /// base constraint (`t` itself where it has none), or each member of
    /// it, is a primitive type. No instance of such a type holds a
    /// function (`T["w"] | 5` of a `T extends { w: number }`, I-429).
    pub(super) fn is_primitive_bounded(&mut self, t: TypeId) -> bool {
        let bound = self.checker.get_base_constraint_of_type(t);
        let bound = if bound.is_nil() { t } else { bound };
        let members = match &self.checker.ty(bound).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![bound],
        };
        members.iter().all(|member| {
            let flags = self.checker.ty(*member).flags;
            flags.intersects(TypeFlags::PRIMITIVE)
                && !flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE)
        })
    }

    /// Whether the lowered type `ty` may hold a generic function type, the
    /// fail-safe way (D-339): yes for a generic function type, a type
    /// parameter's value or a type built from one (whose bound or instance
    /// may), a back-edge to an alias the type does not hold, and any form
    /// not listed; for an interface or a class of the script or of a
    /// caller's package, whether its instance may
    /// (`generic_conversions::may_hold_generic`; one of no known instance
    /// may); for one of the runtime's own (the prelude, a `submilli:`
    /// module), whether its type arguments may (its own generic methods'
    /// type arguments are the host's, unobservable at the pin, I-234); no for
    /// plain data, a plain function type and structures of no part that
    /// may.
    pub(super) fn may_hold_generic(&mut self, ty: &Type) -> bool {
        let mut named: Vec<Type> = Vec::new();
        let mut aliases: Vec<&submilli_front_end::MangledName> = Vec::new();
        let mut back_edges: Vec<&submilli_front_end::MangledName> = Vec::new();
        let mut pending = vec![ty];
        while let Some(part) = pending.pop() {
            let undecided = match part {
                Type::Function { generics, .. } => !generics.is_empty(),
                // An interface or a class of the script or of a caller's
                // package, whose members a script's value may fill with a
                // generic function (`const h: pkg.Handler = { run: load }`):
                // its instance's, by the checker (round 14). One of the
                // runtime's own (the prelude, a `submilli:` module) holds a
                // script's generic function only through its type
                // arguments, its children here: its own generic methods'
                // type arguments are the host's, unobservable at the pin
                // (I-234).
                Type::InterfaceRef { mangled, .. } | Type::ClassRef { mangled, .. }
                    if !submilli_front_end::mangle::is_builtin(mangled) =>
                {
                    named.push(part.clone());
                    false
                }
                Type::Alias { mangled, .. } => {
                    aliases.push(mangled);
                    false
                }
                Type::AliasRef { mangled, .. } => {
                    back_edges.push(mangled);
                    false
                }
                Type::Number
                | Type::NumberLiteral(_)
                | Type::BigInt
                | Type::BigIntLiteral(_)
                | Type::String
                | Type::StringLiteral(_)
                | Type::TemplateLiteral { .. }
                | Type::Boolean
                | Type::BooleanLiteral(_)
                | Type::Null
                | Type::Undefined
                | Type::Void
                | Type::Unknown
                | Type::Error
                | Type::Never
                | Type::NonPrimitive
                | Type::KeyOf(_)
                | Type::NumberEnum { .. }
                | Type::StringEnum { .. }
                | Type::Object { .. }
                | Type::Array(_)
                | Type::Tuple(_)
                | Type::Readonly(_)
                | Type::Refined { .. }
                | Type::InterfaceRef { .. }
                | Type::ClassRef { .. }
                | Type::Union(_)
                | Type::Intersection(_) => false,
                // A type parameter's value, a type built from one, and any
                // other form: its bound or instance may (the checker's,
                // which the walk reads).
                _ => true,
            };
            if undecided {
                return true;
            }
            submilli_front_end::type_size::for_each_child(part, |child| pending.push(child));
        }
        if back_edges.iter().any(|edge| !aliases.contains(edge)) {
            return true;
        }
        for reference in named {
            let Some(instance) = self.instance_of(&reference) else {
                return true;
            };
            if crate::generic_conversions::may_hold_generic(
                self.checker,
                self.ast,
                &mut self.rule_memo,
                instance,
            ) {
                return true;
            }
        }
        false
    }

    /// Whether a value of the checker's type `t`, lowered as `ty`, may hold a
    /// generic function type ([`Self::may_hold_generic`]): of an intersection
    /// with a generic mapped type (`Partial<T> & { x: number }`), by the
    /// members TypeScript knows, as of an object type of these.
    pub(super) fn value_may_hold_generic(&mut self, ty: &Type, t: TypeId) -> bool {
        if !self.may_hold_generic(ty) {
            return false;
        }
        if !super::elements::holds_mapped_intersection(ty) {
            return true;
        }
        match self.lower_by_members(t) {
            Ok(Some(known)) => self.may_hold_generic(&known),
            Ok(None) | Err(_) => true,
        }
    }

    /// Whether the rule's walk of the generic value `node`'s parameters and
    /// result at its slot found no form of the row and was not cut short
    /// (`generic_conversions::root_outcome`): one its walk could not decide
    /// past its depth or budget is refused (D-330), as a found one is
    /// (STC0036 covers that one).
    fn root_walk_is_clean(&mut self, node: Node) -> bool {
        crate::generic_conversions::root_outcome(self.checker, self.ast, &mut self.rule_memo, node)
            == Walked::Clean
    }

    /// Whether the value of the expression `node` (in parentheses or not)
    /// reaches a member of a union whose own slot no tree type names: an
    /// argument of a callee of a union type (called through its union
    /// signature, `callees`), or the value of an `=` to a property or an
    /// element of a receiver of a union type (written through the union of
    /// its members' fields).
    pub(super) fn reaches_union_member_slot(&mut self, node: Node) -> bool {
        use crate::prelude::SyntaxKind;
        let ast = self.ast;
        let mut at = node;
        let mut parent = at.parent(ast);
        while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            at = parent;
            parent = at.parent(ast);
        }
        // A call or a `new` resolves its signatures against its callee's
        // type with no `null` or `undefined` (`checkNonNullExpression`'s
        // `getNonNullableType`, which reports TS2721 to TS2723 where it
        // strips one): the callee its fix
        // calls (`f!(t)`, `(x?.h.at!)(t)`, I-455, I-483).
        let called = matches!(
            parent.kind(ast),
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
        );
        let receiver = match parent.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                if !parent.arguments(ast).iter().any(|argument| argument == at) {
                    return false;
                }
                parent.expression(ast)
            }
            SyntaxKind::BinaryExpression
                if parent.right(ast) == at
                    && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
            {
                let target = super::expressions::skip_parentheses(ast, parent.left(ast));
                if !matches!(
                    target.kind(ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                ) {
                    return false;
                }
                target.expression(ast)
            }
            _ => return false,
        };
        let receiver = super::expressions::skip_parentheses(ast, receiver);
        // `super(…)` calls the one constructor of the class's base.
        if receiver.kind(ast) == SyntaxKind::SuperKeyword {
            return false;
        }
        let Some(ty) = self.expression_facts(receiver).map(|facts| facts.ty) else {
            // A defence: an unrecorded receiver may be anything.
            return true;
        };
        let ty = if called {
            self.checker.get_non_nullable_type(ty)
        } else {
            ty
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        self.checker
            .ty(apparent)
            .flags
            .intersects(crate::prelude::TypeFlags::UNION)
    }

    /// The refusal at `node` of its value, which may hold a generic
    /// function, at a member of a union ([`Self::reaches_union_member_slot`]).
    fn refuse_at_union_member(&mut self, node: Node) -> Stop {
        let construct = format!(
            "a value of the type `{}`, which may hold a generic function, passed to a member of a union",
            self.recorded_text(node),
        );
        self.refuse(node, &construct)
    }

    /// The refusal at `node` of its value at the type `slot`.
    pub(super) fn refuse_unconverted(&mut self, node: Node, slot: TypeId) -> super::script::Stop {
        let construct = format!(
            "a value of the type `{}` used as `{}`",
            self.recorded_text(node),
            self.type_text(slot),
        );
        self.refuse(node, &construct)
    }

    /// [`Self::check_nested_generic_flow`] of the operand `node` of the
    /// spread argument of `call`: each element, at the parameter of its
    /// position and through its bounds (`generic_conversions::SpreadCall`).
    fn check_spread_argument(
        &mut self,
        node: Node,
        call: &crate::generic_conversions::SpreadCall,
    ) -> Step<()> {
        let read = crate::generic_conversions::spread_bounds_to_read(
            self.checker,
            self.ast,
            &mut self.rule_memo,
            call,
        );
        let flows = call.flows(self.checker, self.ast, &mut self.argument_positions, &read);
        // (A spread whose elements have no place the lowering knows is no
        // flow it recognizes, D-339.)
        if flows.is_empty() {
            return Err(self.refuse_unrecognized(node));
        }
        for flow in flows {
            // (A type past the type limits, a bounded one only this check
            // builds, is left to the rule's walk of the checker's types.)
            let element = self.lower_type(flow.element).ok().flatten();
            let slots = [Some(flow.slot), flow.through.map(|through| through.bounded)];
            for slot in slots.into_iter().flatten() {
                let lowered = self.lower_type(slot).ok().flatten();
                let walked = crate::generic_conversions::pair_outcome(
                    self.checker,
                    self.ast,
                    &mut self.rule_memo,
                    (flow.element, slot),
                );
                let held = match (&element, &lowered) {
                    (Some(element), Some(lowered)) => held_generics(element, lowered),
                    _ => HeldGenerics::Converted,
                };
                if held != HeldGenerics::Converted || walked != Walked::Clean {
                    return Err(self.refuse_unconverted(node, slot));
                }
            }
        }
        Ok(())
    }

    /// The cast `node` (`x as F`, `<F>x`) of a value of a generic function
    /// type to a function type it converts to (INT-048): the value
    /// converted there, as at any other conversion (the cast's operand
    /// flows to the cast's type, its contextual type, `getContextualType`;
    /// upstream's front end lowers it so too): `InstantiateFunction` at
    /// the type arguments the relation instantiates it at, or the value
    /// itself at a generic type of its type parameters by position. A cast
    /// whose instance is not of the cast's type (a cast to a function type
    /// the value does not fit, which TypeScript's comparability admits, or
    /// to a type that is no function type, `unknown`), is a generic value
    /// used as a type it is not converted to: refused as such a flow is
    /// (`refuse_unconverted`, row `generic-value-conversions`). Any other
    /// cast is `casts`' (INT-023).
    pub(super) fn lower_generic_value_cast(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let ast = self.ast;
        let written = node.expression(ast);
        let operand = super::expressions::skip_parentheses(ast, written);
        let cast = self.expression_facts(node).map(|facts| facts.ty);
        let Some(cast) = cast.filter(|_| self.is_generic_value(operand)) else {
            return Err(self.refuse_syntax_kind(node));
        };
        let fits = match crate::generic_conversions::root_conversion(
            self.checker,
            ast,
            &mut self.argument_positions,
            operand,
        ) {
            RootConversion::Instantiate { member, signature } if member == cast => {
                match self.sole_call_signature(operand) {
                    Some(source) => {
                        let instance = self.checker.instantiate_signature_in_context_of(
                            source,
                            signature,
                            crate::prelude::InferenceContextId::NIL,
                            None,
                        );
                        let instance = self.checker.get_or_create_type_from_signature(instance);
                        self.checker.is_type_assignable_to(instance, cast)
                    }
                    None => false,
                }
            }
            RootConversion::Same { member } => member == cast,
            // The rule's form (STC0036 at the operand): the operand's own
            // lowering is covered, and the cast reports nothing beside it.
            // Any other (a cast to a type the value is not assignable to,
            // which comparability admits, or to a union it fits more than
            // once) is refused below.
            RootConversion::Rejected(_) => return self.lower_expression(written),
            RootConversion::None
            | RootConversion::Instantiate { .. }
            | RootConversion::Unrelated { .. }
            | RootConversion::Ambiguous { .. } => false,
        };
        if !fits {
            return Err(self.refuse_unconverted(operand, cast));
        }
        self.lower_expression(written)
    }

    /// The instantiation expression `node` (`id<number>`, I-360) read as a
    /// value: its expression, a value of a generic function type, passed as
    /// it is (no conversion of its own) to `InstantiateFunction` at the
    /// type arguments TypeScript instantiated its signature at
    /// (`getInstantiationExpressionType`: the one call signature of the
    /// checker's type of `node`, an instance of the expression's, defaults
    /// filled in), of that type. The expression is a level below. Any
    /// other (a class, a value of several signatures, a method read as a
    /// value, refused as its read is) is refused.
    pub(super) fn lower_instantiation_expression(
        &mut self,
        node: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let inner = super::expressions::skip_parentheses(ast, node.expression(ast));
        // (Of a value that may be `undefined`, the instance it holds where
        // it holds a function, I-395.)
        let instantiated = self.expression_facts(node).map(|facts| facts.ty);
        let instance = instantiated.map(|ty| self.present_type(ty));
        let inner_ty = self.expression_facts(inner).map(|facts| facts.ty);
        self.refuse_ruled_instantiation(node, inner_ty)?;
        // (Of an overloaded function, each signature that takes the type
        // arguments is instantiated: the implementation's are those of the
        // one of most type parameters, CD-035.)
        let overloaded = inner_ty.is_some_and(|ty| {
            let present = self.present_value(ty);
            crate::generic_conversions::is_generic_overload_set(self.checker, self.ast, present)
        });
        let type_arguments = instance.and_then(|ty| {
            let signatures = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
            let constructs = self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CONSTRUCT);
            if !constructs.is_empty() || (signatures.len() > 1 && !overloaded) {
                return None;
            }
            signatures
                .iter()
                .filter_map(|signature| self.checker.resolved_type_arguments(*signature))
                .max_by_key(|arguments| arguments.len())
        });
        // A value of a type parameter whose base constraint is a generic
        // function type (`h<number>` of an `h: F`, `F extends typeof id`)
        // is instantiated through that constraint, which TypeScript
        // instantiates in its place (`getInstantiatedTypePart`), and read
        // through it as a type parameter's value through its bound (I-414).
        let bounded = inner_ty.and_then(|ty| self.generic_function_bounded(ty));
        let generic = bounded.is_some()
            || overloaded
            || inner_ty.is_some_and(|ty| {
                let present = self.present_value(ty);
                self.is_generic_function_type(present)
            });
        // (`null`, `undefined` and `void` are each kept as they are where
        // the value is absent, I-414.)
        let nullable = inner_ty.is_some_and(|ty| self.present_value(ty) != ty);
        let (Some(type_arguments), Some(instance), true) = (type_arguments, instance, generic)
        else {
            // An error the checker reported in it (its type arguments' bound
            // or count, TS2344, TS2635) covers it (INT-026).
            if self.covering().is_within(self.span(node)?) {
                return Err(Stop::Covered);
            }
            // (A class's value is row `class-values`', EXT-001: its read's
            // refusal.)
            self.lower_expression(inner)?;
            let construct = format!(
                "an instantiation expression of a value of type `{}`",
                self.recorded_text(inner)
            );
            let note = self.instantiation_refusal_note(inner_ty);
            return Err(self.refuse_with_note(node, &construct, note.to_string()));
        };
        // A generic call signature of an interface (`h<string>` of an `h:
        // Gen`, `interface Gen { <T>(x: T): T }`, or of a type parameter
        // bound by one), which the tree holds as the interface, is the value
        // viewed as that signature's function type (a `Cast` with no check,
        // as its call is: `callees`' `signature_view`), which is
        // instantiated (I-470); of any other type the tree writes as no
        // function type, refused.
        let generic_type = match (bounded, inner_ty) {
            (Some(bound), _) => Some(bound),
            (None, Some(ty)) => Some(self.present_value(ty)),
            (None, None) => None,
        };
        let mut signature_view = None;
        if let Some(generic_type) = generic_type {
            let lowered = self.lower_type_at(generic_type, inner)?;
            if !matches!(lowered.peel(), Type::Function { .. }) && !overloaded {
                let signatures = self
                    .checker
                    .get_signatures_of_type(generic_type, SignatureKind::CALL);
                let signature = match signatures.len() {
                    1 => signatures.first().copied(),
                    _ => None,
                };
                signature_view = self
                    .interface_call_signature(&lowered, signature)
                    .map(|(_, signature)| signature);
                if signature_view.is_none() {
                    if self.covering().is_within(self.span(node)?) {
                        return Err(Stop::Covered);
                    }
                    // (A defence: a generic function type the tree writes
                    // as no function type is an interface's.)
                    return Err(self.refuse_kind(node));
                }
            }
        }
        let target = self.recorded_type(node)?;
        // The expression flows to the instantiation, which converts it.
        let deferred = self.deferred_conversions.insert(inner);
        let lowered = if nullable {
            let instance = self.lower_type_at(instance, node);
            instance.and_then(|instance| {
                self.lower_held_present(node, inner, target, |lowerer| {
                    lowerer.instantiate_held(
                        node,
                        inner,
                        (&type_arguments, bounded, signature_view),
                        instance,
                    )
                })
            })
        } else {
            // Each view is a level of the tree above the value.
            let value =
                self.below(
                    inner,
                    u32::from(signature_view.is_some()),
                    |lowerer| match bounded {
                        Some(bound) => {
                            lowerer.enter(inner)?;
                            let viewed = lowerer.lower_view_through(inner, bound);
                            lowerer.leave();
                            viewed
                        }
                        None => lowerer.lower_expression(inner),
                    },
                );
            let value = value.and_then(|value| match signature_view {
                Some(signature) => self.interface_signature_value(node, inner, value, signature),
                None => Ok(value),
            });
            value.and_then(|(value, value_ty)| {
                let kind =
                    self.instantiation_of(node, (value, &value_ty), &type_arguments, &target)?;
                Ok((kind, target))
            })
        };
        if deferred {
            self.deferred_conversions.remove(&inner);
        }
        lowered
    }

    /// The instance of the held value of `inner` (a generic function value
    /// that may be `undefined`, [`Self::lower_instantiation_expression`])
    /// where it holds one, at the current level: `InstantiateFunction` of
    /// its held read (`chains`' `chain_hole_read`, a level below) at
    /// `type_arguments`, of the type `instance`.
    fn instantiate_held(
        &mut self,
        node: Node,
        inner: Node,
        (type_arguments, bounded, signature_view): (&[TypeId], Option<TypeId>, Option<SignatureId>),
        instance: Type,
    ) -> Step<(ExprId, Type)> {
        // The read is below the instance; a view through a type parameter's
        // bound, and one of an interface as its call signature, are each a
        // level between them.
        let between =
            u32::from(bounded.is_some()).saturating_add(u32::from(signature_view.is_some()));
        self.enter(node)?;
        let read = self.below(node, between, |lowerer| Ok(lowerer.chain_hole_read(inner)));
        let viewed = read.and_then(|read| {
            // A defence: the value is held while its present branch is
            // built.
            let Some(read) = read else {
                return Err(self.refuse_kind(node));
            };
            let (value, value_ty) = read?;
            match bounded {
                Some(bound) => {
                    let refined = self.refined_by(inner, bound, value_ty)?;
                    let span = self.span(inner)?;
                    let cast = self.push_expr(
                        TypedExprKind::Cast {
                            value,
                            target_ty: refined.clone(),
                            check: None,
                        },
                        span,
                        refined.clone(),
                    )?;
                    Ok((cast, refined))
                }
                None => Ok((value, value_ty)),
            }
        });
        let viewed = viewed.and_then(|value| match signature_view {
            Some(signature) => self.interface_signature_value(node, inner, value, signature),
            None => Ok(value),
        });
        self.leave();
        let (value, value_ty) = viewed?;
        let kind = self.instantiation_of(node, (value, &value_ty), type_arguments, &instance)?;
        let span = self.span(node)?;
        let id = self.push_expr(kind, span, instance.clone())?;
        Ok((id, instance))
    }

    /// The value `value` of `inner`, of an interface whose call signature
    /// `signature` is generic, viewed as that signature's function type
    /// (a `Cast` with no check, as `callees`' `signature_view`
    /// views it for its call), at the current level: the value is the
    /// function the interface describes, which the instantiation
    /// expression `node` instantiates.
    fn interface_signature_value(
        &mut self,
        node: Node,
        inner: Node,
        (value, _): (ExprId, Type),
        signature: SignatureId,
    ) -> Step<(ExprId, Type)> {
        // A defence: a generic call signature lowers to a generic function
        // type.
        let Some(function) = self.lower_generic_signature_type(signature, node)? else {
            return Err(self.refuse_kind(node));
        };
        let span = self.span(inner)?;
        let view = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: function.clone(),
                check: None,
            },
            span,
            function.clone(),
        )?;
        Ok((view, function))
    }

    /// `InstantiateFunction` of `value`, of the generic function type
    /// `value_ty`, at the lowered `type_arguments` (each with its runtime
    /// test), of the plain function type `target`, or of an overload set's of
    /// plain ones. A defence: TypeScript instantiates a generic function
    /// type's own type parameters, all of them, into a plain function type.
    fn instantiation_of(
        &mut self,
        node: Node,
        (value, value_ty): (ExprId, &Type),
        type_arguments: &[TypeId],
        target: &Type,
    ) -> Step<TypedExprKind> {
        let takes = |signature: &Type| matches!(signature, Type::Function { generics, .. } if !generics.is_empty() && generics.len() == type_arguments.len());
        let generic = function_types(value_ty).iter().any(takes);
        let targets = function_types(target);
        let plain = !targets.is_empty() && !targets.iter().any(Type::is_generic_function);
        if !generic || !plain {
            return Err(self.refuse_kind(node));
        }
        if let Some(source) = self.sole_call_signature(node) {
            self.refuse_rest_element_arguments(
                node,
                source,
                type_arguments,
                TypeArgumentSite::Instance,
            )?;
        }
        let span = self.span(node)?;
        let mut type_args = Vec::with_capacity(type_arguments.len());
        for argument in type_arguments {
            let lowered = self.lower_type_at(*argument, node)?;
            self.type_argument_in_scope(node, *argument, &lowered)?;
            self.record_runtime_type_test(&lowered, span)?;
            type_args.push(lowered);
        }
        Ok(TypedExprKind::InstantiateFunction { value, type_args })
    }

    /// Whether the checker's type of the expression `node` (in parentheses
    /// or not) is a generic function type.
    pub(super) fn is_generic_value(&mut self, node: Node) -> bool {
        let node = super::expressions::skip_parentheses(self.ast, node);
        self.expression_facts(node)
            .map(|facts| facts.ty)
            .is_some_and(|ty| self.is_generic_function_type(ty))
    }

    /// The conversion of a branch `node` of a conditional callee, of a
    /// generic function type, at the type arguments `type_args` of the
    /// call (`callees::conditional_callee`): `InstantiateFunction` of the
    /// checker's instance `instance` of its signature at them.
    fn instance_at_call(
        &mut self,
        node: Node,
        type_args: &[TypeId],
        instance: TypeId,
    ) -> Step<Conversion> {
        let target = self.lower_type_at(instance, node)?;
        if !matches!(target.peel(), Type::Function { generics, .. } if generics.is_empty()) {
            return Ok(Conversion::Refused(instance));
        }
        if let Some(source) = self.sole_call_signature(node) {
            self.refuse_rest_element_arguments(
                node,
                source,
                type_args,
                TypeArgumentSite::Instance,
            )?;
        }
        let span = self.span(node)?;
        let mut lowered_args = Vec::with_capacity(type_args.len());
        for argument in type_args {
            let lowered = self.lower_type_at(*argument, node)?;
            self.type_argument_in_scope(node, *argument, &lowered)?;
            self.record_runtime_type_test(&lowered, span)?;
            lowered_args.push(lowered);
        }
        Ok(Conversion::Instantiate {
            type_args: lowered_args,
            target,
        })
    }

    /// Whether the checker's type `t` is a generic function type: of one
    /// call signature with type parameters, and nothing else (`structures`,
    /// `generic_conversions::is_generic_function_type`).
    fn is_generic_function_type(&mut self, t: TypeId) -> bool {
        self.generic_function_types.contains(&t)
            || crate::generic_conversions::is_generic_function_type(self.checker, t)
    }

    /// The operand of the instantiation expression `node` (with no
    /// parentheses) where the checker instantiated nothing of it, which
    /// JavaScript erases: an error at its type arguments (their count or
    /// bounds, `getInstantiationExpressionType`'s TS2635, TS2558, TS2344)
    /// leaves its type the operand's own (no signature instantiated) or an
    /// instance of no member (no signature takes the arguments' count), of
    /// a union each member so, and its value is the operand's (I-521).
    /// `None` for any other, and for one an error is reported in, whose
    /// placeholder is the walk's (INT-026): that error covers it, so an
    /// operand found is a defence.
    pub(super) fn uninstantiated_operand(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        if node.kind(ast) != crate::prelude::SyntaxKind::ExpressionWithTypeArguments {
            return None;
        }
        // (A span that does not fit its file is no step here: the
        // expression's own route takes the same span and propagates its
        // failure.)
        if self
            .span(node)
            .map_or(true, |span| self.covering().is_within(span))
        {
            return None;
        }
        let inner = super::expressions::skip_parentheses(ast, node.expression(ast));
        let operand = self.expression_facts(inner)?.ty;
        let instance = self.expression_facts(node)?.ty;
        // (Of a union, member by member, as `getInstantiatedType` maps it:
        // each the operand's own member or an object of no member.)
        let members = |lowerer: &Self, t: TypeId| -> Vec<TypeId> {
            match &lowerer.checker.ty(t).data {
                TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
                _ => vec![t],
            }
        };
        let own: rustc_hash::FxHashSet<TypeId> = members(self, operand).into_iter().collect();
        let nothing = instance == operand
            || members(self, instance).into_iter().all(|member| {
                own.contains(&member)
                    || (self.checker.ty(member).flags.intersects(TypeFlags::OBJECT)
                        && self
                            .checker
                            .get_signatures_of_type(member, SignatureKind::CALL)
                            .is_empty()
                        && self
                            .checker
                            .get_signatures_of_type(member, SignatureKind::CONSTRUCT)
                            .is_empty()
                        && self.checker.get_properties_of_type(member).is_empty())
            });
        nothing.then_some(inner)
    }

    /// The note of an instantiation expression's refusal, of a value of the
    /// checker's type `inner_ty`: a union of generic function types is
    /// EXT-001's (CD-033, rejected for now, D-537); a type parameter's or
    /// an indexed access's value of another bound (a generic function type
    /// beside other values), and an interface's generic call signature
    /// beside other members, wait for INT-101 (I-517); any other is a
    /// class's value (row `class-values`, EXT-001).
    fn instantiation_refusal_note(&mut self, inner_ty: Option<TypeId>) -> &'static str {
        let Some(ty) = inner_ty else {
            return CLASS_VALUE_NOTE;
        };
        let present = self.present_value(ty);
        let parameter = self
            .checker
            .ty(present)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
            || self.is_bounded_indexed_access(present)
            || self.non_nullable_generic_constraint(present).is_some()
            || self.is_generic_intersection(present);
        // (An interface whose generic call signature is beside other
        // members.)
        let interface = !self.is_generic_function_type(present)
            && crate::generic_conversions::has_generic_call_signature(self.checker, present)
            && self
                .checker
                .get_signatures_of_type(present, SignatureKind::CONSTRUCT)
                .is_empty();
        let bound = self.checker.get_base_constraint_of_type(present);
        let union_of_generics = !bound.is_nil()
            && match &self.checker.ty(bound).data {
                crate::prelude::TypeData::Union(union) => {
                    // (Two generic function types at least, the others
                    // absent values.)
                    let members = union.union_or_intersection.types.to_vec();
                    let mut generics = 0usize;
                    let mut others = false;
                    for member in members {
                        if self.is_generic_function_type(member) {
                            generics = generics.saturating_add(1);
                        } else if !self.checker.maybe_type_of_kind(
                            member,
                            TypeFlags::NULL | TypeFlags::UNDEFINED | TypeFlags::VOID,
                        ) {
                            others = true;
                        }
                    }
                    generics > 1 && !others
                }
                _ => false,
            };
        // (A bound that may be `void`: `void & {}` beside the function.)
        let void_bound = !bound.is_nil() && self.checker.maybe_type_of_kind(bound, TypeFlags::VOID);
        if union_of_generics {
            "an instantiation expression is lowered of a value of one generic call signature; of a union of generic function types, which TypeScript instantiates member by member, the contract has no instantiation (CD-033, rejected for now, D-537: owner EXT-001, I-414)"
        } else if parameter && void_bound {
            "an instantiation expression is lowered of a value of one generic call signature, or of a type parameter or an indexed access whose bound is one; of a bound that may be `void` (`F extends typeof id | void`), whose value may be any value (a `void` function's result), TypeScript's instance keeps the value beside the function, which needs a run-time test of its kind (owner INT-101, I-520; row `void-position`, O-07, rejects a union written with `void` in `submilli` mode)"
        } else if parameter {
            "an instantiation expression is lowered of a value of one generic call signature, or of a type parameter or an indexed access whose bound is one; of a bound that holds a generic function type beside values of other types (`F extends typeof id | number`), which TypeScript instantiates member by member, of a value made non-nullable twice (`NonNullable<NonNullable<F>>`), or of a generic intersection beside an object type (`F & Gen`), which TypeScript instantiates part by part, it is not built yet (owner INT-101, I-517)"
        } else if interface {
            "an instantiation expression is lowered of a value of one generic call signature; of an interface whose generic call signature is beside other members (`{ <T>(x: T): T; tag: number }`), TypeScript's instance is an object of the signature instantiated and of those members, a type the lowering writes none of (owner INT-101, I-517)"
        } else {
            CLASS_VALUE_NOTE
        }
    }

    /// The base constraint, a generic function type, through which an
    /// instantiation expression instantiates the value of the checker's
    /// type `ty`, less `null` and `undefined`, where that is a type
    /// parameter's value (`F` of an `F | undefined`, `F extends typeof id`)
    /// or one made non-nullable (`NonNullable<F>`, `F & {}`), or a generic
    /// indexed access (or one made non-nullable, `{ a: F }[K] & {}`), as
    /// TypeScript's `getInstantiatedTypePart` instantiates the constraint
    /// in its place (I-470). `None` for any other: a bound that may be
    /// `void` keeps a `void & {}` beside the function (TypeScript's instance
    /// is `((x: number) => number) | (void & {})`), whose value may be any
    /// value (I-520).
    fn generic_function_bounded(&mut self, ty: TypeId) -> Option<TypeId> {
        let present = self.present_value(ty);
        // (Of a bound that may be `null`, `F extends typeof id | null`, the
        // value made non-nullable is `F & {}`, the prelude's
        // `NonNullable<F>`, whose base constraint is the bound's present
        // part.)
        // (A generic indexed access, `o[k]` of a `P[K]`, and one made
        // non-nullable, are read through their base constraint as a type
        // parameter's value, I-470.)
        let parameter = self
            .checker
            .ty(present)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
            || self.is_bounded_indexed_access(present)
            || self.is_generic_intersection(present);
        if !parameter && self.non_nullable_generic_constraint(present).is_none() {
            return None;
        }
        let constraint = self.checker.get_base_constraint_of_type(present);
        if constraint.is_nil() {
            return None;
        }
        if !self.is_generic_function_type(constraint) {
            return None;
        }
        // Only a value the tree holds at the type parameter itself, at the
        // prelude's `NonNullable` of it or its intersection with `{}`, or at
        // a generic indexed access (`o[k]` of an `o: { a: F | null }`, `K
        // extends "a"`), is viewed so (the validator's
        // `instantiated_parameter` and `instantiated_access`): any other
        // generic value is refused.
        match self.lower_type(present) {
            Ok(Some(lowered))
                if super::validate::instantiated_parameter(&lowered).is_some()
                    || super::validate::instantiated_access(&lowered) =>
            {
                Some(constraint)
            }
            _ => None,
        }
    }

    /// The checker's type of a value of the checker's type `ty` where it
    /// is present: `ty` less `null` and `undefined` (`getNonNullableType`),
    /// or `ty` itself where it is a type parameter's value made
    /// non-nullable already (`NonNullable<F>`, `F & {}`), which the checker
    /// would wrap again where the bound may be `void`.
    fn present_value(&mut self, ty: TypeId) -> TypeId {
        if self.non_nullable_generic_constraint(ty).is_some() {
            return ty;
        }
        self.present_type(ty)
    }

    /// Whether the checker's type `t` is an object type of one call
    /// signature and no construct signature that the lowering writes as no
    /// function type: an interface's (`interface NumFn { (x: number):
    /// number }`, with optional members or not), which holds a function of
    /// that signature as a closure's value is held there.
    fn is_call_signature_interface(&mut self, t: TypeId) -> bool {
        let apparent = self.checker.get_apparent_type(t);
        self.checker
            .ty(apparent)
            .flags
            .intersects(TypeFlags::OBJECT)
            && self
                .checker
                .get_signatures_of_type(apparent, SignatureKind::CALL)
                .len()
                == 1
            && self
                .checker
                .get_signatures_of_type(apparent, SignatureKind::CONSTRUCT)
                .is_empty()
    }

    /// The refusal at `node` of the type argument `argument` (lowered to
    /// `lowered`) where it names a type parameter that is not in scope
    /// there: TypeScript's higher-order inference passes a generic
    /// function's own type parameters to a call outside it (`pipe(id)`,
    /// whose result is `id`'s generic signature, D-323), which no tree
    /// can name there (INT-051, D-327).
    pub(super) fn type_argument_in_scope(
        &mut self,
        node: Node,
        argument: TypeId,
        lowered: &Type,
    ) -> Step<()> {
        let names = submilli_front_end::type_size::free_type_vars(lowered);
        if names.is_empty() {
            return Ok(());
        }
        let in_scope = self.enclosing_type_parameters();
        if names.iter().all(|name| in_scope.contains(name)) {
            return Ok(());
        }
        Err(self.refuse_type(node, argument))
    }

    /// The type arguments of the call `node` of a value of a function type
    /// of the type parameters `generics`: none for a plain function type;
    /// for a generic one, those the checker resolved the call at, written
    /// or inferred, each with its runtime test (`CallClosure.type_args`).
    pub(super) fn value_call_type_arguments(
        &mut self,
        node: Node,
        generics: &GenericParameters,
    ) -> Step<Vec<Type>> {
        if generics.is_empty() {
            return Ok(Vec::new());
        }
        let resolved = self.resolved_signature(node);
        self.call_type_arguments(node, resolved, generics.names.len())
    }

    /// The one call signature of the checker's type of `node`.
    fn sole_call_signature(&mut self, node: Node) -> Option<SignatureId> {
        let own = crate::generic_conversions::value_type_of(self.checker, self.ast, node)?;
        let signatures = self
            .checker
            .get_signatures_of_type(own, SignatureKind::CALL);
        match signatures.as_ref() {
            [signature] if !self.checker.sig(*signature).type_parameters.is_empty() => {
                Some(*signature)
            }
            _ => None,
        }
    }

    /// The conversion of the value of the expression `node`, of a generic
    /// function type, to the union `slot` of function types, more than one
    /// member of which it fits (`generic_conversions`' `Ambiguous`): where
    /// TypeScript's relation instantiates it at each member it fits (each
    /// of one plain call signature) at the same type arguments
    /// ([`Self::instantiation`], `instantiateSignatureInContextOf`), that
    /// one instance, of its own function type, a value of each such member
    /// (I-412, D-485): JavaScript passes the function itself, which every
    /// member the callee may call it through calls at those types. Where
    /// the instances differ (`(x: number) => number` and `(x: string) =>
    /// string` of `<T>(x: T) => T`), no one instance is what the program
    /// means: refused, owner INT-047 (row `generic-value-conversions`).
    fn common_instantiation(&mut self, node: Node, slot: TypeId) -> Step<Conversion> {
        let ambiguous = Ok(Conversion::Ambiguous(slot));
        let Some(source) = self.sole_call_signature(node) else {
            return ambiguous;
        };
        if !self.root_walk_is_clean(node) {
            return ambiguous;
        }
        let Some(own) = crate::generic_conversions::value_type_of(self.checker, self.ast, node)
        else {
            return ambiguous;
        };
        let fitting = crate::generic_conversions::fitting_members(self.checker, own, slot);
        let mut common: Option<(Vec<Type>, SignatureId)> = None;
        for (member, signatures) in fitting {
            let [target] = signatures.as_slice() else {
                return ambiguous;
            };
            if !self.checker.sig(*target).type_parameters.is_empty() {
                return ambiguous;
            }
            let Conversion::Instantiate { type_args, .. } =
                self.instantiation(node, source, (member, *target))?
            else {
                return ambiguous;
            };
            match &common {
                Some((first, _)) if *first != type_args => return ambiguous,
                Some(_) => {}
                None => common = Some((type_args, *target)),
            }
        }
        let Some((type_args, target)) = common else {
            return ambiguous;
        };
        // The instance's own function type.
        let instantiated = self.checker.instantiate_signature_in_context_of(
            source,
            target,
            crate::prelude::InferenceContextId::NIL,
            None,
        );
        let instance = self.checker.get_or_create_type_from_signature(instantiated);
        let target = self.lower_type_at(instance, node)?;
        if !matches!(target.peel(), Type::Function { generics, .. } if generics.is_empty()) {
            return ambiguous;
        }
        Ok(Conversion::Instantiate { type_args, target })
    }

    /// The conversion of a value of the generic signature `source` to the
    /// plain function type `member` of the signature `target`: the type
    /// arguments the relation instantiates `source` at in the context of
    /// `target` (`compareSignaturesRelated`), each with its runtime test,
    /// and the target's type, which must be a function type of the
    /// contract.
    pub(super) fn instantiation(
        &mut self,
        node: Node,
        source: SignatureId,
        (member, target): (TypeId, SignatureId),
    ) -> Step<Conversion> {
        let instantiated = self.checker.instantiate_signature_in_context_of(
            source,
            target,
            crate::prelude::InferenceContextId::NIL,
            None,
        );
        let count = self.checker.sig(source).type_parameters.len();
        let Some(arguments) = self
            .checker
            .resolved_type_arguments(instantiated)
            .filter(|arguments| arguments.len() == count)
        else {
            return Ok(Conversion::Refused(member));
        };
        // An instance not of the target's type is a flow the checker
        // rejected: where its error is reported, the tree is unfit to run
        // and is built as the flow reads (INT-026, no error of the
        // lowering's); where none is, a defence, no conversion the tree
        // could hold.
        let instance = self.checker.get_or_create_type_from_signature(instantiated);
        if !self.covering().has_errors() && !self.checker.is_type_assignable_to(instance, member) {
            return Ok(Conversion::Refused(member));
        }
        let target_ty = self.lower_type_at(member, node)?;
        let target_ty = match target_ty.peel() {
            Type::Function { generics, .. } if generics.is_empty() => target_ty,
            // An interface of one call signature (`interface NumFn { (x:
            // number): number }`): the instance is of that signature's
            // function type, which the interface holds as it holds a
            // closure of it (INT-048).
            _ if self.is_call_signature_interface(member) => {
                match self.lower_signature_type(target, node)? {
                    Some(function) => function,
                    None => return Ok(Conversion::Refused(member)),
                }
            }
            _ => return Ok(Conversion::Refused(member)),
        };
        // A defence: the instance's parameters and result are the target's
        // where it holds a generic function type (`held_generics`;
        // row `generic-value-conversions`' G1 inside a parameter, which its
        // rule reports first).
        // (An instance past the type limits, a type only this check
        // builds, is left to the rule's walk of the checker's types,
        // `root_walk_is_clean`.)
        let span = self.span(node)?;
        if let Ok(Some(lowered)) = self.lower_type(instance)
            && held_generics(&lowered, &target_ty) != HeldGenerics::Converted
        {
            return Ok(Conversion::Refused(member));
        }
        self.refuse_rest_element_arguments(node, source, &arguments, TypeArgumentSite::Instance)?;
        let mut type_args = Vec::with_capacity(count);
        for argument in arguments.iter() {
            let lowered = self.lower_type_at(*argument, node)?;
            self.type_argument_in_scope(node, *argument, &lowered)?;
            self.record_runtime_type_test(&lowered, span)?;
            type_args.push(lowered);
        }
        Ok(Conversion::Instantiate {
            type_args,
            target: target_ty,
        })
    }

    /// The conversion of a value of the lowered generic function type `ty`
    /// to the generic function type `member`, of its type parameters by
    /// position (`generic_conversions::same_positions`): none where their
    /// lowered bounds are the same by position too, as the validator holds
    /// them, and its parameters and result hold no generic function type
    /// the target's receive as another (`held_generics`); a defence
    /// refuses any other. An interface of one generic call signature
    /// (`interface G { <T>(x: T): T }`) holds the value as it is, as one of
    /// a plain signature holds a closure of it (INT-048): its signature's
    /// generic function type is the target's (INT-049). (A call through
    /// the signature, `GenericMethodCall` at the call's type arguments, is
    /// run by the pin's back end without them: I-235, an upstream defect.)
    fn same_bounds(&mut self, node: Node, ty: &Type, member: TypeId) -> Step<Conversion> {
        let lowered = self.lower_type_at(member, node)?;
        let target_ty = if matches!(lowered.peel(), Type::Function { .. }) {
            Some(lowered)
        } else if self.is_call_signature_interface(member) {
            self.call_signature_generic_type(member, node)?
        } else {
            None
        };
        let Some(target_ty) = target_ty else {
            return Ok(Conversion::Refused(member));
        };
        // (Its type parameters and bounds by position, and its parameters
        // and result, are the target's: `held_generics`, the validator's.)
        let same = ty.is_generic_function()
            && target_ty.is_generic_function()
            && held_generics(ty, &target_ty) == HeldGenerics::Converted;
        Ok(if same {
            Conversion::Same
        } else {
            Conversion::Refused(member)
        })
    }

    /// The generic function type of the one call signature of the
    /// interface `member`, where it has type parameters.
    fn call_signature_generic_type(&mut self, member: TypeId, node: Node) -> Step<Option<Type>> {
        let apparent = self.checker.get_apparent_type(member);
        let signatures = self
            .checker
            .get_signatures_of_type(apparent, SignatureKind::CALL);
        let [signature] = signatures.as_ref() else {
            return Ok(None);
        };
        let signature = *signature;
        if self.checker.sig(signature).type_parameters.is_empty() {
            return Ok(None);
        }
        self.lower_generic_signature_type(signature, node)
    }
}

/// Whether the lowered type `ty` is plain data: no function type, and
/// nothing named or built from a type parameter (whose members, bound or
/// instance may hold one), at any depth.
pub(super) fn is_plain_data(ty: &Type) -> bool {
    !submilli_front_end::type_size::any_node(ty, &|part| {
        !matches!(
            part,
            Type::Number
                | Type::NumberLiteral(_)
                | Type::BigInt
                | Type::BigIntLiteral(_)
                | Type::String
                | Type::StringLiteral(_)
                | Type::TemplateLiteral { .. }
                | Type::Boolean
                | Type::BooleanLiteral(_)
                | Type::Null
                | Type::Undefined
                | Type::Void
                | Type::Unknown
                | Type::Error
                | Type::Never
                | Type::NonPrimitive
                | Type::NumberEnum { .. }
                | Type::StringEnum { .. }
                | Type::Object { .. }
                | Type::Array(_)
                | Type::Tuple(_)
                | Type::Readonly(_)
                | Type::Union(_)
                | Type::Alias { .. }
        )
    })
}

/// The note of an instantiation expression's refusal of a value of no
/// generic function type: a class's value (row `class-values`, EXT-001).
const CLASS_VALUE_NOTE: &str = "an instantiation expression is lowered of a value of one generic call signature, a function's or a class's, or of a type parameter whose bound is one; a host's constructor is a class's value (row `class-values`, EXT-001)";
