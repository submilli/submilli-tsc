//! Generic function values (INT-038, D-322): a value whose type is a
//! function type with type parameters of its own, the contract's
//! `Type::Function` with its `generics` (`docs/runtime-contract.md` §14.2).
//!
//! - **Where.** Such a type is written only as the whole type of a value:
//!   an expression's, a binding's, a parameter's, a function's result, a
//!   closure's own (`types::lower_value_type`). Inside another type (a
//!   member's, an element's, a union's member, a parameter's or a result's
//!   of a function type), in a declaration, a type argument or a runtime
//!   test it stays outside the subset (INT-049), and so does a conversion
//!   of a value that holds one inside its type.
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
//!   and a value that holds a generic function inside its type is refused
//!   (INT-049).

use rustc_hash::FxHashMap;
use submilli_front_end::{ExprId, GenericParameters, Type};

use super::script::{Lowerer, Step};
use super::types::{Lowered, Outside, Walk};
use crate::generic_conversions::RootConversion;
use crate::prelude::{Node, SignatureId, SignatureKind, TypeFlags, TypeId};
use crate::sources::text_of;

/// The memos and names put aside while the type parameters of a generic
/// signature are written by their names ([`Lowerer::with_named_type_parameters`]).
struct PutAside {
    lowered_types: FxHashMap<TypeId, Result<Type, Outside>>,
    lowered_generic_functions: FxHashMap<TypeId, Result<Type, Outside>>,
    lowered_labels: FxHashMap<TypeId, Vec<crate::prelude::SymbolId>>,
    synthesized_by_type: FxHashMap<TypeId, usize>,
    /// Each type parameter named, with the name it had before.
    names: Vec<(TypeId, Option<String>)>,
}

/// Where a value of a generic function type flows, as the checker reads
/// the expression ([`Lowerer::conversion_of`]).
enum Conversion {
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
    /// of a type that is the whole type of a value (`structures`): its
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
            }
            lowerer.lower_function_type_with(signature, generics, depth, walk)
        })
    }

    /// A fresh name for the type parameter `parameter` of a generic
    /// function type or a generic closure: its own with a suffix no type
    /// parameter or type variable of the script has.
    fn own_type_parameter_name(&mut self, parameter: TypeId) -> String {
        let symbol = self.checker.ty(parameter).symbol;
        let own = if symbol.is_nil() {
            "T".to_string()
        } else {
            text_of(self.ast.names.text(&self.checker.sym(symbol).name))
        };
        self.fresh_type_variable_name(&own, &rustc_hash::FxHashSet::default())
    }

    /// What `step` gives with each of `parameters` written by its name of
    /// `names`, and with memos of its own: what is lowered there names
    /// them so, which is no lowering of the same types elsewhere, and a
    /// type lowered elsewhere names them by no such name.
    pub(super) fn with_named_type_parameters<R>(
        &mut self,
        parameters: &[TypeId],
        names: &[String],
        step: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let aside = PutAside {
            lowered_types: std::mem::take(&mut self.lowered_types),
            lowered_generic_functions: std::mem::take(&mut self.lowered_generic_functions),
            lowered_labels: std::mem::take(&mut self.lowered_labels),
            synthesized_by_type: std::mem::take(&mut self.synthesized_by_type),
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
        self.lowered_generic_functions = aside.lowered_generic_functions;
        self.lowered_labels = aside.lowered_labels;
        self.synthesized_by_type = aside.synthesized_by_type;
        result
    }

    /// The expression `node`, lowered to `value` of the generic function
    /// type `ty`, where it flows: the conversion the checker makes there
    /// ([`Conversion`]).
    /// `reached` is how many levels below the current one the value's
    /// lowering entered: an `InstantiateFunction` takes the value's level
    /// and puts it a level below.
    pub(super) fn convert_generic_value(
        &mut self,
        node: Node,
        (value, ty): (ExprId, Type),
        reached: u32,
    ) -> Step<(ExprId, Type)> {
        match self.conversion_of(node, &ty)? {
            Conversion::None | Conversion::Same => Ok((value, ty)),
            Conversion::Instantiate { type_args, target } => {
                self.sink(node, reached, 1)?;
                let span = self.span(node)?;
                let id = self.push_expr(
                    submilli_front_end::typed_ast::TypedExprKind::InstantiateFunction {
                        value,
                        type_args,
                    },
                    span,
                    target.clone(),
                )?;
                Ok((id, target))
            }
            Conversion::Placeholder => self.expression_placeholder(node),
            Conversion::Ambiguous(slot) => {
                let construct = format!(
                    "a conversion of a value of the generic function type `{}` to the union type `{}`, more than one member of which it fits",
                    self.recorded_text(node),
                    self.type_text(slot),
                );
                Err(self.refuse(node, &construct))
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
        match crate::generic_conversions::root_conversion(self.checker, self.ast, node) {
            RootConversion::None => Ok(Conversion::None),
            RootConversion::Instantiate { member, signature } => {
                let Some(source) = self.sole_call_signature(node) else {
                    return Ok(Conversion::Refused(member));
                };
                self.instantiation(node, source, (member, signature))
            }
            RootConversion::Same { member } => self.same_bounds(node, ty, member),
            // The rule reports the form at the node (STC0036), which the
            // lowering makes a placeholder before it gets here: a defence.
            RootConversion::Rejected(rejection) => Ok(Conversion::Refused(rejection.slot())),
            // A flow the checker rejected (its error, reported or hidden by
            // a suppression directive): no conversion the tree could hold.
            // (Where the error is reported, the value is a placeholder of
            // the tree unfit to run, and no error of the lowering's, INT-026.)
            RootConversion::Unrelated { slot } => Ok(if self.covering().has_errors() {
                Conversion::Placeholder
            } else {
                Conversion::Refused(slot)
            }),
            // A union of function types the value fits more than once: no
            // one instance is what the program means (INT-047, which runs a
            // generic value as an erased instance).
            RootConversion::Ambiguous { slot } => Ok(Conversion::Ambiguous(slot)),
        }
    }

    /// The cast `node` (`x as F`, `<F>x`) of a value of a generic function
    /// type to a function type it converts to (INT-048): the value
    /// converted there, as at any other conversion (the cast's operand
    /// flows to the cast's type, its contextual type, `getContextualType`;
    /// upstream's front end lowers it so too): `InstantiateFunction` at
    /// the type arguments the relation instantiates it at, or the value
    /// itself at a generic type of its type parameters by position. A cast
    /// whose instance is not of the cast's type (a cast to a function type
    /// the value does not fit, which TypeScript's comparability admits),
    /// and any other cast, is refused for its kind (INT-023, `Cast.check`).
    pub(super) fn lower_generic_value_cast(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let ast = self.ast;
        let written = node.expression(ast);
        let operand = super::expressions::skip_parentheses(ast, written);
        let cast = self
            .checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty);
        let Some(cast) = cast.filter(|_| self.is_generic_value(operand)) else {
            return Err(self.refuse_syntax_kind(node));
        };
        let fits = match crate::generic_conversions::root_conversion(self.checker, ast, operand) {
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
            // once) is INT-023's, for its kind.
            RootConversion::Rejected(_) => return self.lower_expression(written),
            RootConversion::None
            | RootConversion::Instantiate { .. }
            | RootConversion::Unrelated { .. }
            | RootConversion::Ambiguous { .. } => false,
        };
        if !fits {
            return Err(self.refuse_syntax_kind(node));
        }
        self.lower_expression(written)
    }

    /// Whether the checker's type of the expression `node` (in parentheses
    /// or not) is a generic function type.
    pub(super) fn is_generic_value(&mut self, node: Node) -> bool {
        let node = super::expressions::skip_parentheses(self.ast, node);
        self.checker
            .typed_facts()
            .expression(node)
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
    /// can name there (INT-049).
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

    /// Whether the call that resolved to `resolved` has a generic result
    /// where its callee's declared one is plain: TypeScript's higher-order
    /// inference (`pipe(id)` is `<T>(a: T) => T`, `getSignatureInstantiation`
    /// with inferred type parameters), whose type arguments are the
    /// argument's own type parameters, free at the call (D-323). No tree
    /// passes them there: refused (INT-049).
    pub(super) fn infers_a_generic_result(&mut self, resolved: SignatureId) -> bool {
        let target = self.checker.sig(resolved).target;
        if target.is_nil() {
            return false;
        }
        let result = self.checker.get_return_type_of_signature(resolved);
        let declared = self.checker.get_return_type_of_signature(target);
        // (A declared result of a type parameter instantiated at a generic
        // function type, `id(id)`, is that type argument's, no inference's.)
        let declared_plain = match self
            .checker
            .get_signatures_of_type(declared, SignatureKind::CALL)
            .as_ref()
        {
            [signature] => self.checker.sig(*signature).type_parameters.is_empty(),
            _ => false,
        };
        declared_plain && self.is_generic_function_type(result)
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
        let facts = self.checker.typed_facts().expression(node).copied()?;
        let signatures = self
            .checker
            .get_signatures_of_type(facts.ty, SignatureKind::CALL);
        match signatures.as_ref() {
            [signature] if !self.checker.sig(*signature).type_parameters.is_empty() => {
                Some(*signature)
            }
            _ => None,
        }
    }

    /// The conversion of a value of the generic signature `source` to the
    /// plain function type `member` of the signature `target`: the type
    /// arguments the relation instantiates `source` at in the context of
    /// `target` (`compareSignaturesRelated`), each with its runtime test,
    /// and the target's type, which must be a function type of the
    /// contract.
    fn instantiation(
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
        // lowering's); where a suppression directive hides it, no
        // conversion the tree could hold.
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
        let span = self.span(node)?;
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
    /// them; a defence refuses any other.
    fn same_bounds(&mut self, node: Node, ty: &Type, member: TypeId) -> Step<Conversion> {
        let target_ty = self.lower_value_type_at(member, node)?;
        let bounds = |ty: &Type| match ty.peel().with_positional_type_parameters() {
            Type::Function { generics, .. } => Some(generics),
            _ => None,
        };
        let same = matches!((bounds(ty), bounds(&target_ty)), (Some(own), Some(target)) if own == target && !own.is_empty());
        Ok(if same {
            Conversion::Same
        } else {
            Conversion::Refused(member)
        })
    }
}
