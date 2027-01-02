//! Higher-order inference (INT-051, D-345, D-347): a call whose generic
//! result TypeScript infers from a generic argument, lowered at the one
//! instance its result is given where it is used (`crate::generic_conversions::higher_order`,
//! the reading the rule of row `generic-value-conversions` shares).
//!
//! Such a call's type arguments are free at it (`pipe(id)` is
//! `pipe<T, T>(id)` of `id`'s own `T`). It is exact where its result is
//! instantiated once, at one place the tree can see: the type arguments
//! of that one instance are then TypeScript's for the call too (the
//! relation instantiates the result at them, and JavaScript runs the call
//! once, before). Such a call is lowered at that instance: every type
//! the lowering meets in the call (its type arguments, its arguments'
//! conversions and their closures' types) is the checker's instance of
//! it at the instance's type arguments, so `pipe(id)(3)` is
//! `pipe<number, number>(id<number>)(3)` and a type operator of the
//! result's type parameters resolves as TypeScript resolves it. The
//! places:
//!
//! - the callee of a call (`pipe(id)(3)`, in parentheses, through a `!` or
//!   as a comma's right operand or not, with written type arguments or
//!   not): at that call's type arguments;
//! - a generic branch of a conditional callee (`callees`, INT-048): at the
//!   call's type arguments it is instantiated at;
//! - a flow to a plain function type (an argument of another such call,
//!   `pipe(pipe(id))(5)`, or any slot the relation instantiates it at,
//!   `generic_values`): at the relation's type arguments.
//!
//! Any other place holds the generic result as a generic value (`const h
//! = pipe(id)`), whose calls would each instantiate it again while the
//! call ran once; so does a call held at a generic function type whose
//! own type parameters its type arguments name (`const g: <U>(u: U) => U
//! = pipe(id)`). The rule of row `generic-value-conversions` rejects both
//! in `submilli` mode (STC0036, the operator's D-347); the refusal here
//! is a defence, covered by that error.

use rustc_hash::FxHashMap;
use submilli_front_end::Type;

use super::script::{Lowerer, Step};
use crate::prelude::{Node, SignatureId, SyntaxKind, TypeId};

/// A higher-order call's instance: the type parameters of its generic
/// result, the type arguments it is instantiated at, one each, and the
/// checker's type of the instance.
pub(super) struct Instance {
    parameters: Vec<TypeId>,
    arguments: Vec<TypeId>,
    ty: TypeId,
}

/// A call whose type arguments are free at it
/// ([`Lowerer::higher_order_call`]).
pub(super) enum FreeCall {
    /// Its generic result is given this one instance where it is used.
    At(Instance),
    /// Its result is held (as a generic value, or at a generic function
    /// type whose own type parameters its type arguments name).
    Held,
}

/// What [`Lowerer::lower_at_instance`] puts aside while a call is lowered
/// at its instance.
struct PutAside {
    lowered_types: FxHashMap<TypeId, Result<Type, super::types::Outside>>,
    lowered_labels: FxHashMap<TypeId, Vec<super::types::Label>>,
    synthesized_by_type: FxHashMap<TypeId, usize>,
    /// The names the result's type parameters had around the call.
    names: Vec<(TypeId, String)>,
    mapping: Vec<(TypeId, TypeId)>,
    mapper: Option<crate::prelude::MapperId>,
    bound_mappers: FxHashMap<Vec<TypeId>, Option<crate::prelude::MapperId>>,
}

impl Lowerer<'_, '_> {
    /// The generic result signature of the call `node` where TypeScript's
    /// higher-order inference gave it one (`crate::generic_conversions::higher_order::generic_result`).
    pub(super) fn higher_order_result(&mut self, node: Node) -> Option<SignatureId> {
        crate::generic_conversions::higher_order::generic_result(self.checker, self.ast, node)
    }

    /// Whether `node` is a call whose type arguments are free at it, and if
    /// so the instance it is lowered at where its generic result is
    /// instantiated once at a place the tree sees (see the module
    /// documentation), or none where it is held: as a generic value, or
    /// at a generic function type whose own type parameters its type
    /// arguments name.
    pub(super) fn higher_order_call(&mut self, node: Node) -> Option<FreeCall> {
        match self.higher_order_result(node) {
            Some(result) => Some(match self.higher_order_instance(node, result) {
                Some(instance) => FreeCall::At(instance),
                None => FreeCall::Held,
            }),
            None => self.is_held_at_generic_type(node).then_some(FreeCall::Held),
        }
    }

    /// Whether the callee `callee` is a higher-order call, through what
    /// passes it on (parentheses, a `!`, a comma's right operand): its
    /// result is called at the call's type arguments.
    pub(super) fn is_higher_order_callee(&mut self, callee: Node) -> bool {
        let callee = crate::generic_conversions::skip_passing(self.ast, callee);
        self.higher_order_result(callee).is_some()
    }

    /// Whether `node` is a call whose type arguments are free at it: a
    /// higher-order call, or one held at a generic function type whose own
    /// type parameters they name.
    pub(super) fn has_free_type_arguments(&mut self, node: Node) -> bool {
        self.higher_order_result(node).is_some() || self.is_held_at_generic_type(node)
    }

    /// Whether the call `node` is held at a generic function type whose own
    /// type parameters its type arguments name
    /// (`crate::generic_conversions::higher_order::free_contextual_type`:
    /// named, or undecided, which is refused as held too), asked once per call:
    /// the placeholders' searches ask again of every call under them.
    fn is_held_at_generic_type(&mut self, node: Node) -> bool {
        if !matches!(
            node.kind(self.ast),
            SyntaxKind::CallExpression | SyntaxKind::TaggedTemplateExpression
        ) {
            return false;
        }
        if let Some(held) = self.free_contextual_calls.get(&node) {
            return *held;
        }
        let held = crate::generic_conversions::higher_order::free_contextual_type(
            self.checker,
            self.ast,
            node,
            &mut self.held_walks,
        )
        .is_some();
        self.free_contextual_calls.insert(node, held);
        held
    }

    /// The refusal of the call `node` whose type arguments are free at it
    /// and whose result is held: each call of that value would instantiate
    /// it again, while the call ran once, before. A defence: the rule of
    /// row `generic-value-conversions` rejects the call (STC0036), and its
    /// error covers this.
    pub(super) fn refuse_held_higher_order_result(&mut self, node: Node) -> super::script::Stop {
        let construct = if self.higher_order_result(node).is_some() {
            "a call whose generic result TypeScript infers from a generic argument"
        } else {
            "a call whose type arguments TypeScript infers from a generic function type's own type parameters"
        };
        self.refuse(node, construct)
    }

    /// The instance the higher-order call `node` of the generic result
    /// signature `result` is lowered at (`crate::generic_conversions::higher_order::instance`),
    /// where it is one the tree can hold: at a slot, of the slot's type
    /// unless the program has errors (an instance not of it is a flow the
    /// checker rejected, `generic_values`).
    fn higher_order_instance(&mut self, node: Node, result: SignatureId) -> Option<Instance> {
        let crate::generic_conversions::higher_order::Instance {
            arguments,
            ty,
            slot,
        } = crate::generic_conversions::higher_order::instance(
            self.checker,
            self.ast,
            &mut self.argument_positions,
            &self.callee_instances,
            node,
            result,
        )?;
        if let Some(slot) = slot
            && !self.covering().has_errors()
            && !self.checker.is_type_assignable_to(ty, slot)
        {
            return None;
        }
        let parameters: Vec<TypeId> = self
            .checker
            .sig(result)
            .type_parameters
            .iter()
            .copied()
            .collect();
        Some(Instance {
            parameters,
            arguments,
            ty,
        })
    }

    /// Whether the callee `callee` is a conditional a branch of which is a
    /// higher-order call (`crate::generic_conversions::higher_order::has_higher_order_branch`):
    /// called at the call's type arguments, through
    /// `callees::conditional_callee`, as a conditional callee of a union
    /// type is.
    pub(super) fn has_higher_order_branch(&mut self, callee: Node) -> bool {
        crate::generic_conversions::higher_order::has_higher_order_branch(
            self.checker,
            self.ast,
            callee,
        )
    }

    /// What `step` gives with the call `node` lowered at its instance
    /// `instance`: each type the lowering meets inside the call is the
    /// checker's instance of it at the instance's type arguments (the
    /// checker's `instantiateType` with a mapper of the result's type
    /// parameters to them, so a type operator of them resolves as
    /// TypeScript resolves it: `keyof U`, `U["a"]`, a conditional, a mapped
    /// type), with memos of its own, and the call of the instance's type.
    /// Inside another such call, the instance's type arguments are that
    /// call's instances of them first. A type parameter that a generic
    /// function type or a generic closure inside the call binds again is
    /// its own there, and written by a fresh name
    /// (`generic_values::own_type_parameter_name`).
    pub(super) fn lower_at_instance<R>(
        &mut self,
        node: Node,
        instance: &Instance,
        step: impl FnOnce(&mut Self) -> Step<R>,
    ) -> Step<R> {
        let retyped = self.retyped.insert(node, instance.ty);
        let instantiated = self.instantiated_calls.insert(node);
        let bindings = (&*instance.parameters, &*instance.arguments);
        let result = self.lower_at_arguments(node, bindings, step);
        if instantiated {
            self.instantiated_calls.remove(&node);
        }
        match retyped {
            Some(before) => {
                self.retyped.insert(node, before);
            }
            None => {
                self.retyped.remove(&node);
            }
        }
        result
    }

    /// What `step` gives with the type parameters `parameters` read as their
    /// `arguments`, in what the lowering of `node` meets, with memos of its
    /// own ([`Self::lower_at_instance`]).
    fn lower_at_arguments<R>(
        &mut self,
        node: Node,
        (parameters, instance): (&[TypeId], &[TypeId]),
        step: impl FnOnce(&mut Self) -> Step<R>,
    ) -> Step<R> {
        let mut arguments = Vec::with_capacity(instance.len());
        for argument in instance {
            let argument = self.at_instance(*argument);
            // (Refused here, at the call, where the tree has no type for it.)
            self.lower_type_at(argument, node)?;
            arguments.push(argument);
        }
        let mut mapping: Vec<(TypeId, TypeId)> =
            parameters.iter().copied().zip(arguments).collect();
        mapping.extend(self.instance_mapping.iter().copied());
        let (sources, targets): (Vec<TypeId>, Vec<TypeId>) = mapping.iter().copied().unzip();
        let mapper =
            (!sources.is_empty()).then(|| self.checker.new_type_mapper(&sources, &targets));
        let aside = PutAside {
            lowered_types: std::mem::take(&mut self.lowered_types),
            lowered_labels: std::mem::take(&mut self.lowered_labels),
            synthesized_by_type: std::mem::take(&mut self.synthesized_by_type),
            // (A name it has around the call is no name inside it.)
            names: parameters
                .iter()
                .filter_map(|parameter| {
                    self.renamed_type_parameters
                        .remove(parameter)
                        .map(|name| (*parameter, name))
                })
                .collect(),
            mapping: std::mem::replace(&mut self.instance_mapping, mapping),
            mapper: std::mem::replace(&mut self.instance_mapper, mapper),
            bound_mappers: std::mem::take(&mut self.bound_instance_mappers),
        };
        let result = step(self);
        self.instance_mapping = aside.mapping;
        self.instance_mapper = aside.mapper;
        self.bound_instance_mappers = aside.bound_mappers;
        for (parameter, name) in aside.names {
            self.renamed_type_parameters.insert(parameter, name);
        }
        self.take_types_back(aside.lowered_types);
        self.lowered_labels = aside.lowered_labels;
        self.synthesized_by_type = aside.synthesized_by_type;
        result
    }

    /// What `step` gives of the static member `member` of the class
    /// `declaration`, or of the class itself where its static fields and
    /// blocks run. Where one with type parameters of its own tests a value
    /// for its private name (`#v in o`), TypeScript narrows the value to the
    /// class's declared type, `Box<T>`, whose `T` no static member has: each
    /// is read as its constraint there, `unknown` of none, as a static member
    /// sees any instance (I-643, D-1847). One whose constraint names a type
    /// parameter all the same is left, whose narrowed read is refused
    /// (`narrowing`, D-748).
    pub(super) fn lower_at_constraints<R>(
        &mut self,
        (declaration, member): (Node, Node),
        step: impl FnOnce(&mut Self) -> Step<R>,
    ) -> Step<R> {
        let ast = self.ast;
        let declared: Vec<Node> = declaration.type_parameters(ast).iter().collect();
        if declared.is_empty() || !self.tests_a_brand(member) {
            return step(self);
        }
        let mut parameters = Vec::with_capacity(declared.len());
        let mut constraints = Vec::with_capacity(declared.len());
        for parameter in declared {
            let symbol = self.checker.get_symbol_of_declaration(parameter);
            if symbol.is_nil() {
                continue;
            }
            let parameter = self.checker.get_declared_type_of_symbol(symbol);
            let constraint = self.checker.get_base_constraint_of_type(parameter);
            parameters.push(parameter);
            constraints.push(if constraint.is_nil() {
                self.checker.unknown_type
            } else {
                constraint
            });
        }
        let mapper = self.checker.new_type_mapper(&parameters, &constraints);
        let mut read = (Vec::new(), Vec::new());
        for (parameter, constraint) in parameters.into_iter().zip(constraints) {
            let constraint = self.checker.instantiate_type(constraint, mapper);
            let is_closed = matches!(self.lower_type(constraint), Ok(Some(lowered))
                if submilli_front_end::type_size::free_type_vars(&lowered).is_empty());
            if is_closed {
                read.0.push(parameter);
                read.1.push(constraint);
            }
        }
        self.lower_at_arguments(member, (&read.0, &read.1), step)
    }

    /// Whether `node` holds a test of a value for a private name (`#v in o`):
    /// one look at each of its nodes.
    fn tests_a_brand(&self, node: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if at.kind(ast) == SyntaxKind::BinaryExpression
                && at.operator_token(ast).kind(ast) == SyntaxKind::InKeyword
                && at.left(ast).kind(ast) == SyntaxKind::PrivateIdentifier
            {
                return true;
            }
            at.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        false
    }

    /// The checker's type `t` at the instances of the higher-order calls
    /// being lowered around this place ([`Self::lower_at_instance`]), or
    /// `t` where there are none. A type parameter of such a result that a
    /// generic function type or a generic closure around this place binds
    /// again (`renamed_type_parameters`: higher-order inference passes the
    /// argument's own, `pipe(<U>(x: U) => x)`) is that binder's here, and
    /// kept.
    pub(super) fn at_instance(&mut self, t: TypeId) -> TypeId {
        let Some(mapper) = self.instance_mapper else {
            return t;
        };
        if !self.checker.could_contain_type_variables(t) {
            return t;
        }
        let bound: Vec<TypeId> = self
            .instance_mapping
            .iter()
            .map(|(parameter, _)| *parameter)
            .filter(|parameter| self.renamed_type_parameters.contains_key(parameter))
            .collect();
        let mapper = if bound.is_empty() {
            Some(mapper)
        } else if let Some(mapper) = self.bound_instance_mappers.get(&bound) {
            *mapper
        } else {
            let (sources, targets): (Vec<TypeId>, Vec<TypeId>) = self
                .instance_mapping
                .iter()
                .filter(|(parameter, _)| !bound.contains(parameter))
                .copied()
                .unzip();
            let mapper =
                (!sources.is_empty()).then(|| self.checker.new_type_mapper(&sources, &targets));
            self.bound_instance_mappers.insert(bound, mapper);
            mapper
        };
        match mapper {
            Some(mapper) => self.checker.instantiate_type(t, mapper),
            None => t,
        }
    }
}
