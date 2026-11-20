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
//!   [`Lowerer::slot_type`]), the relation instantiates its signature in
//!   the context of the target's (`compareSignaturesRelated`'s
//!   `instantiateSignatureInContextOf`): the tree's
//!   `InstantiateFunction`, at those type arguments, of the target's type.
//!   At a generic function type whose type parameters the relation maps
//!   the value's to by position, with the same bounds, the value is
//!   passed as it is (`<T>(x: T) => T` at `<U>(x: U) => U`). Any other
//!   conversion to a function type (to one of several signatures, to a
//!   union of function types, to a generic type of other type parameters)
//!   is refused, INT-048's, as is a value that holds a generic function
//!   inside its type (INT-049).

use rustc_hash::FxHashMap;
use submilli_front_end::{ExprId, GenericParameters, Type};

use super::script::{Lowerer, Step};
use super::types::{Lowered, Outside, Walk};
use crate::prelude::{
    ContextFlags, Node, SignatureId, SignatureKind, SyntaxKind, TypeData, TypeId,
    get_containing_function, is_assignment_operator,
};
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
    /// To any other function type, the slot's type: refused (INT-048).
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
    /// flows ([`Self::slot_type`]): its value is related to that slot's
    /// type, the relation's target. Its one call signature (a member of a
    /// union of others that have none, `F | undefined`, as the relation
    /// relates the value to that member) is the target's. A slot of the
    /// value's own type takes it as it is.
    fn conversion_of(&mut self, node: Node, ty: &Type) -> Step<Conversion> {
        self.checker.begin_query();
        let Some(slot) = self.slot_type(node) else {
            return Ok(Conversion::None);
        };
        let own = self
            .checker
            .typed_facts()
            .expression(node)
            .map(|facts| facts.ty);
        if own == Some(slot) {
            return Ok(Conversion::None);
        }
        let members: Vec<TypeId> = match &self.checker.ty(slot).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![slot],
        };
        if own.is_some_and(|own| members.contains(&own)) {
            return Ok(Conversion::None);
        }
        let mut callable = Vec::new();
        for member in members {
            let apparent = self.checker.get_apparent_type(member);
            let signatures = self
                .checker
                .get_signatures_of_type(apparent, SignatureKind::CALL);
            if !signatures.is_empty() {
                callable.push((member, signatures));
            }
        }
        let [(member, signatures)] = callable.as_slice() else {
            return Ok(if callable.is_empty() {
                Conversion::None
            } else {
                Conversion::Refused(slot)
            });
        };
        let [target_signature] = signatures.as_ref() else {
            return Ok(Conversion::Refused(slot));
        };
        let (member, target_signature) = (*member, *target_signature);
        let Some(source_signature) = self.sole_call_signature(node) else {
            return Ok(Conversion::Refused(slot));
        };
        let converted = if self
            .checker
            .sig(target_signature)
            .type_parameters
            .is_empty()
        {
            // The value of an assignment is its right operand's, the
            // generic value itself (TypeScript types `(a = id)` as `id`'s
            // type), while what the target holds is the instance: one tree
            // value cannot be both, so such an assignment whose value is
            // used is refused (INT-048).
            if self.is_assignment_whose_value_is_used(node) {
                return Ok(Conversion::Refused(slot));
            }
            self.instantiation(node, source_signature, (member, target_signature))?
        } else {
            self.same_type_parameters(node, ty, source_signature, (member, target_signature))?
        };
        Ok(match converted {
            Conversion::Refused(_) => Conversion::Refused(slot),
            converted => converted,
        })
    }

    /// The type of the place the expression `node`'s value flows to, as
    /// TypeScript relates it there: its contextual type (an argument's
    /// parameter, an annotated initializer, an assignment's target, a
    /// return of a function of a declared or contextual result, a
    /// default); where it has none, the type of what holds it, which
    /// TypeScript wrote from the value's type and may have reduced to
    /// another (`c ? load : loadNum` of a plain `loadNum` a generic `load`
    /// is a subtype of, by the relation): an array literal's element, an
    /// object literal's property, the result of a function whose result
    /// TypeScript infers, an unannotated variable. A part of a value of
    /// its own (a branch of a conditional, an operand of `&&`, `||`,
    /// `??`, `!` or the last of a comma, in parentheses or not) flows to
    /// its parent's type: where that is a generic function type, the
    /// parent is the value converted, once (`None` here); otherwise to the
    /// part's contextual type, or the parent's type. `None` where the
    /// value flows nowhere (a callee, an operand, a statement).
    fn slot_type(&mut self, node: Node) -> Option<TypeId> {
        let ast = self.ast;
        let mut child = node;
        let mut parent = node.parent(ast);
        while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            child = parent;
            parent = parent.parent(ast);
        }
        let contextual = self.checker.get_contextual_type(node, ContextFlags::NONE);
        if is_part_of(ast, parent, child) {
            let whole = self.checker.typed_facts().expression(parent)?.ty;
            let own = self.checker.typed_facts().expression(node)?.ty;
            // A part of the whole's own generic type: the whole is
            // converted. One of another (TypeScript reduced the whole to
            // one of its parts by the subtype relation, `c ? k1 : k2`) is
            // related to the whole's, as any value at a generic slot.
            if self.is_generic_function_type(whole) {
                return (own != whole).then_some(whole);
            }
            return Some(if contextual.is_some() {
                contextual
            } else {
                whole
            });
        }
        if contextual.is_some() {
            return Some(contextual);
        }
        match parent.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                let array = self.checker.typed_facts().expression(parent)?.ty;
                if self.checker.is_tuple_type(array) {
                    let position = parent
                        .elements(ast)
                        .iter()
                        .position(|element| element == child)?;
                    return self
                        .checker
                        .get_type_arguments(array)
                        .get(position)
                        .copied();
                }
                if self.checker.is_array_type(array) {
                    return Some(self.checker.get_element_type_of_array_type(array));
                }
                None
            }
            SyntaxKind::PropertyAssignment if parent.initializer(ast) == child => {
                let symbol = self.checker.get_symbol_of_declaration(parent);
                Some(self.checker.get_type_of_symbol(symbol))
            }
            SyntaxKind::VariableDeclaration if parent.initializer(ast) == child => {
                let symbol = self.checker.get_symbol_of_declaration(parent);
                Some(self.checker.get_type_of_symbol(symbol))
            }
            SyntaxKind::ReturnStatement => {
                self.result_type_of(get_containing_function(ast, parent))
            }
            SyntaxKind::ArrowFunction if parent.body(ast) == child => self.result_type_of(parent),
            _ => None,
        }
    }

    /// Whether `node` is the right operand of an assignment (`=` or a
    /// compound or logical one) that is no statement of its own: one
    /// whose value is read.
    fn is_assignment_whose_value_is_used(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut child = node;
        let mut parent = node.parent(ast);
        while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            child = parent;
            parent = parent.parent(ast);
        }
        if parent.kind(ast) != SyntaxKind::BinaryExpression
            || parent.right(ast) != child
            || !is_assignment_operator(parent.operator_token(ast).kind(ast))
        {
            return false;
        }
        let mut assignment = parent;
        let mut statement = parent.parent(ast);
        while statement.kind(ast) == SyntaxKind::ParenthesizedExpression {
            assignment = statement;
            statement = statement.parent(ast);
        }
        // (The left operand of a comma is no value read either.)
        let unread_comma_operand = statement.kind(ast) == SyntaxKind::BinaryExpression
            && statement.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
            && statement.left(ast) == assignment;
        !unread_comma_operand && statement.kind(ast) != SyntaxKind::ExpressionStatement
    }

    /// The result's type of the function `function`, as the checker reads
    /// its signature (inferred from its returns where it declares none).
    fn result_type_of(&mut self, function: Node) -> Option<TypeId> {
        if function.is_nil() {
            return None;
        }
        let signature = self.checker.get_signature_from_declaration(function);
        Some(self.checker.get_return_type_of_signature(signature))
    }

    /// Whether the checker's type `t` is a generic function type: of one
    /// call signature with type parameters, and nothing else (`structures`).
    fn is_generic_function_type(&mut self, t: TypeId) -> bool {
        if self.generic_function_types.contains(&t) {
            return true;
        }
        if !self
            .checker
            .get_signatures_of_type(t, SignatureKind::CONSTRUCT)
            .is_empty()
            || !self.checker.get_properties_of_type(t).is_empty()
        {
            return false;
        }
        match self
            .checker
            .get_signatures_of_type(t, SignatureKind::CALL)
            .as_ref()
        {
            [signature] => !self.checker.sig(*signature).type_parameters.is_empty(),
            _ => false,
        }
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
        let target_ty = self.lower_type_at(member, node)?;
        if !matches!(target_ty.peel(), Type::Function { generics, .. } if generics.is_empty()) {
            return Ok(Conversion::Refused(member));
        }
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

    /// The conversion of a value of the generic signature `source`, of the
    /// lowered type `ty`, to the generic function type `member` of the
    /// signature `target`: none where the relation instantiates `source`
    /// at `target`'s own type parameters, in order (`compareSignaturesRelated`
    /// relates it to the canonical target), and their bounds are the same
    /// by position; any other is refused.
    fn same_type_parameters(
        &mut self,
        node: Node,
        ty: &Type,
        source: SignatureId,
        (member, target): (TypeId, SignatureId),
    ) -> Step<Conversion> {
        let canonical = self.checker.get_canonical_signature(target);
        let instantiated = self.checker.instantiate_signature_in_context_of(
            source,
            canonical,
            crate::prelude::InferenceContextId::NIL,
            None,
        );
        let own = self.checker.resolved_type_arguments(instantiated);
        let target_own = self.checker.resolved_type_arguments(canonical);
        let by_position = match (own, target_own) {
            (Some(own), Some(target_own)) => own.as_ref() == target_own.as_ref(),
            _ => false,
        };
        if !by_position {
            return Ok(Conversion::Refused(member));
        }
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

/// Whether `child` is a part of `parent` whose value is the parent's (a
/// branch of a conditional, an operand of `&&`, `||`, `??` or `!`, the
/// last operand of a comma).
fn is_part_of(ast: &crate::ast::Ast, parent: Node, child: Node) -> bool {
    match parent.kind(ast) {
        SyntaxKind::ConditionalExpression => parent.condition(ast) != child,
        SyntaxKind::NonNullExpression => true,
        SyntaxKind::BinaryExpression => {
            matches!(
                parent.operator_token(ast).kind(ast),
                SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
            ) || (parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken
                && parent.right(ast) == child)
        }
        _ => false,
    }
}
